use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post},
};
use qrcode::render::svg;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::RwLock;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const APP_JS: &str = include_str!("../web/app.js");
const I18N_JS: &str = include_str!("../web/i18n.js");
const FAVICON_SVG: &str = include_str!("../web/favicon.svg");

const MAX_NAME_CHARS: usize = 80;

const DEFAULT_ADMIN_PASSWORD: &str = "Pb96wMZj";
const ADMIN_COOKIE_NAME: &str = "romme_admin";
const ADMIN_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_LOGIN_FAILURES: u32 = 5;
const MAX_PASSWORD_CHARS: usize = 512;

/// Shared, in-memory state for the running server.
///
/// There is deliberately no persistence layer: a server restart discards the
/// only copy of the session and its clients. Admin logins are also held in
/// memory and are invalidated by a server restart.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<RwLock<ServerState>>,
    public_base_url: Option<String>,
    admin_password: Arc<str>,
    admin_sessions: Arc<RwLock<HashMap<Uuid, Instant>>>,
    login_attempts: Arc<Mutex<HashMap<String, LoginAttempts>>>,
}

struct LoginAttempts {
    failures: u32,
    window_started: Instant,
}

impl AppState {
    pub fn new(public_base_url: Option<String>) -> Self {
        let password = match std::env::var("ADMIN_PASSWORD")
            .ok()
            .filter(|password| !password.is_empty())
        {
            Some(password) => password,
            None => {
                tracing::warn!(
                    "ADMIN_PASSWORD is not set; using the built-in administrator password"
                );
                DEFAULT_ADMIN_PASSWORD.to_owned()
            }
        };
        Self::with_admin_password(public_base_url, password)
    }

    pub fn with_admin_password(
        public_base_url: Option<String>,
        admin_password: impl Into<String>,
    ) -> Self {
        let public_base_url = public_base_url
            .map(|url| url.trim_end_matches('/').to_owned())
            .filter(|url| !url.is_empty());
        let admin_password = admin_password.into();
        let admin_password = if admin_password.is_empty() {
            DEFAULT_ADMIN_PASSWORD.to_owned()
        } else {
            admin_password
        };

        Self {
            inner: Arc::new(RwLock::new(ServerState::default())),
            public_base_url,
            admin_password: Arc::from(admin_password),
            admin_sessions: Arc::new(RwLock::new(HashMap::new())),
            login_attempts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn create_admin_session(&self) -> Uuid {
        let token = Uuid::new_v4();
        let expires_at = Instant::now() + ADMIN_SESSION_TTL;
        self.admin_sessions.write().await.insert(token, expires_at);
        token
    }

    async fn admin_session_is_valid(&self, token: Uuid) -> bool {
        let now = Instant::now();
        let mut sessions = self.admin_sessions.write().await;
        sessions.retain(|_, expires_at| *expires_at > now);
        sessions.contains_key(&token)
    }

    fn login_is_blocked(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut attempts = self
            .login_attempts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if attempts.len() > 512 {
            attempts.retain(|_, attempt| now.duration_since(attempt.window_started) < LOGIN_WINDOW);
        }

        attempts.get(key).is_some_and(|attempt| {
            now.duration_since(attempt.window_started) < LOGIN_WINDOW
                && attempt.failures >= MAX_LOGIN_FAILURES
        })
    }

    fn record_login_failure(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut attempts = self
            .login_attempts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let attempt = attempts.entry(key.to_owned()).or_insert(LoginAttempts {
            failures: 0,
            window_started: now,
        });

        if now.duration_since(attempt.window_started) >= LOGIN_WINDOW {
            attempt.failures = 0;
            attempt.window_started = now;
        }

        attempt.failures = attempt.failures.saturating_add(1);
        attempt.failures >= MAX_LOGIN_FAILURES
    }

    fn clear_login_failures(&self, key: &str) {
        let mut attempts = self
            .login_attempts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        attempts.remove(key);
    }

    /// Prefer an explicitly configured public URL, otherwise reconstruct the
    /// origin from the request (and common reverse-proxy headers).
    fn base_url(&self, headers: &HeaderMap) -> String {
        if let Some(base_url) = &self.public_base_url {
            return base_url.clone();
        }

        let scheme = headers
            .get("x-forwarded-proto")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').next())
            .map(str::trim)
            .filter(|value| *value == "http" || *value == "https")
            .unwrap_or("http");

        let host = headers
            .get("x-forwarded-host")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').next())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                headers
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok())
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or("localhost:3000");

        format!("{scheme}://{host}")
    }
}

#[derive(Default)]
struct ServerState {
    /// Romme has exactly one live session. Starting a new session replaces it.
    session: Option<Session>,
}

struct Session {
    id: Uuid,
    clients: Vec<ClientRecord>,
    round: Option<Round>,
    created_at: SystemTime,
}

impl Session {
    fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            clients: Vec::new(),
            round: None,
            created_at: SystemTime::now(),
        }
    }

    fn created_at_millis(&self) -> u64 {
        self.created_at
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    fn client(&self, client_id: Uuid) -> Option<&ClientRecord> {
        self.clients.iter().find(|client| client.id == client_id)
    }

    /// Deal 14 tiles to every registered player. Romme supports two to four
    /// players per round; the first player is chosen at random.
    fn start_round(&mut self) -> Result<(), ApiError> {
        if self.round.is_some() {
            return Err(
                ApiError::conflict("This session already has a round in progress.")
                    .with_code("roundActive"),
            );
        }

        if !(2..=4).contains(&self.clients.len()) {
            return Err(ApiError::bad_request("A round needs two to four players.")
                .with_code("playerCount"));
        }

        let mut deck = full_tile_set();
        shuffle(&mut deck);
        let mut deck = deck.into_iter();

        for client in &mut self.clients {
            client.rack = deck.by_ref().take(14).collect();
        }
        let pool = deck.collect::<Vec<_>>();

        // Registration order is kept for later turns; only the starting player
        // is random.
        let participants = self
            .clients
            .iter()
            .map(|client| client.id)
            .collect::<Vec<_>>();
        let random = Uuid::new_v4().as_u128();
        let first_player = participants[(random % participants.len() as u128) as usize];

        self.round = Some(Round {
            number: 1,
            participants,
            current_player_id: first_player,
            turn_started_at: SystemTime::now(),
            table: Vec::new(),
            pool,
        });

        Ok(())
    }

    /// Removes a player and keeps the round consistent. Returns true when the
    /// round had to be canceled because fewer than two players remain.
    fn remove_client(&mut self, client_id: Uuid) -> bool {
        let was_participant = self
            .round
            .as_ref()
            .is_some_and(|round| round.participants.contains(&client_id));

        self.clients.retain(|client| client.id != client_id);

        if !was_participant {
            return false;
        }

        let mut round_canceled = false;
        let mut next_current_player = None;

        if let Some(round) = self.round.as_mut() {
            round
                .participants
                .retain(|participant| *participant != client_id);

            if round.participants.len() < 2 {
                round_canceled = true;
            } else if round.current_player_id == client_id {
                next_current_player = self
                    .clients
                    .iter()
                    .find(|client| round.participants.contains(&client.id))
                    .map(|client| client.id);
            }
        }

        if round_canceled {
            self.round = None;
            for client in &mut self.clients {
                client.rack.clear();
            }
        } else if let (Some(round), Some(next_player)) = (self.round.as_mut(), next_current_player)
        {
            round.current_player_id = next_player;
            round.turn_started_at = SystemTime::now();
        }

        round_canceled
    }

    fn view(&self, base_url: &str) -> SessionView {
        SessionView {
            id: self.id,
            created_at: self.created_at_millis(),
            register_url: format!("{base_url}/client/register?session={}", self.id),
            qr_url: "/api/admin/session/qr.svg".to_owned(),
            clients: self
                .clients
                .iter()
                .map(|client| ClientView {
                    name: client.name.clone(),
                    uuid: client.id,
                    score: client.score,
                    tile_count: client.rack.len(),
                })
                .collect(),
            round: self.round.as_ref().map(|round| round.admin_view(self)),
        }
    }
}

struct ClientRecord {
    id: Uuid,
    name: String,
    score: i64,
    rack: Vec<Tile>,
}

struct Round {
    number: u32,
    participants: Vec<Uuid>,
    current_player_id: Uuid,
    turn_started_at: SystemTime,
    table: Vec<Tile>,
    pool: Vec<Tile>,
}

impl Round {
    fn admin_view(&self, session: &Session) -> AdminRoundView {
        let current_player_name = session
            .client(self.current_player_id)
            .map(|client| client.name.clone())
            .unwrap_or_else(|| "Unknown player".to_owned());

        AdminRoundView {
            number: self.number,
            current_player_id: self.current_player_id,
            current_player_name,
            turn_started_at: system_time_millis(self.turn_started_at),
            turn_elapsed_seconds: elapsed_seconds(self.turn_started_at),
            participant_count: self.participants.len(),
            table_tile_count: self.table.len(),
            pool_tile_count: self.pool.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum TileColor {
    Red,
    Blue,
    Black,
    Orange,
}

impl TileColor {
    const ALL: [TileColor; 4] = [
        TileColor::Red,
        TileColor::Blue,
        TileColor::Black,
        TileColor::Orange,
    ];

    fn slug(self) -> &'static str {
        match self {
            TileColor::Red => "red",
            TileColor::Blue => "blue",
            TileColor::Black => "black",
            TileColor::Orange => "orange",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Tile {
    Number {
        id: String,
        color: TileColor,
        value: u8,
    },
    Joker {
        id: String,
    },
}

fn full_tile_set() -> Vec<Tile> {
    let mut tiles = Vec::with_capacity(106);

    for copy in 0..2 {
        for color in TileColor::ALL {
            for value in 1..=13 {
                tiles.push(Tile::Number {
                    id: format!("{}-{value}-{copy}", color.slug()),
                    color,
                    value,
                });
            }
        }
        tiles.push(Tile::Joker {
            id: format!("joker-{copy}"),
        });
    }

    tiles
}

/// Fisher–Yates shuffle using fresh v4 UUIDs as an entropy source, so the
/// project does not need a separate random-number dependency.
fn shuffle<T>(items: &mut [T]) {
    for index in (1..items.len()).rev() {
        let random = Uuid::new_v4().as_u128();
        let swap_with = (random % (index as u128 + 1)) as usize;
        items.swap(index, swap_with);
    }
}

fn system_time_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn elapsed_seconds(started_at: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(started_at)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionView {
    id: Uuid,
    created_at: u64,
    register_url: String,
    qr_url: String,
    clients: Vec<ClientView>,
    round: Option<AdminRoundView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientView {
    name: String,
    uuid: Uuid,
    score: i64,
    tile_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminRoundView {
    number: u32,
    current_player_id: Uuid,
    current_player_name: String,
    turn_started_at: u64,
    turn_elapsed_seconds: u64,
    participant_count: usize,
    table_tile_count: usize,
    pool_tile_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSessionResponse {
    session: Option<SessionView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StartSessionResponse {
    session: SessionView,
    terminated_session_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoveClientResponse {
    session: SessionView,
    removed_client_id: Uuid,
    round_canceled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientStateQuery {
    session_id: Uuid,
    client_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientStateResponse {
    session_id: Uuid,
    client: ClientSummaryView,
    players: Vec<ScoreboardPlayerView>,
    round: Option<ClientRoundView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientSummaryView {
    name: String,
    uuid: Uuid,
    score: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScoreboardPlayerView {
    name: String,
    score: i64,
    tile_count: usize,
    is_self: bool,
    is_current_turn: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientRoundView {
    number: u32,
    current_player_id: Uuid,
    current_player_name: String,
    turn_started_at: u64,
    turn_elapsed_seconds: u64,
    pool_tile_count: usize,
    is_current_player: bool,
    waiting: bool,
    table: Vec<Tile>,
    rack: Vec<Tile>,
}

#[derive(Debug, Deserialize)]
struct AdminLoginRequest {
    password: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationSessionQuery {
    client_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterRequest {
    session_id: Uuid,
    client_id: Uuid,
    name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationResponse {
    client_id: Uuid,
    name: String,
    score: i64,
    greeting: String,
    message: String,
}

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    message: String,
    code: Option<&'static str>,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code: None,
        }
    }

    fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, message)
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut payload = json!({ "error": self.message });
        if let Some(code) = self.code {
            payload["code"] = json!(code);
        }

        (
            self.status,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            ],
            Json(payload),
        )
            .into_response()
    }
}

/// Build the complete application. Kept public so the HTTP surface can be
/// exercised by integration tests without binding a socket.
pub fn app(state: AppState) -> Router {
    let protected_admin = Router::new()
        .route("/api/admin/session", get(admin_session).post(start_session))
        .route("/api/admin/session/round", post(start_round))
        .route("/api/admin/session/qr.svg", get(session_qr))
        .route(
            "/api/admin/session/clients/{client_id}",
            delete(remove_client),
        )
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));

    Router::new()
        .route("/", get(|| async { Redirect::temporary("/admin") }))
        .route("/admin", get(index))
        .route("/client", get(index))
        .route("/client/game", get(index))
        .route("/client/register", get(index))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(app_js))
        .route("/assets/i18n.js", get(i18n_js))
        .route("/favicon.svg", get(favicon))
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/auth", get(admin_auth_status))
        .merge(protected_admin)
        .route("/api/register", post(register_client))
        .route(
            "/api/register/session/{session_id}",
            get(validate_registration_session),
        )
        .route("/api/client/state", get(client_state))
        .fallback(spa_fallback)
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn index() -> Response {
    asset_response("text/html; charset=utf-8", INDEX_HTML)
}

async fn styles() -> Response {
    asset_response("text/css; charset=utf-8", STYLES_CSS)
}

async fn app_js() -> Response {
    asset_response("text/javascript; charset=utf-8", APP_JS)
}

async fn i18n_js() -> Response {
    asset_response("text/javascript; charset=utf-8", I18N_JS)
}

async fn favicon() -> Response {
    asset_response("image/svg+xml", FAVICON_SVG)
}

fn asset_response(content_type: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        body,
    )
        .into_response()
}

async fn admin_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AdminLoginRequest>,
) -> Result<Response, ApiError> {
    let attempt_key = login_attempt_key(&headers);

    if state.login_is_blocked(&attempt_key) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many failed login attempts. Try again later.",
        ));
    }

    let password_matches = payload.password.chars().count() <= MAX_PASSWORD_CHARS
        && constant_time_eq(&payload.password, &state.admin_password);

    if !password_matches {
        let blocked = state.record_login_failure(&attempt_key);
        return Err(ApiError::new(
            if blocked {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::UNAUTHORIZED
            },
            if blocked {
                "Too many failed login attempts. Try again later."
            } else {
                "Incorrect administrator password."
            },
        ));
    }

    state.clear_login_failures(&attempt_key);
    let token = state.create_admin_session().await;
    let secure = state.base_url(&headers).starts_with("https://");
    let cookie = format!(
        "{ADMIN_COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        ADMIN_SESSION_TTL.as_secs(),
        if secure { "; Secure" } else { "" }
    );
    let cookie = HeaderValue::from_str(&cookie).map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not create the administrator session.",
        )
    })?;

    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(header::SET_COOKIE, cookie);
    Ok(response)
}

async fn admin_auth_status(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let authenticated = is_admin_authenticated(&state, &headers).await;
    Json(json!({ "authenticated": authenticated }))
}

async fn is_admin_authenticated(state: &AppState, headers: &HeaderMap) -> bool {
    match admin_token_from_headers(headers) {
        Some(token) => state.admin_session_is_valid(token).await,
        None => false,
    }
}

async fn require_admin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if !is_admin_authenticated(&state, request.headers()).await {
        return ApiError::new(StatusCode::UNAUTHORIZED, "Administrator login required.")
            .into_response();
    }

    next.run(request).await
}

fn admin_token_from_headers(headers: &HeaderMap) -> Option<Uuid> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    cookie_header.split(';').find_map(|cookie| {
        let (name, value) = cookie.trim().split_once('=')?;
        if name == ADMIN_COOKIE_NAME {
            Uuid::parse_str(value).ok()
        } else {
            None
        }
    })
}

fn login_attempt_key(headers: &HeaderMap) -> String {
    for name in ["fly-client-ip", "x-forwarded-for"] {
        if let Some(value) = headers.get(name).and_then(|value| value.to_str().ok())
            && let Some(first) = value
                .split(',')
                .next()
                .map(str::trim)
                .filter(|v| !v.is_empty())
        {
            return first.to_owned();
        }
    }
    "local".to_owned()
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let mut difference = (left.len() ^ right.len()) as u32;
    let length = left.len().max(right.len());

    for index in 0..length {
        difference |= u32::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }

    difference == 0
}

async fn admin_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<AdminSessionResponse> {
    let base_url = state.base_url(&headers);
    let server = state.inner.read().await;

    Json(AdminSessionResponse {
        session: server
            .session
            .as_ref()
            .map(|session| session.view(&base_url)),
    })
}

/// Starts a new, empty session. Romme keeps a single session, so an existing
/// session and all of its players are discarded.
async fn start_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<StartSessionResponse> {
    let base_url = state.base_url(&headers);
    let mut server = state.inner.write().await;

    let terminated_session_id = server.session.replace(Session::new()).map(|old| old.id);
    let session = server
        .session
        .as_ref()
        .expect("a session was just inserted")
        .view(&base_url);

    Json(StartSessionResponse {
        session,
        terminated_session_id,
    })
}

async fn start_round(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AdminSessionResponse>, ApiError> {
    let base_url = state.base_url(&headers);
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .ok_or_else(|| ApiError::not_found("There is no active session."))?;

    session.start_round()?;

    Ok(Json(AdminSessionResponse {
        session: Some(session.view(&base_url)),
    }))
}

async fn remove_client(
    State(state): State<AppState>,
    Path(client_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<RemoveClientResponse>, ApiError> {
    let base_url = state.base_url(&headers);
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .ok_or_else(|| ApiError::not_found("There is no active session."))?;

    if session.client(client_id).is_none() {
        return Err(ApiError::not_found(
            "This client is no longer in the session.",
        ));
    }

    let round_canceled = session.remove_client(client_id);

    Ok(Json(RemoveClientResponse {
        session: session.view(&base_url),
        removed_client_id: client_id,
        round_canceled,
    }))
}

async fn session_qr(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let base_url = state.base_url(&headers);
    let register_url = {
        let server = state.inner.read().await;
        server
            .session
            .as_ref()
            .ok_or_else(|| ApiError::not_found("There is no active session."))?
            .view(&base_url)
            .register_url
    };

    let code = qrcode::QrCode::new(register_url.as_bytes()).map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The QR code could not be generated.",
        )
    })?;

    let svg = code
        .render::<svg::Color>()
        .min_dimensions(320, 320)
        .quiet_zone(true)
        .dark_color(svg::Color("#132225"))
        .light_color(svg::Color("#fffdf8"))
        .build();

    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("image/svg+xml"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        svg,
    )
        .into_response())
}

async fn validate_registration_session(
    State(state): State<AppState>,
    Path(session_id): Path<Uuid>,
    Query(query): Query<RegistrationSessionQuery>,
) -> Result<Json<Value>, ApiError> {
    let server = state.inner.read().await;
    let session = server
        .session
        .as_ref()
        .filter(|session| session.id == session_id)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "This session is no longer active. Ask the host for a new QR code.",
            )
            .with_code("sessionEnded")
        })?;

    if let Some(client_id) = query.client_id
        && session.client(client_id).is_none()
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "This client is no longer registered for this session.",
        )
        .with_code("clientRemoved"));
    }

    Ok(Json(json!({ "valid": true })))
}

async fn client_state(
    State(state): State<AppState>,
    Query(query): Query<ClientStateQuery>,
) -> Result<Json<ClientStateResponse>, ApiError> {
    let server = state.inner.read().await;
    let session = server
        .session
        .as_ref()
        .filter(|session| session.id == query.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active. Ask the host for a new QR code.")
                .with_code("sessionEnded")
        })?;

    Ok(Json(client_state_response(session, query.client_id)?))
}

fn client_state_response(
    session: &Session,
    client_id: Uuid,
) -> Result<ClientStateResponse, ApiError> {
    let client = session.client(client_id).ok_or_else(|| {
        ApiError::not_found("This client is no longer registered for this session.")
            .with_code("clientRemoved")
    })?;

    let round = session.round.as_ref();
    let players = session
        .clients
        .iter()
        .map(|entry| ScoreboardPlayerView {
            name: entry.name.clone(),
            score: entry.score,
            tile_count: entry.rack.len(),
            is_self: entry.id == client_id,
            is_current_turn: round.is_some_and(|round| round.current_player_id == entry.id),
        })
        .collect::<Vec<_>>();

    let round_view = round.map(|round| {
        let waiting = !round.participants.contains(&client_id);
        let current_player_name = session
            .client(round.current_player_id)
            .map(|player| player.name.clone())
            .unwrap_or_else(|| "Unknown player".to_owned());

        ClientRoundView {
            number: round.number,
            current_player_id: round.current_player_id,
            current_player_name,
            turn_started_at: system_time_millis(round.turn_started_at),
            turn_elapsed_seconds: elapsed_seconds(round.turn_started_at),
            pool_tile_count: round.pool.len(),
            is_current_player: round.current_player_id == client_id,
            waiting,
            table: round.table.clone(),
            // Never expose another player's rack.
            rack: if waiting {
                Vec::new()
            } else {
                client.rack.clone()
            },
        }
    });

    Ok(ClientStateResponse {
        session_id: session.id,
        client: ClientSummaryView {
            name: client.name.clone(),
            uuid: client.id,
            score: client.score,
        },
        players,
        round: round_view,
    })
}

async fn register_client(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<RegistrationResponse>), ApiError> {
    let name = normalize_name(&payload.name)?;
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::conflict(
                "This session is no longer active. Scan the current QR code to join.",
            )
            .with_code("sessionEnded")
        })?;

    if session.client(payload.client_id).is_some() {
        return Err(
            ApiError::conflict("This device is already registered for this session.")
                .with_code("duplicateClient"),
        );
    }

    if session.round.is_none() && session.clients.len() >= 4 {
        return Err(ApiError::conflict(
            "This session already has four players. Ask the host to start a new session.",
        )
        .with_code("sessionFull"));
    }

    session.clients.push(ClientRecord {
        id: payload.client_id,
        name: name.clone(),
        score: 0,
        rack: Vec::new(),
    });

    Ok((
        StatusCode::CREATED,
        Json(RegistrationResponse {
            client_id: payload.client_id,
            name: name.clone(),
            score: 0,
            greeting: format!("Welcome, {name}!"),
            message:
                "You are registered for this session. Keep this page open until the round begins."
                    .to_owned(),
        }),
    ))
}

fn normalize_name(raw_name: &str) -> Result<String, ApiError> {
    let name = raw_name.split_whitespace().collect::<Vec<_>>().join(" ");

    if name.is_empty() {
        return Err(ApiError::bad_request("Please enter your name."));
    }

    if name.chars().count() > MAX_NAME_CHARS {
        return Err(ApiError::bad_request(format!(
            "Please use no more than {MAX_NAME_CHARS} characters for your name."
        )));
    }

    Ok(name)
}

async fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "Not found")
}

/// Unknown API paths keep the JSON error contract. Unknown browser paths are
/// handed to the SPA so it can render its own not-found page, while still
/// reporting HTTP 404.
async fn spa_fallback(request: Request) -> Response {
    if request.uri().path().starts_with("/api/") {
        return not_found().await.into_response();
    }

    if request.method() != Method::GET && request.method() != Method::HEAD {
        return not_found().await.into_response();
    }

    (
        StatusCode::NOT_FOUND,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        INDEX_HTML,
    )
        .into_response()
}

/// Apply a small set of hardening headers to every response. TLS itself is
/// expected to be terminated by the deployment's HTTPS endpoint or reverse
/// proxy; `PUBLIC_BASE_URL` supplies the https origin used in QR codes there.
async fn security_headers(request: Request, next: Next) -> Response {
    let is_api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    if is_api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }

    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; base-uri 'none'; object-src 'none'; frame-ancestors 'none'; form-action 'self'; img-src 'self' data:; script-src 'self'; style-src 'self'; connect-src 'self'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );

    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn full_tile_set_has_the_rummikub_composition() {
        let tiles = full_tile_set();
        assert_eq!(tiles.len(), 106);

        let mut ids = HashSet::new();
        let mut numbered = 0;
        let mut jokers = 0;

        for tile in &tiles {
            match tile {
                Tile::Number { id, color, value } => {
                    numbered += 1;
                    assert!((1..=13).contains(value));
                    assert!(TileColor::ALL.contains(color));
                    assert!(ids.insert(id.clone()), "duplicate tile id {id}");
                }
                Tile::Joker { id } => {
                    jokers += 1;
                    assert!(ids.insert(id.clone()), "duplicate joker id {id}");
                }
            }
        }

        assert_eq!(numbered, 104);
        assert_eq!(jokers, 2);

        for color in TileColor::ALL {
            for value in 1..=13 {
                let copies = tiles
                    .iter()
                    .filter(|tile| {
                        matches!(
                            tile,
                            Tile::Number {
                                color: tile_color,
                                value: tile_value,
                                ..
                            } if *tile_color == color && *tile_value == value
                        )
                    })
                    .count();
                assert_eq!(copies, 2, "{color:?} {value} should appear twice");
            }
        }
    }

    #[test]
    fn shuffle_is_a_permutation() {
        let mut tiles = full_tile_set();
        let before = tiles.clone();
        shuffle(&mut tiles);

        assert_eq!(tiles.len(), before.len());
        let mut before_ids = before
            .iter()
            .map(|tile| match tile {
                Tile::Number { id, .. } | Tile::Joker { id } => id.clone(),
            })
            .collect::<Vec<_>>();
        let mut after_ids = tiles
            .iter()
            .map(|tile| match tile {
                Tile::Number { id, .. } | Tile::Joker { id } => id.clone(),
            })
            .collect::<Vec<_>>();
        before_ids.sort();
        after_ids.sort();
        assert_eq!(before_ids, after_ids);
    }
}
