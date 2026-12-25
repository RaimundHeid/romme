use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use romme::{AppState, app as build_app};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const ADMIN_PASSWORD: &str = "Pb96wMZj";

fn test_app() -> Router {
    build_app(AppState::with_admin_password(
        Some("https://romme.example".to_owned()),
        ADMIN_PASSWORD,
    ))
}

fn test_app_over_plain_http() -> Router {
    build_app(AppState::with_admin_password(
        Some("http://localhost:3000".to_owned()),
        ADMIN_PASSWORD,
    ))
}

async fn send_request(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    cookie: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, bytes.to_vec())
}

async fn login_cookie(app: &Router) -> String {
    let (status, headers, _) = send_request(
        app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": ADMIN_PASSWORD })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    headers
        .get(header::SET_COOKIE)
        .expect("login should set a cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

async fn request(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let cookie = if uri.starts_with("/api/admin/") && uri != "/api/admin/login" {
        Some(login_cookie(app).await)
    } else {
        None
    };
    send_request(app, method, uri, body, cookie.as_deref()).await
}

async fn request_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, _, bytes) = request(app, method, uri, body).await;
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("response should be JSON")
    };
    (status, json)
}

async fn start_session(app: &Router) -> Value {
    let (status, json) = request_json(app, Method::POST, "/api/admin/session", None).await;
    assert_eq!(status, StatusCode::OK);
    json["session"].clone()
}

async fn admin_session(app: &Router) -> Value {
    let (status, json) = request_json(app, Method::GET, "/api/admin/session", None).await;
    assert_eq!(status, StatusCode::OK);
    json
}

fn registration_body(session_id: &str, player_id: Uuid, name: &str) -> Value {
    json!({
        "sessionId": session_id,
        "playerId": player_id,
        "name": name,
    })
}

async fn register_player(app: &Router, session_id: &str, name: &str) -> Uuid {
    let player_id = Uuid::new_v4();
    let (status, registration) = request_json(
        app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, player_id, name)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(registration["name"], name);
    player_id
}

async fn start_round(app: &Router) -> Value {
    let admin = admin_session(app).await;
    let session = &admin["session"];
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = session["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|player| player["uuid"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();

    for player_id in players {
        let (status, _) = request_json(
            app,
            Method::POST,
            "/api/player/start",
            Some(json!({
                "sessionId": session_id,
                "playerId": player_id,
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    let admin = admin_session(app).await;
    admin["session"]["round"].clone()
}

async fn player_state(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::GET,
        &format!("/api/player/state?sessionId={session_id}&playerId={player_id}"),
        None,
    )
    .await
}

fn tile_ids(rack: &Value) -> Vec<String> {
    rack.as_array()
        .expect("rack should be an array")
        .iter()
        .map(|tile| tile["id"].as_str().expect("tile id").to_owned())
        .collect()
}

async fn move_tiles(
    app: &Router,
    session_id: &str,
    player_id: Uuid,
    table: Value,
    rack: Value,
) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/move",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
            "table": table,
            "rack": rack,
        })),
    )
    .await
}

async fn check_turn(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/check",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
        })),
    )
    .await
}

async fn start_player(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/start",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
        })),
    )
    .await
}

async fn leave_player(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/leave",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
        })),
    )
    .await
}

async fn draw_tile(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/draw",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
        })),
    )
    .await
}

async fn restore_turn(app: &Router, session_id: &str, player_id: Uuid) -> (StatusCode, Value) {
    request_json(
        app,
        Method::POST,
        "/api/player/restore",
        Some(json!({
            "sessionId": session_id,
            "playerId": player_id,
        })),
    )
    .await
}

#[tokio::test]
async fn starts_without_an_active_session() {
    let app = test_app();
    let (status, json) = request_json(&app, Method::GET, "/api/admin/session", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["session"], Value::Null);
}

#[tokio::test]
async fn admin_auth_reports_whether_the_request_is_authenticated() {
    let app = test_app();

    let (status, _, bytes) = send_request(&app, Method::GET, "/api/admin/auth", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["authenticated"], false);

    let cookie = login_cookie(&app).await;
    let (status, _, bytes) =
        send_request(&app, Method::GET, "/api/admin/auth", None, Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK);
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["authenticated"], true);
}

#[tokio::test]
async fn admin_routes_require_authentication() {
    let app = test_app();

    for (method, uri) in [
        (Method::GET, "/api/admin/session"),
        (Method::POST, "/api/admin/session"),
        (Method::GET, "/api/admin/session/qr.svg"),
        (
            Method::DELETE,
            "/api/admin/session/players/00000000-0000-0000-0000-000000000000",
        ),
    ] {
        let (status, _, _) = send_request(&app, method, uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn admin_login_rejects_a_wrong_password() {
    let app = test_app();
    let (status, headers, _) = send_request(
        &app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": "not-the-password" })),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn repeated_failed_logins_are_rate_limited() {
    let app = test_app();

    for _ in 0..4 {
        let (status, _, _) = send_request(
            &app,
            Method::POST,
            "/api/admin/login",
            Some(json!({ "password": "wrong" })),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    // The fifth failure hits the limit and is itself rejected with 429.
    let (status, _, _) = send_request(
        &app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": "wrong" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    // The correct password does not bypass the window once it is blocked.
    let (status, _, _) = send_request(
        &app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": ADMIN_PASSWORD })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn login_sets_a_hardened_cookie_over_https() {
    let app = test_app();
    let (status, headers, _) = send_request(
        &app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": ADMIN_PASSWORD })),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(cookie.contains("romme_admin="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Secure"));
    assert!(cookie.contains("Max-Age=28800"));
}

#[tokio::test]
async fn login_cookie_is_not_secure_over_plain_http() {
    let app = test_app_over_plain_http();
    let (status, headers, _) = send_request(
        &app,
        Method::POST,
        "/api/admin/login",
        Some(json!({ "password": ADMIN_PASSWORD })),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(!cookie.contains("Secure"));
}

#[tokio::test]
async fn starts_a_session_and_returns_the_public_registration_link() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();

    assert!(Uuid::parse_str(session_id).is_ok());
    assert!(session["createdAt"].as_u64().unwrap() > 0);
    assert_eq!(
        session["registerUrl"],
        format!("https://romme.example/player/register?session={session_id}")
    );
    assert_eq!(session["qrUrl"], "/api/admin/session/qr.svg");
    assert_eq!(session["players"], json!([]));

    let (status, headers, svg) =
        request(&app, Method::GET, "/api/admin/session/qr.svg", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "image/svg+xml");
    assert!(String::from_utf8_lossy(&svg).contains("<svg"));
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
}

#[tokio::test]
async fn rebuilding_a_session_deletes_the_previous_session_and_its_players() {
    let app = test_app();
    let first = start_session(&app).await;
    let first_id = first["id"].as_str().unwrap().to_owned();
    register_player(&app, &first_id, "Ada").await;

    let (status, created) = request_json(&app, Method::POST, "/api/admin/session", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created["terminatedSessionId"], first_id);
    assert_eq!(created["session"]["players"], json!([]));
    assert_eq!(created["session"]["round"], Value::Null);

    let second_id = created["session"]["id"].as_str().unwrap();
    assert_ne!(second_id, first_id);
    assert_eq!(
        created["session"]["registerUrl"],
        format!("https://romme.example/player/register?session={second_id}")
    );

    // The old registration URL no longer validates or accepts players.
    let (status, json) = request_json(
        &app,
        Method::GET,
        &format!("/api/player/register/session/{first_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "sessionEnded");

    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(&first_id, Uuid::new_v4(), "Grace")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The new session starts empty.
    assert_eq!(admin_session(&app).await["session"]["players"], json!([]));
}

#[tokio::test]
async fn registers_a_player_and_lists_name_uuid_and_score_for_the_admin() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();
    let player_id = Uuid::new_v4();

    let (status, registration) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(
            session_id,
            player_id,
            "  Ada   Lovelace ",
        )),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(registration["name"], "Ada Lovelace");
    assert_eq!(registration["playerId"], player_id.to_string());
    assert_eq!(registration["score"], 0);
    assert_eq!(registration["greeting"], "Welcome, Ada Lovelace!");
    assert!(
        registration["message"]
            .as_str()
            .unwrap()
            .contains("registered")
    );

    let admin_session = admin_session(&app).await;
    let players = admin_session["session"]["players"].as_array().unwrap();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0]["name"], "Ada Lovelace");
    assert_eq!(players[0]["uuid"], player_id.to_string());
    assert_eq!(players[0]["score"], 0);
}

#[tokio::test]
async fn rejects_duplicate_player_registrations() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();
    let player_id = Uuid::new_v4();

    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, player_id, "Ada")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, player_id, "Ada again")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn rejects_registration_without_an_active_session() {
    let app = test_app();
    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(
            &Uuid::new_v4().to_string(),
            Uuid::new_v4(),
            "Ada",
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn validates_only_the_active_registration_session() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();

    let (status, json) = request_json(
        &app,
        Method::GET,
        &format!("/api/player/register/session/{session_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["valid"], true);

    let (status, _) = request_json(
        &app,
        Method::GET,
        &format!("/api/player/register/session/{}", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn admin_can_remove_a_player_from_the_session() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;

    let (status, removed) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{ada}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["removedPlayerId"], ada.to_string());

    let admin_session = admin_session(&app).await;
    let players = admin_session["session"]["players"].as_array().unwrap();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0]["uuid"], grace.to_string());

    let (status, _) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{ada}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The removed device can no longer validate its registration, while the
    // still-active session itself remains valid.
    let (status, json) = request_json(
        &app,
        Method::GET,
        &format!("/api/player/register/session/{session_id}?playerId={ada}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "playerRemoved");

    let (status, _) = request_json(
        &app,
        Method::GET,
        &format!("/api/player/register/session/{session_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn removing_a_player_without_a_session_is_not_found() {
    let app = test_app();
    let (status, _) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{}", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn validates_player_names() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();

    for name in ["", "   ", "\t\n"] {
        let (status, _) = request_json(
            &app,
            Method::POST,
            "/api/player/register",
            Some(registration_body(session_id, Uuid::new_v4(), name)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "name {name:?}");
    }

    let too_long = "a".repeat(81);
    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, Uuid::new_v4(), &too_long)),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The maximum length is accepted.
    let longest = "b".repeat(80);
    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, Uuid::new_v4(), &longest)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn serves_the_spa_and_both_language_catalogs() {
    let app = test_app();

    let (status, headers, body) = send_request(&app, Method::GET, "/admin", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("Romme"));
    assert!(html.contains("/assets/app.js"));
    assert!(html.contains("/assets/i18n.js"));

    let (status, headers, _) =
        send_request(&app, Method::GET, "/player/register", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );

    for path in ["/player", "/player/game"] {
        let (status, headers, _) = send_request(&app, Method::GET, path, None, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            "text/html; charset=utf-8",
            "{path}"
        );
    }

    let (status, _, body) = send_request(&app, Method::GET, "/assets/app.js", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let app_js = String::from_utf8_lossy(&body);
    assert!(app_js.contains("mountAdmin"));
    assert!(app_js.contains("mountRegister"));

    let (status, _, body) = send_request(&app, Method::GET, "/assets/i18n.js", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let i18n = String::from_utf8_lossy(&body);
    assert!(i18n.contains("ROMME_I18N"));
    assert!(i18n.contains("admin.startNew"));
    assert!(i18n.contains("Willkommen"));

    let (status, headers, body) =
        send_request(&app, Method::GET, "/assets/styles.css", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/css; charset=utf-8"
    );
    assert!(String::from_utf8_lossy(&body).contains("--coral"));

    let (status, headers, _) = send_request(&app, Method::GET, "/favicon.svg", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "image/svg+xml");
}

#[tokio::test]
async fn redirects_the_root_to_the_admin_page_and_404s_unknown_paths() {
    let app = test_app();

    let (status, headers, _) = send_request(&app, Method::GET, "/", None, None).await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/admin");

    let (status, headers, body) = send_request(&app, Method::GET, "/nope", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert!(String::from_utf8_lossy(&body).contains("Romme"));

    // Unknown API paths keep the JSON error contract.
    let (status, _, body) = send_request(&app, Method::GET, "/api/nope", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(String::from_utf8_lossy(&body).contains("Not found"));
}

#[tokio::test]
async fn applies_security_headers_and_disables_api_caching() {
    let app = test_app();
    let (status, headers, _) =
        send_request(&app, Method::GET, "/api/admin/session", None, None).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
    assert!(
        headers
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    assert_eq!(
        headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert_eq!(headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(headers.get(header::REFERRER_POLICY).unwrap(), "no-referrer");
}

#[tokio::test]
async fn starts_a_round_and_deals_fourteen_hidden_tiles_to_every_player() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
        register_player(&app, &session_id, "Linus").await,
        register_player(&app, &session_id, "Margaret").await,
    ];

    let round = start_round(&app).await;
    assert_eq!(round["number"], 1);
    assert_eq!(round["participantCount"], 4);
    assert_eq!(round["tableTileCount"], 0);
    assert_eq!(round["poolTileCount"], 50);
    let current_player_id = round["currentPlayerId"].as_str().unwrap();
    assert!(players.iter().any(|id| id.to_string() == current_player_id));

    let admin = admin_session(&app).await;
    let admin_players = admin["session"]["players"].as_array().unwrap();
    assert_eq!(admin_players.len(), 4);
    for player in admin_players {
        assert_eq!(player["tileCount"], 14);
    }

    let mut all_tile_ids = Vec::new();
    let mut current_turns = 0;
    for player in players {
        let (status, state) = player_state(&app, &session_id, player).await;
        assert_eq!(status, StatusCode::OK);

        let round = &state["round"];
        assert_eq!(round["rack"].as_array().unwrap().len(), 14);
        assert_eq!(round["table"], json!([]));
        assert_eq!(round["poolTileCount"], 50);
        assert!(round["turnStartedAt"].as_u64().unwrap() > 0);
        assert!(round["turnElapsedSeconds"].as_u64().is_some());

        let players_view = state["players"].as_array().unwrap();
        assert_eq!(players_view.len(), 4);
        for entry in players_view {
            assert!(entry.get("rack").is_none(), "other racks must stay hidden");
            assert!(entry["tileCount"].as_u64().is_some());
        }

        if round["isCurrentPlayer"].as_bool().unwrap() {
            current_turns += 1;
        }

        let ids = tile_ids(&round["rack"]);
        assert_eq!(ids.len(), 14);
        all_tile_ids.extend(ids);
    }

    assert_eq!(current_turns, 1);
    let unique = all_tile_ids
        .iter()
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), 56, "each dealt tile must be unique");
}

#[tokio::test]
async fn a_round_needs_at_least_two_players() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();
    let ada = register_player(&app, session_id, "Ada").await;

    let (status, state) = start_player(&app, session_id, ada).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["startReady"], true);
    assert_eq!(state["round"], Value::Null);
    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"], Value::Null);
}

#[tokio::test]
async fn registration_is_capped_at_eight_before_a_round() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();

    for name in [
        "Ada", "Grace", "Linus", "Margaret", "Barbara", "Donald", "Ken", "Dennis",
    ] {
        register_player(&app, session_id, name).await;
    }

    let ninth = Uuid::new_v4();
    let (status, json) = request_json(
        &app,
        Method::POST,
        "/api/player/register",
        Some(registration_body(session_id, ninth, "Brian")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "sessionFull");

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["players"].as_array().unwrap().len(), 8);
}

#[tokio::test]
async fn late_joiners_get_tiles_from_the_current_pool() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;

    let round = start_round(&app).await;
    assert!(round["currentPlayerId"].as_str().is_some());
    assert_eq!(round["poolTileCount"], 78);

    let linus = register_player(&app, &session_id, "Linus").await;
    let (status, state) = player_state(&app, &session_id, linus).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["round"]["rack"].as_array().unwrap().len(), 14);
    assert_eq!(state["round"]["poolTileCount"], 64);
    assert_eq!(state["round"]["isCurrentPlayer"], false);

    let players = state["players"].as_array().unwrap();
    assert_eq!(players.len(), 3);
    let linus_view = players
        .iter()
        .find(|entry| entry["name"] == "Linus")
        .unwrap();
    assert_eq!(linus_view["tileCount"], 14);
    assert_eq!(linus_view["isCurrentTurn"], false);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["participantCount"], 3);
    assert_eq!(admin["session"]["round"]["poolTileCount"], 64);

    for player in [ada, grace] {
        let (status, state) = player_state(&app, &session_id, player).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(state["round"]["rack"].as_array().unwrap().len(), 14);
        assert_eq!(state["players"].as_array().unwrap().len(), 3);
    }
}

#[tokio::test]
async fn a_round_cannot_be_started_twice() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();
    let ada = register_player(&app, session_id, "Ada").await;
    register_player(&app, session_id, "Grace").await;

    start_round(&app).await;

    let (status, json) = start_player(&app, session_id, ada).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "roundActive");
}

#[tokio::test]
async fn removing_a_player_during_a_round_updates_the_remaining_hands() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;
    let linus = register_player(&app, &session_id, "Linus").await;

    start_round(&app).await;

    let (status, removed) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{linus}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["roundCanceled"], false);
    assert_eq!(removed["session"]["round"]["participantCount"], 2);

    let (status, state) = player_state(&app, &session_id, linus).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(state["code"], "playerRemoved");

    for player in [ada, grace] {
        let (status, state) = player_state(&app, &session_id, player).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(state["round"]["rack"].as_array().unwrap().len(), 14);
        assert_eq!(state["players"].as_array().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn removing_down_to_one_player_cancels_the_round() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;

    start_round(&app).await;

    let (status, removed) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{grace}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["roundCanceled"], true);
    assert_eq!(removed["session"]["round"], Value::Null);
    assert_eq!(removed["session"]["players"][0]["tileCount"], 0);

    let (status, state) = player_state(&app, &session_id, ada).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["round"], Value::Null);
    assert_eq!(state["players"][0]["tileCount"], 0);
}

#[tokio::test]
async fn player_state_rejects_unknown_sessions_and_players() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap();
    let ada = register_player(&app, session_id, "Ada").await;

    let (status, json) = player_state(&app, &Uuid::new_v4().to_string(), ada).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "sessionEnded");

    let (status, json) = player_state(&app, session_id, Uuid::new_v4()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "playerRemoved");
}

#[tokio::test]
async fn removing_the_current_player_hands_the_turn_to_another_player() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
        register_player(&app, &session_id, "Linus").await,
    ];

    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap().to_owned();
    let removed = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .expect("the current player must be a registered player");

    let (status, removed_session) = request_json(
        &app,
        Method::DELETE,
        &format!("/api/admin/session/players/{removed}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed_session["roundCanceled"], false);

    let new_round = &removed_session["session"]["round"];
    assert_eq!(new_round["participantCount"], 2);
    let new_current = new_round["currentPlayerId"].as_str().unwrap();
    assert_ne!(new_current, current_id);
    assert!(
        players
            .iter()
            .any(|player| player.to_string() == new_current)
    );

    let (status, state) = player_state(&app, &session_id, removed).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(state["code"], "playerRemoved");

    for player in players.iter().filter(|player| **player != removed) {
        let (status, state) = player_state(&app, &session_id, *player).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(state["round"]["currentPlayerId"], new_current);
        assert_eq!(state["round"]["rack"].as_array().unwrap().len(), 14);
    }
}

#[tokio::test]
async fn current_player_can_move_a_tile_to_the_table_and_back() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (status, state) = player_state(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    let rack = state["round"]["rack"].as_array().unwrap();
    let first_tile = rack[0]["id"].as_str().unwrap().to_owned();
    let remaining = rack[1..]
        .iter()
        .map(|tile| tile["id"].as_str().unwrap())
        .collect::<Vec<_>>();

    let (status, moved) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[first_tile.clone()]]),
        json!(remaining),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(moved["round"]["table"].as_array().unwrap().len(), 1);
    assert_eq!(moved["round"]["table"][0][0]["id"], first_tile);
    assert_eq!(moved["round"]["rack"].as_array().unwrap().len(), 13);
    assert_eq!(moved["round"]["retrievableTileIds"], json!([first_tile]));

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["tableTileCount"], 1);
    assert_eq!(admin["session"]["players"][0]["ready"], false);

    let other = players.iter().find(|player| **player != current).unwrap();
    let (status, other_state) = player_state(&app, &session_id, *other).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(other_state["round"]["table"][0][0]["id"], first_tile);

    // The player can take the same tile back into their rack.
    let (status, restored) = move_tiles(
        &app,
        &session_id,
        current,
        json!([]),
        json!(
            moved["round"]["rack"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tile| tile["id"].as_str().unwrap())
                .chain(std::iter::once(first_tile.as_str()))
                .collect::<Vec<_>>()
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["round"]["table"], json!([]));
    assert_eq!(restored["round"]["rack"].as_array().unwrap().len(), 14);
}

#[tokio::test]
async fn only_the_current_player_may_move_tiles() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let other = players
        .iter()
        .copied()
        .find(|player| player.to_string() != current_id)
        .unwrap();

    let (_status, state) = player_state(&app, &session_id, other).await;
    let rack = state["round"]["rack"].as_array().unwrap();
    let first_tile = rack[0]["id"].as_str().unwrap().to_owned();
    let remaining = rack[1..]
        .iter()
        .map(|tile| tile["id"].as_str().unwrap())
        .collect::<Vec<_>>();

    let (status, json) = move_tiles(
        &app,
        &session_id,
        other,
        json!([[first_tile]]),
        json!(remaining),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "notYourTurn");
}

#[tokio::test]
async fn moves_must_partition_the_tiles_of_the_turn() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (_, state) = player_state(&app, &session_id, current).await;
    let rack = state["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();

    let (status, json) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[rack[0].clone()]]),
        json!(rack),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["code"], "invalidMove");

    let missing = &rack[..rack.len() - 1];
    let (status, json) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[rack[0].clone()]]),
        json!(missing),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["code"], "invalidMove");

    let (status, json) = move_tiles(
        &app,
        &session_id,
        current,
        json!([["unknown-tile"]]),
        json!(rack[1..]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["code"], "invalidMove");

    let (status, json) = move_tiles(&app, &session_id, current, json!([[]]), json!(rack)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["code"], "invalidMove");
}

#[tokio::test]
async fn failed_check_restores_the_turn_start_state_and_returns_wrong_tiles() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (_, state) = player_state(&app, &session_id, current).await;
    let rack = state["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let tile = rack[0].clone();

    let (status, moved) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[tile.clone()]]),
        json!(rack[1..]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, checked) = check_turn(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(checked["valid"], false);
    assert_eq!(checked["reason"], "invalidTable");
    assert!(
        checked["invalidTileIds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == &json!(tile))
    );
    assert_eq!(checked["state"]["round"]["table"], json!([]));
    assert_eq!(
        checked["state"]["round"]["rack"].as_array().unwrap().len(),
        14
    );
    assert_eq!(checked["state"]["round"]["currentPlayerId"], current_id);
    assert_eq!(checked["state"]["round"]["isCurrentPlayer"], true);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["tableTileCount"], 0);
    assert_eq!(moved["round"]["rack"].as_array().unwrap().len(), 13);
}

#[tokio::test]
async fn check_without_a_tile_draws_for_an_unmelded_player() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (status, checked) = check_turn(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(checked["valid"], true);
    assert_eq!(checked["noPlay"], true);
    assert!(checked["drawnTile"]["id"].as_str().is_some());
    assert_eq!(
        checked["state"]["round"]["rack"].as_array().unwrap().len(),
        15
    );
    assert_eq!(checked["state"]["round"]["poolTileCount"], 77);
    assert_eq!(checked["state"]["round"]["isCurrentPlayer"], false);
    assert_ne!(
        checked["state"]["round"]["currentPlayerId"],
        current.to_string()
    );
    assert_eq!(checked["state"]["round"]["table"], json!([]));
}

#[tokio::test]
async fn only_the_current_player_may_check_the_turn() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let other = players
        .iter()
        .copied()
        .find(|player| player.to_string() != current_id)
        .unwrap();

    let (status, json) = check_turn(&app, &session_id, other).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "notYourTurn");
}

#[tokio::test]
async fn drawing_a_tile_restores_the_turn_and_passes_it() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (_, state) = player_state(&app, &session_id, current).await;
    let rack = state["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let moved_tile = rack[0].clone();

    let (status, _) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[moved_tile.clone()]]),
        json!(rack[1..]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, drawn) = draw_tile(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    let drawn_tile_id = drawn["drawnTile"]["id"].as_str().unwrap();
    assert_eq!(drawn["state"]["round"]["table"], json!([]));
    assert_eq!(
        drawn["state"]["round"]["rack"].as_array().unwrap().len(),
        15
    );
    assert_eq!(drawn["state"]["round"]["poolTileCount"], 77);
    assert_eq!(drawn["state"]["round"]["isCurrentPlayer"], false);
    assert_ne!(
        drawn["state"]["round"]["currentPlayerId"],
        current.to_string()
    );
    let rack_after = drawn["state"]["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(rack_after.contains(&moved_tile.as_str()));
    assert!(rack_after.contains(&drawn_tile_id));

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["tableTileCount"], 0);
}

#[tokio::test]
async fn drawing_works_without_playing_and_after_a_failed_check() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    // A failed check restores the table and leaves the player on turn.
    let (_, state) = player_state(&app, &session_id, current).await;
    let rack = state["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let (status, _) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[rack[0].clone()]]),
        json!(rack[1..]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, checked) = check_turn(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(checked["valid"], false);
    assert_eq!(checked["state"]["round"]["isCurrentPlayer"], true);

    let (status, drawn) = draw_tile(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(drawn["state"]["round"]["table"], json!([]));
    assert_eq!(
        drawn["state"]["round"]["rack"].as_array().unwrap().len(),
        15
    );
    assert_eq!(drawn["state"]["round"]["isCurrentPlayer"], false);
}

#[tokio::test]
async fn only_the_current_player_may_draw() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let other = players
        .iter()
        .copied()
        .find(|player| player.to_string() != current_id)
        .unwrap();

    let (status, json) = draw_tile(&app, &session_id, other).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "notYourTurn");
}

#[tokio::test]
async fn drawing_without_playing_a_tile_is_allowed() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();

    let (status, drawn) = draw_tile(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(drawn["state"]["round"]["table"], json!([]));
    assert_eq!(
        drawn["state"]["round"]["rack"].as_array().unwrap().len(),
        15
    );
    assert_eq!(drawn["state"]["round"]["poolTileCount"], 77);
    assert_eq!(drawn["state"]["round"]["isCurrentPlayer"], false);
}

#[tokio::test]
async fn every_present_player_must_press_start() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;

    let (status, state) = start_player(&app, &session_id, ada).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["startReady"], true);
    assert_eq!(state["readyCount"], 1);
    assert_eq!(state["playerCount"], 2);
    assert_eq!(state["allReady"], false);
    assert_eq!(state["round"], Value::Null);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"], Value::Null);
    assert_eq!(admin["session"]["players"][0]["ready"], true);

    let (status, state) = start_player(&app, &session_id, grace).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["round"]["poolTileCount"], 78);
    assert_eq!(state["allReady"], false);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["participantCount"], 2);
    assert_eq!(admin["session"]["players"][0]["ready"], false);
}

#[tokio::test]
async fn a_player_can_leave_a_running_round_and_return_tiles() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
        register_player(&app, &session_id, "Linus").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let leaving = players
        .iter()
        .copied()
        .find(|player| player.to_string() != current_id)
        .unwrap();

    let (_, before) = player_state(&app, &session_id, leaving).await;
    let hand = before["round"]["rack"].as_array().unwrap().len();
    assert_eq!(hand, 14);
    let admin = admin_session(&app).await;
    let pool_before = admin["session"]["round"]["poolTileCount"].as_u64().unwrap();

    let (status, _) = leave_player(&app, &session_id, leaving).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["participantCount"], 2);
    assert_eq!(
        admin["session"]["round"]["poolTileCount"].as_u64().unwrap(),
        pool_before + hand as u64
    );
    let (status, state) = player_state(&app, &session_id, leaving).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(state["code"], "playerRemoved");
}

#[tokio::test]
async fn leaving_an_unready_player_can_start_the_lobby() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    let grace = register_player(&app, &session_id, "Grace").await;
    let linus = register_player(&app, &session_id, "Linus").await;

    assert_eq!(start_player(&app, &session_id, ada).await.0, StatusCode::OK);
    assert_eq!(
        start_player(&app, &session_id, grace).await.0,
        StatusCode::OK
    );
    let (status, _) = leave_player(&app, &session_id, linus).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let admin = admin_session(&app).await;
    assert_eq!(admin["session"]["round"]["participantCount"], 2);
    assert_eq!(admin["session"]["players"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_mid_round_player_gets_pool_tiles_and_a_zero_score() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    register_player(&app, &session_id, "Ada").await;
    register_player(&app, &session_id, "Grace").await;
    start_round(&app).await;

    let linus = register_player(&app, &session_id, "Linus").await;
    let (status, state) = player_state(&app, &session_id, linus).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["round"]["rack"].as_array().unwrap().len(), 14);
    assert_eq!(state["round"]["poolTileCount"], 64);
    assert_eq!(state["player"]["score"], 0);
    let linus_view = state["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "Linus")
        .unwrap();
    assert_eq!(linus_view["score"], 0);
    assert_eq!(linus_view["tileCount"], 14);
}

#[tokio::test]
async fn restoring_a_turn_reverts_table_and_rack_without_drawing_or_passing() {
    let app = test_app();
    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let players = [
        register_player(&app, &session_id, "Ada").await,
        register_player(&app, &session_id, "Grace").await,
    ];
    let round = start_round(&app).await;
    let current_id = round["currentPlayerId"].as_str().unwrap();
    let current = players
        .iter()
        .copied()
        .find(|player| player.to_string() == current_id)
        .unwrap();
    let other = players.iter().copied().find(|p| *p != current).unwrap();

    let (_, state) = player_state(&app, &session_id, current).await;
    let pool_before = state["round"]["poolTileCount"].as_u64().unwrap();
    let rack = state["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let moved_tile = rack[0].clone();

    let (status, _) = move_tiles(
        &app,
        &session_id,
        current,
        json!([[moved_tile.clone()]]),
        json!(rack[1..]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Non-current player cannot restore.
    let (status, _) = restore_turn(&app, &session_id, other).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, restored) = restore_turn(&app, &session_id, current).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["state"]["round"]["table"], json!([]));
    assert_eq!(
        restored["state"]["round"]["rack"].as_array().unwrap().len(),
        14
    );
    assert_eq!(restored["state"]["round"]["poolTileCount"], pool_before);
    assert_eq!(restored["state"]["round"]["isCurrentPlayer"], true);
    assert_eq!(
        restored["state"]["round"]["currentPlayerId"],
        current.to_string()
    );
    let rack_after = restored["state"]["round"]["rack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(rack_after.contains(&moved_tile.as_str()));
}

#[tokio::test]
async fn admin_can_configure_turn_timeout_within_bounds() {
    let app = test_app();
    let (_, initial) = request_json(&app, Method::GET, "/api/admin/session", None).await;
    assert_eq!(initial["turnTimeoutSeconds"], 0);

    // Reject values above 300.
    let (status, error) = request_json(
        &app,
        Method::PUT,
        "/api/admin/settings",
        Some(json!({ "turnTimeoutSeconds": 301 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["code"], "invalidTurnTimeout");

    // Accept valid values in 0..=300.
    let (status, updated) = request_json(
        &app,
        Method::PUT,
        "/api/admin/settings",
        Some(json!({ "turnTimeoutSeconds": 60 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["turnTimeoutSeconds"], 60);

    let session = start_session(&app).await;
    let session_id = session["id"].as_str().unwrap().to_owned();
    let ada = register_player(&app, &session_id, "Ada").await;
    register_player(&app, &session_id, "Grace").await;
    start_round(&app).await;

    let (status, state) = player_state(&app, &session_id, ada).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["round"]["turnTimeoutSeconds"], 60);
    assert!(
        state["round"]["turnRemainingSeconds"].as_u64().unwrap() <= 60
            && state["round"]["turnRemainingSeconds"].as_u64().unwrap() > 0
    );

    // Disable timeout again.
    let (status, disabled) = request_json(
        &app,
        Method::PUT,
        "/api/admin/settings",
        Some(json!({ "turnTimeoutSeconds": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["turnTimeoutSeconds"], 0);
}
