use std::{
    collections::{HashMap, HashSet},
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
    turn_order: Vec<Uuid>,
    next_starter_index: usize,
}

impl Session {
    fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            clients: Vec::new(),
            round: None,
            created_at: SystemTime::now(),
            turn_order: Vec::new(),
            next_starter_index: 0,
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

    /// Build the random turn order before the first round, then keep it in
    /// sync with later registrations and removals. Late registrants join at
    /// the end; the position of the next round's starter is retained.
    fn sync_turn_order(&mut self) {
        let client_ids = self
            .clients
            .iter()
            .map(|client| client.id)
            .collect::<Vec<_>>();

        if self.turn_order.is_empty() {
            self.turn_order = client_ids;
            shuffle(&mut self.turn_order);
            self.next_starter_index = 0;
            return;
        }

        self.turn_order
            .retain(|client_id| client_ids.contains(client_id));
        for client_id in client_ids {
            if !self.turn_order.contains(&client_id) {
                self.turn_order.push(client_id);
            }
        }

        if self.turn_order.is_empty() {
            self.next_starter_index = 0;
        } else {
            self.next_starter_index %= self.turn_order.len();
        }
    }

    /// Deal 14 tiles to every registered player. Romme supports two to four
    /// players per round. A shuffled turn order is created before the first
    /// round and kept for later rounds and every turn.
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

        self.sync_turn_order();
        let turn_order = self.turn_order.clone();
        let start_index = self.next_starter_index % turn_order.len();
        let first_player = turn_order[start_index];
        self.next_starter_index = (start_index + 1) % turn_order.len();

        let mut deck = full_tile_set();
        shuffle(&mut deck);
        let mut deck = deck.into_iter();

        for client in &mut self.clients {
            client.rack = deck.by_ref().take(14).collect();
            client.has_initial_meld = false;
            client.turn_rack_snapshot.clear();
        }
        let pool = deck.collect::<Vec<_>>();

        let participants = turn_order;
        let first_rack_snapshot = self
            .client(first_player)
            .map(|client| rack_tile_ids(&client.rack))
            .unwrap_or_default();

        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == first_player)
        {
            client.turn_rack_snapshot = first_rack_snapshot;
        }

        self.round = Some(Round {
            number: 1,
            participants,
            current_player_id: first_player,
            turn_started_at: SystemTime::now(),
            table: Vec::new(),
            turn_table_snapshot: Vec::new(),
            pool,
            winner_id: None,
            winner_gain: 0,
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
        let current_index = self
            .round
            .as_ref()
            .filter(|round| round.current_player_id == client_id)
            .and_then(|round| {
                round
                    .participants
                    .iter()
                    .position(|participant| *participant == client_id)
            });

        if let Some(position) = self
            .turn_order
            .iter()
            .position(|participant| *participant == client_id)
        {
            self.turn_order.remove(position);
            if position < self.next_starter_index && self.next_starter_index > 0 {
                self.next_starter_index -= 1;
            }
            if self.turn_order.is_empty() {
                self.next_starter_index = 0;
            } else {
                self.next_starter_index %= self.turn_order.len();
            }
        }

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
            } else if let Some(index) = current_index {
                next_current_player = Some(round.participants[index % round.participants.len()]);
            }
        }

        if round_canceled {
            self.round = None;
            for client in &mut self.clients {
                client.rack.clear();
                client.turn_rack_snapshot.clear();
            }
        } else if let Some(next_player) = next_current_player {
            let rack_snapshot = self
                .client(next_player)
                .map(|client| rack_tile_ids(&client.rack))
                .unwrap_or_default();
            let table_snapshot = self
                .round
                .as_ref()
                .map(|round| table_tile_ids(&round.table))
                .unwrap_or_default();

            if let Some(round) = self.round.as_mut() {
                round.current_player_id = next_player;
                round.turn_started_at = SystemTime::now();
                round.turn_table_snapshot = table_snapshot;
            }
            if let Some(client) = self
                .clients
                .iter_mut()
                .find(|client| client.id == next_player)
            {
                client.turn_rack_snapshot = rack_snapshot;
            }
        }

        round_canceled
    }

    /// Replace the table and the current player's rack with a new partition of
    /// the turn's tiles. Only the current player may move tiles, and only tiles
    /// the player had on their rack at the start of the turn may go back there.
    fn apply_move(
        &mut self,
        client_id: Uuid,
        table_ids: Vec<Vec<String>>,
        rack_ids: Vec<String>,
    ) -> Result<(), ApiError> {
        if self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some())
        {
            return Err(
                ApiError::conflict("The round is already complete.").with_code("roundFinished")
            );
        }

        let (table, rack, table_snapshot, rack_snapshot, current_player_id) = {
            let round = self
                .round
                .as_ref()
                .ok_or_else(|| ApiError::conflict("There is no active round."))?;
            let client = self.client(client_id).ok_or_else(|| {
                ApiError::not_found("This client is no longer registered for this session.")
                    .with_code("clientRemoved")
            })?;

            (
                round.table.clone(),
                client.rack.clone(),
                round.turn_table_snapshot.clone(),
                client.turn_rack_snapshot.clone(),
                round.current_player_id,
            )
        };

        if current_player_id != client_id {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "It is not your turn.")
                .with_code("notYourTurn"));
        }

        if table_ids.iter().any(|set| set.is_empty()) {
            return Err(
                ApiError::bad_request("A table set cannot be empty.").with_code("invalidMove")
            );
        }

        let rack_snapshot_set = rack_snapshot.iter().cloned().collect::<HashSet<_>>();
        let allowed_ids = table_snapshot
            .iter()
            .flatten()
            .cloned()
            .chain(rack_snapshot.iter().cloned())
            .collect::<HashSet<_>>();

        let mut requested_ids = HashSet::new();
        for tile_id in table_ids.iter().flatten().chain(rack_ids.iter()) {
            if !requested_ids.insert(tile_id.clone()) {
                return Err(
                    ApiError::bad_request("A tile can only appear once.").with_code("invalidMove")
                );
            }
            if !allowed_ids.contains(tile_id) {
                return Err(ApiError::bad_request("That tile is not part of this turn.")
                    .with_code("invalidMove"));
            }
        }

        if requested_ids.len() != allowed_ids.len() {
            return Err(ApiError::bad_request(
                "Every tile from this turn must stay on the table or in your rack.",
            )
            .with_code("invalidMove"));
        }

        if rack_ids
            .iter()
            .any(|tile_id| !rack_snapshot_set.contains(tile_id))
        {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "You can only take back tiles that were on your rack at the start of this turn.",
            )
            .with_code("notRetrievable"));
        }

        let mut tiles_by_id = HashMap::new();
        for tile in table.iter().flatten().chain(rack.iter()) {
            tiles_by_id.insert(tile.id().to_owned(), tile.clone());
        }
        if tiles_by_id.len() != allowed_ids.len() {
            return Err(ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The turn state is inconsistent.",
            ));
        }

        let new_table = table_ids
            .iter()
            .map(|set| {
                set.iter()
                    .map(|tile_id| {
                        tiles_by_id.get(tile_id).cloned().ok_or_else(|| {
                            ApiError::new(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "The turn state is inconsistent.",
                            )
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let new_table = normalize_table(new_table);
        let new_rack = rack_ids
            .iter()
            .map(|tile_id| {
                tiles_by_id.get(tile_id).cloned().ok_or_else(|| {
                    ApiError::new(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The turn state is inconsistent.",
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        if let Some(round) = self.round.as_mut() {
            round.table = new_table;
        }
        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == client_id)
        {
            client.rack = new_rack;
        }

        Ok(())
    }

    /// Restore the table and the current player's rack to the state they had at
    /// the start of the turn. The tiles are looked up by ID from the current
    /// table and rack, so all turn tiles must still be present.
    fn restore_turn_start(&mut self, client_id: Uuid) -> Result<(), ApiError> {
        let (table_snapshot, rack_snapshot, table, rack) = {
            let round = self
                .round
                .as_ref()
                .ok_or_else(|| ApiError::conflict("There is no active round."))?;
            let client = self.client(client_id).ok_or_else(|| {
                ApiError::not_found("This client is no longer registered for this session.")
                    .with_code("clientRemoved")
            })?;

            (
                round.turn_table_snapshot.clone(),
                client.turn_rack_snapshot.clone(),
                round.table.clone(),
                client.rack.clone(),
            )
        };

        let mut tiles_by_id = HashMap::new();
        for tile in table.iter().flatten().chain(rack.iter()) {
            tiles_by_id.insert(tile.id().to_owned(), tile.clone());
        }

        let restored_table = table_snapshot
            .iter()
            .map(|set| {
                set.iter()
                    .map(|tile_id| {
                        tiles_by_id.get(tile_id).cloned().ok_or_else(|| {
                            ApiError::new(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "The turn could not be restored.",
                            )
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let restored_rack = rack_snapshot
            .iter()
            .map(|tile_id| {
                tiles_by_id.get(tile_id).cloned().ok_or_else(|| {
                    ApiError::new(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "The turn could not be restored.",
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        if let Some(round) = self.round.as_mut() {
            round.table = restored_table;
        }
        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == client_id)
        {
            client.rack = restored_rack;
        }

        Ok(())
    }

    fn draw_pool_tile(&mut self, client_id: Uuid) -> Option<Tile> {
        let tile = self.round.as_mut()?.pool.pop()?;
        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == client_id)
        {
            client.rack.push(tile.clone());
        }
        Some(tile)
    }

    /// Restore the turn-start state, draw one tile from the pool into the
    /// player's rack, and pass the turn. Drawing is available even when the
    /// player did not place a tile or after a failed check.
    fn draw_tile(&mut self, client_id: Uuid) -> Result<Tile, ApiError> {
        if self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some())
        {
            return Err(
                ApiError::conflict("The round is already complete.").with_code("roundFinished")
            );
        }

        let (current_player_id, pool_empty) = {
            let round = self
                .round
                .as_ref()
                .ok_or_else(|| ApiError::conflict("There is no active round."))?;
            (round.current_player_id, round.pool.is_empty())
        };

        if current_player_id != client_id {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "It is not your turn.")
                .with_code("notYourTurn"));
        }
        if self.client(client_id).is_none() {
            return Err(ApiError::not_found(
                "This client is no longer registered for this session.",
            )
            .with_code("clientRemoved"));
        }
        if pool_empty {
            return Err(ApiError::conflict("The tile pool is empty.").with_code("poolEmpty"));
        }

        self.restore_turn_start(client_id)?;

        let tile = self
            .round
            .as_mut()
            .and_then(|round| round.pool.pop())
            .ok_or_else(|| ApiError::conflict("The tile pool is empty.").with_code("poolEmpty"))?;

        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == client_id)
        {
            client.rack.push(tile.clone());
        }

        if self.advance_turn().is_none() {
            return Err(ApiError::conflict(
                "The next player could not be determined.",
            ));
        }

        Ok(tile)
    }

    /// Validate the table and the player's initial meld. If the check fails,
    /// restore the turn-start table and rack and return the tiles that should be
    /// highlighted. If it succeeds, mark the initial meld as done and pass the
    /// turn. Empty-rack detection and scoring are intentionally not handled yet.
    fn check_turn(&mut self, client_id: Uuid) -> Result<CheckResult, ApiError> {
        if self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some())
        {
            return Err(
                ApiError::conflict("The round is already complete.").with_code("roundFinished")
            );
        }

        let (table, rack, table_snapshot, rack_snapshot, current_player_id, has_initial_meld) = {
            let round = self
                .round
                .as_ref()
                .ok_or_else(|| ApiError::conflict("There is no active round."))?;
            let client = self.client(client_id).ok_or_else(|| {
                ApiError::not_found("This client is no longer registered for this session.")
                    .with_code("clientRemoved")
            })?;

            (
                round.table.clone(),
                client.rack.clone(),
                round.turn_table_snapshot.clone(),
                client.turn_rack_snapshot.clone(),
                round.current_player_id,
                client.has_initial_meld,
            )
        };

        if current_player_id != client_id {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "It is not your turn.")
                .with_code("notYourTurn"));
        }

        let mut table_valid = true;
        let mut set_values = Vec::with_capacity(table.len());
        let mut invalid_tile_ids = Vec::new();

        for set in &table {
            let value = validate_set(set);
            if value.is_none() {
                table_valid = false;
                invalid_tile_ids.extend(set.iter().map(|tile| tile.id().to_owned()));
            }
            set_values.push(value);
        }

        let rack_ids = rack
            .iter()
            .map(|tile| tile.id().to_owned())
            .collect::<HashSet<_>>();
        let new_tile_ids = rack_snapshot
            .iter()
            .filter(|tile_id| !rack_ids.contains(*tile_id))
            .cloned()
            .collect::<HashSet<_>>();
        if new_tile_ids.is_empty() {
            if rack.is_empty() && table_valid && has_initial_meld {
                self.finish_round(client_id);
                return Ok(CheckResult {
                    valid: true,
                    reason: None,
                    invalid_tile_ids: Vec::new(),
                    no_play: false,
                    drawn_tile: None,
                });
            }

            // No new rack tile reached the table: restore the turn-start
            // state, draw as a penalty when possible, and pass the turn.
            self.restore_turn_start(client_id)?;
            let drawn_tile = self.draw_pool_tile(client_id);
            if self.advance_turn().is_none() {
                return Err(ApiError::conflict(
                    "The next player could not be determined.",
                ));
            }
            return Ok(CheckResult {
                valid: true,
                reason: None,
                invalid_tile_ids: Vec::new(),
                no_play: true,
                drawn_tile,
            });
        }

        let table_snapshot_ids = table_snapshot
            .iter()
            .flatten()
            .cloned()
            .collect::<HashSet<_>>();

        let mut initial_meld_valid = has_initial_meld;
        let mut initial_meld_reason = None;

        if !has_initial_meld {
            let mut meld_value = 0u32;
            let mut new_tile_on_table = false;
            let mut mixed_with_table = false;

            for (index, set) in table.iter().enumerate() {
                let set_has_new_tile = set.iter().any(|tile| new_tile_ids.contains(tile.id()));
                if !set_has_new_tile {
                    continue;
                }

                new_tile_on_table = true;
                let set_has_table_tile = set
                    .iter()
                    .any(|tile| table_snapshot_ids.contains(tile.id()));

                if set_has_table_tile {
                    mixed_with_table = true;
                    invalid_tile_ids.extend(set.iter().map(|tile| tile.id().to_owned()));
                } else if let Some(value) = set_values.get(index).and_then(|value| *value) {
                    meld_value = meld_value.saturating_add(value);
                }
            }

            if mixed_with_table {
                initial_meld_valid = false;
                initial_meld_reason = Some(CheckReason::InitialMeldMixed);
            } else if !new_tile_on_table || meld_value < 30 {
                initial_meld_valid = false;
                initial_meld_reason = Some(CheckReason::InitialMeld);
                for set in &table {
                    for tile in set {
                        if new_tile_ids.contains(tile.id()) {
                            invalid_tile_ids.push(tile.id().to_owned());
                        }
                    }
                }
            } else {
                initial_meld_valid = true;
            }
        }

        if !table_valid || !initial_meld_valid {
            let mut seen = HashSet::new();
            invalid_tile_ids.retain(|tile_id| seen.insert(tile_id.clone()));

            self.restore_turn_start(client_id)?;

            return Ok(CheckResult {
                valid: false,
                reason: Some(if table_valid {
                    initial_meld_reason.unwrap_or(CheckReason::InitialMeld)
                } else {
                    CheckReason::InvalidTable
                }),
                invalid_tile_ids,
                no_play: false,
                drawn_tile: None,
            });
        }

        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == client_id)
        {
            client.has_initial_meld = true;
        }

        if rack.is_empty() {
            self.finish_round(client_id);
            return Ok(CheckResult {
                valid: true,
                reason: None,
                invalid_tile_ids: Vec::new(),
                no_play: false,
                drawn_tile: None,
            });
        }

        if self.advance_turn().is_none() {
            return Err(ApiError::conflict(
                "The next player could not be determined.",
            ));
        }

        Ok(CheckResult {
            valid: true,
            reason: None,
            invalid_tile_ids: Vec::new(),
            no_play: false,
            drawn_tile: None,
        })
    }

    /// End the round, award the winner the total of all opponents' racks and
    /// subtract every opponent's own rack value from their score.
    fn finish_round(&mut self, winner_id: Uuid) -> i64 {
        let mut winner_gain = 0i64;
        for client in &mut self.clients {
            if client.id == winner_id {
                continue;
            }
            let loss = client.rack.iter().map(tile_score).sum::<i64>();
            winner_gain += loss;
            client.score -= loss;
        }
        if let Some(winner) = self
            .clients
            .iter_mut()
            .find(|client| client.id == winner_id)
        {
            winner.score += winner_gain;
        }
        if let Some(round) = self.round.as_mut() {
            round.winner_id = Some(winner_id);
            round.winner_gain = winner_gain;
        }
        winner_gain
    }

    fn advance_turn(&mut self) -> Option<Uuid> {
        let (next_player, table_snapshot) = {
            let round = self.round.as_ref()?;
            let position = round
                .participants
                .iter()
                .position(|player_id| *player_id == round.current_player_id)?;
            let next_player = round.participants[(position + 1) % round.participants.len()];
            (next_player, table_tile_ids(&round.table))
        };

        let rack_snapshot = self
            .client(next_player)
            .map(|client| rack_tile_ids(&client.rack))
            .unwrap_or_default();

        if let Some(round) = self.round.as_mut() {
            round.current_player_id = next_player;
            round.turn_started_at = SystemTime::now();
            round.turn_table_snapshot = table_snapshot;
        }
        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|client| client.id == next_player)
        {
            client.turn_rack_snapshot = rack_snapshot;
        }

        Some(next_player)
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
                    waiting: self
                        .round
                        .as_ref()
                        .is_some_and(|round| !round.participants.contains(&client.id)),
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
    turn_rack_snapshot: Vec<String>,
    has_initial_meld: bool,
}

struct Round {
    number: u32,
    participants: Vec<Uuid>,
    current_player_id: Uuid,
    turn_started_at: SystemTime,
    table: Vec<Vec<Tile>>,
    turn_table_snapshot: Vec<Vec<String>>,
    pool: Vec<Tile>,
    winner_id: Option<Uuid>,
    winner_gain: i64,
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
            table_tile_count: table_tile_count(&self.table),
            pool_tile_count: self.pool.len(),
            finished: self.winner_id.is_some(),
            winner_id: self.winner_id,
            winner_name: self
                .winner_id
                .and_then(|winner_id| session.client(winner_id))
                .map(|client| client.name.clone()),
            winner_gain: self.winner_gain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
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

impl Tile {
    fn id(&self) -> &str {
        match self {
            Tile::Number { id, .. } | Tile::Joker { id } => id,
        }
    }
}

fn rack_tile_ids(rack: &[Tile]) -> Vec<String> {
    rack.iter().map(|tile| tile.id().to_owned()).collect()
}

fn table_tile_ids(table: &[Vec<Tile>]) -> Vec<Vec<String>> {
    table
        .iter()
        .map(|set| set.iter().map(|tile| tile.id().to_owned()).collect())
        .collect()
}

fn table_tile_count(table: &[Vec<Tile>]) -> usize {
    table.iter().map(Vec::len).sum()
}

/// Split an invalid table set at valid set boundaries. A split is only made
/// when every resulting set is itself valid and has at least three tiles.
fn normalize_table(table: Vec<Vec<Tile>>) -> Vec<Vec<Tile>> {
    table
        .into_iter()
        .flat_map(|set| partition_table_set(&set).unwrap_or_else(|| vec![set]))
        .collect()
}

fn partition_table_set(set: &[Tile]) -> Option<Vec<Vec<Tile>>> {
    if validate_set(set).is_some() {
        return Some(vec![set.to_vec()]);
    }
    if set.len() < 6 {
        return None;
    }

    for split in 3..=set.len() - 3 {
        let left = &set[..split];
        if validate_set(left).is_none() {
            continue;
        }
        if let Some(mut right) = partition_table_set(&set[split..]) {
            let mut parts = Vec::with_capacity(right.len() + 1);
            parts.push(left.to_vec());
            parts.append(&mut right);
            return Some(parts);
        }
    }

    None
}

fn tile_score(tile: &Tile) -> i64 {
    match tile {
        Tile::Number { value, .. } => i64::from(*value),
        Tile::Joker { .. } => 30,
    }
}

fn validate_set(set: &[Tile]) -> Option<u32> {
    if !(3..=13).contains(&set.len()) {
        return None;
    }

    let naturals = set
        .iter()
        .filter_map(|tile| match tile {
            Tile::Number { color, value, .. } => Some((*color, *value)),
            Tile::Joker { .. } => None,
        })
        .collect::<Vec<_>>();

    if naturals.is_empty() {
        return None;
    }

    let joker_count = set.len() - naturals.len();
    let group = validate_group(&naturals, joker_count, set.len());
    let run = validate_run(&naturals, joker_count, set.len());

    match (group, run) {
        (Some(group), Some(run)) => Some(group.max(run)),
        (Some(group), None) => Some(group),
        (None, Some(run)) => Some(run),
        (None, None) => None,
    }
}

fn validate_group(naturals: &[(TileColor, u8)], joker_count: usize, length: usize) -> Option<u32> {
    if !(3..=4).contains(&length) {
        return None;
    }

    let value = naturals.first()?.1;
    if naturals.iter().any(|(_, tile_value)| *tile_value != value) {
        return None;
    }

    let colors = naturals
        .iter()
        .map(|(color, _)| *color)
        .collect::<HashSet<_>>();
    if colors.len() != naturals.len() {
        return None;
    }

    if colors.len() + joker_count != length {
        return None;
    }

    Some(length as u32 * u32::from(value))
}

fn validate_run(naturals: &[(TileColor, u8)], joker_count: usize, length: usize) -> Option<u32> {
    if !(3..=13).contains(&length) {
        return None;
    }

    let color = naturals.first()?.0;
    if naturals.iter().any(|(tile_color, _)| *tile_color != color) {
        return None;
    }

    let mut values = naturals.iter().map(|(_, value)| *value).collect::<Vec<_>>();
    values.sort_unstable();
    values.dedup();
    if values.len() != naturals.len() {
        return None;
    }

    let min = *values.first()?;
    let max = *values.last()?;
    let span = usize::from(max - min + 1);
    if span > length {
        return None;
    }

    let gaps = span - values.len();
    if gaps > joker_count {
        return None;
    }

    let start = usize::from(min).min(13 - length + 1);
    let total = (start..start + length).sum::<usize>() as u32;
    Some(total)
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
    waiting: bool,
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
    finished: bool,
    winner_id: Option<Uuid>,
    winner_name: Option<String>,
    winner_gain: i64,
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
    waiting: bool,
    is_self: bool,
    is_current_turn: bool,
    is_winner: bool,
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
    finished: bool,
    winner_id: Option<Uuid>,
    winner_name: Option<String>,
    winner_gain: i64,
    initial_meld_required: bool,
    retrievable_tile_ids: Vec<String>,
    table: Vec<Vec<Tile>>,
    rack: Vec<Tile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MoveTilesRequest {
    session_id: Uuid,
    client_id: Uuid,
    table: Vec<Vec<String>>,
    rack: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckTurnRequest {
    session_id: Uuid,
    client_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckTurnResponse {
    valid: bool,
    reason: Option<CheckReason>,
    invalid_tile_ids: Vec<String>,
    no_play: bool,
    drawn_tile: Option<Tile>,
    state: ClientStateResponse,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DrawTileRequest {
    session_id: Uuid,
    client_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DrawTileResponse {
    drawn_tile: Tile,
    state: ClientStateResponse,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum CheckReason {
    InvalidTable,
    InitialMeld,
    InitialMeldMixed,
}

#[derive(Debug)]
struct CheckResult {
    valid: bool,
    reason: Option<CheckReason>,
    invalid_tile_ids: Vec<String>,
    no_play: bool,
    drawn_tile: Option<Tile>,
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
        .route("/api/client/move", post(move_tiles))
        .route("/api/client/check", post(check_turn))
        .route("/api/client/draw", post(draw_tile))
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
            waiting: round.is_some_and(|round| !round.participants.contains(&entry.id)),
            is_self: entry.id == client_id,
            is_current_turn: round.is_some_and(|round| {
                round.winner_id.is_none() && round.current_player_id == entry.id
            }),
            is_winner: round.is_some_and(|round| round.winner_id == Some(entry.id)),
        })
        .collect::<Vec<_>>();

    let round_view = round.map(|round| {
        let waiting = !round.participants.contains(&client_id);
        let finished = round.winner_id.is_some();
        let is_current_player = !finished && !waiting && round.current_player_id == client_id;
        let current_player_name = session
            .client(round.current_player_id)
            .map(|player| player.name.clone())
            .unwrap_or_else(|| "Unknown player".to_owned());
        let rack_ids = client
            .rack
            .iter()
            .map(|tile| tile.id())
            .collect::<std::collections::HashSet<_>>();
        let retrievable_tile_ids = if is_current_player {
            client
                .turn_rack_snapshot
                .iter()
                .filter(|tile_id| !rack_ids.contains(tile_id.as_str()))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        ClientRoundView {
            number: round.number,
            current_player_id: round.current_player_id,
            current_player_name,
            turn_started_at: system_time_millis(round.turn_started_at),
            turn_elapsed_seconds: if finished {
                0
            } else {
                elapsed_seconds(round.turn_started_at)
            },
            pool_tile_count: round.pool.len(),
            is_current_player,
            waiting,
            finished,
            winner_id: round.winner_id,
            winner_name: round
                .winner_id
                .and_then(|winner_id| session.client(winner_id))
                .map(|player| player.name.clone()),
            winner_gain: round.winner_gain,
            initial_meld_required: is_current_player && !client.has_initial_meld,
            retrievable_tile_ids,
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

async fn move_tiles(
    State(state): State<AppState>,
    Json(payload): Json<MoveTilesRequest>,
) -> Result<Json<ClientStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.apply_move(payload.client_id, payload.table, payload.rack)?;

    Ok(Json(client_state_response(session, payload.client_id)?))
}

async fn check_turn(
    State(state): State<AppState>,
    Json(payload): Json<CheckTurnRequest>,
) -> Result<Json<CheckTurnResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    let result = session.check_turn(payload.client_id)?;
    let state = client_state_response(session, payload.client_id)?;

    Ok(Json(CheckTurnResponse {
        valid: result.valid,
        reason: result.reason,
        invalid_tile_ids: result.invalid_tile_ids,
        no_play: result.no_play,
        drawn_tile: result.drawn_tile,
        state,
    }))
}

async fn draw_tile(
    State(state): State<AppState>,
    Json(payload): Json<DrawTileRequest>,
) -> Result<Json<DrawTileResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    let drawn_tile = session.draw_tile(payload.client_id)?;
    let state = client_state_response(session, payload.client_id)?;

    Ok(Json(DrawTileResponse { drawn_tile, state }))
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
        turn_rack_snapshot: Vec::new(),
        has_initial_meld: false,
    });
    if !session.turn_order.is_empty() && !session.turn_order.contains(&payload.client_id) {
        session.turn_order.push(payload.client_id);
    }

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

    fn number(id: &str, color: TileColor, value: u8) -> Tile {
        Tile::Number {
            id: id.to_owned(),
            color,
            value,
        }
    }

    fn joker(id: &str) -> Tile {
        Tile::Joker { id: id.to_owned() }
    }

    fn test_session(
        rack_a: Vec<Tile>,
        rack_b: Vec<Tile>,
        table: Vec<Vec<Tile>>,
    ) -> (Session, Uuid, Uuid) {
        let player_a = Uuid::new_v4();
        let player_b = Uuid::new_v4();
        let mut session = Session::new();
        session.clients = vec![
            ClientRecord {
                id: player_a,
                name: "Ada".to_owned(),
                score: 0,
                turn_rack_snapshot: rack_tile_ids(&rack_a),
                has_initial_meld: false,
                rack: rack_a,
            },
            ClientRecord {
                id: player_b,
                name: "Grace".to_owned(),
                score: 0,
                turn_rack_snapshot: rack_tile_ids(&rack_b),
                has_initial_meld: false,
                rack: rack_b,
            },
        ];
        session.round = Some(Round {
            number: 1,
            participants: vec![player_a, player_b],
            current_player_id: player_a,
            turn_started_at: SystemTime::now(),
            turn_table_snapshot: table_tile_ids(&table),
            table,
            pool: Vec::new(),
            winner_id: None,
            winner_gain: 0,
        });
        (session, player_a, player_b)
    }

    #[test]
    fn validates_groups_runs_and_jokers() {
        let group = [
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
            number("10k", TileColor::Black, 10),
        ];
        assert_eq!(validate_set(&group), Some(30));

        let group_with_joker = [
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
            joker("j1"),
        ];
        assert_eq!(validate_set(&group_with_joker), Some(30));

        let four_group_with_two_jokers = [
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
            joker("j1"),
            joker("j2"),
        ];
        assert_eq!(validate_set(&four_group_with_two_jokers), Some(40));

        let run = [
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
            number("7r", TileColor::Red, 7),
        ];
        assert_eq!(validate_set(&run), Some(18));

        let run_with_gap = [
            number("5r", TileColor::Red, 5),
            number("7r", TileColor::Red, 7),
            joker("j1"),
        ];
        assert_eq!(validate_set(&run_with_gap), Some(18));

        let high_run = [
            number("12r", TileColor::Red, 12),
            number("13r", TileColor::Red, 13),
            joker("j1"),
        ];
        assert_eq!(validate_set(&high_run), Some(36));

        let duplicate_group = [
            number("10r", TileColor::Red, 10),
            number("10r2", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
        ];
        assert_eq!(validate_set(&duplicate_group), None);

        let mixed_colors = [
            number("5r", TileColor::Red, 5),
            number("7b", TileColor::Blue, 7),
            joker("j1"),
        ];
        assert_eq!(validate_set(&mixed_colors), None);

        let mixed_color_high_run = [
            number("12r", TileColor::Red, 12),
            number("13b", TileColor::Blue, 13),
            joker("j1"),
        ];
        assert_eq!(validate_set(&mixed_color_high_run), None);

        let duplicate_run_values = [
            number("5r", TileColor::Red, 5),
            number("5r2", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        assert_eq!(validate_set(&duplicate_run_values), None);

        let too_short = [
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        assert_eq!(validate_set(&too_short), None);
    }

    #[test]
    fn valid_initial_meld_passes_the_turn() {
        let rack_a = vec![
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
            number("10k", TileColor::Black, 10),
            number("5r", TileColor::Red, 5),
        ];
        let rack_b = vec![number("9b", TileColor::Blue, 9)];
        let (mut session, player_a, player_b) = test_session(rack_a, rack_b, Vec::new());

        session
            .apply_move(
                player_a,
                vec![vec!["10r".to_owned(), "10b".to_owned(), "10k".to_owned()]],
                vec!["5r".to_owned()],
            )
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);
        assert_eq!(result.reason, None);
        assert!(result.invalid_tile_ids.is_empty());
        assert!(session.client(player_a).unwrap().has_initial_meld);
        let round = session.round.as_ref().unwrap();
        assert_eq!(round.current_player_id, player_b);
        assert_eq!(table_tile_count(&round.table), 3);
        assert_eq!(
            session.client(player_b).unwrap().turn_rack_snapshot,
            vec!["9b".to_owned()]
        );
    }

    #[test]
    fn run_of_twelve_thirteen_and_a_joker_completes_the_initial_meld() {
        for (label, set) in [
            ("joker last", ["12r", "13r", "j1"]),
            ("joker first", ["j1", "12r", "13r"]),
            ("joker between", ["12r", "j1", "13r"]),
        ] {
            let rack_a = vec![
                number("12r", TileColor::Red, 12),
                number("13r", TileColor::Red, 13),
                joker("j1"),
                number("5b", TileColor::Blue, 5),
            ];
            let (mut session, player_a, player_b) =
                test_session(rack_a, vec![number("9b", TileColor::Blue, 9)], Vec::new());

            session
                .apply_move(
                    player_a,
                    vec![set.iter().map(|id| (*id).to_owned()).collect()],
                    vec!["5b".to_owned()],
                )
                .unwrap();

            let result = session.check_turn(player_a).unwrap();
            assert!(result.valid, "{label} should be a valid initial meld");
            assert_eq!(
                session.round.as_ref().unwrap().current_player_id,
                player_b,
                "{label}"
            );
            assert!(
                session.client(player_a).unwrap().has_initial_meld,
                "{label}"
            );
        }
    }

    #[test]
    fn initial_meld_with_a_joker_uses_the_represented_value() {
        let rack_a = vec![
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
            joker("j1"),
            number("5r", TileColor::Red, 5),
        ];
        let (mut session, player_a, player_b) =
            test_session(rack_a, vec![number("9b", TileColor::Blue, 9)], Vec::new());

        session
            .apply_move(
                player_a,
                vec![vec!["10r".to_owned(), "10b".to_owned(), "j1".to_owned()]],
                vec!["5r".to_owned()],
            )
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert!(session.client(player_a).unwrap().has_initial_meld);
    }

    #[test]
    fn shuffled_turn_order_is_kept_and_rotates_for_the_next_round() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.round = None;
        session.turn_order.clear();
        session.next_starter_index = 0;

        session.start_round().unwrap();
        let order = session.turn_order.clone();
        assert_eq!(order.len(), 2);
        assert!(order.contains(&player_a));
        assert!(order.contains(&player_b));
        let round = session.round.as_ref().unwrap();
        assert_eq!(round.participants, order);
        assert_eq!(round.current_player_id, order[0]);
        assert_eq!(session.next_starter_index, 1);

        // The same order is kept for the next round, whose starter advances
        // to the next player in that order.
        session.round = None;
        session.start_round().unwrap();
        assert_eq!(session.turn_order, order);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, order[1]);
        assert_eq!(session.next_starter_index, 0);
    }

    #[test]
    fn clearing_the_rack_ends_the_round_and_scores_players() {
        let table = vec![vec![
            number("4r", TileColor::Red, 4),
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ]];
        let rack_b = vec![
            number("7b", TileColor::Blue, 7),
            joker("j1"),
            number("13k", TileColor::Black, 13),
        ];
        let (mut session, player_a, player_b) = test_session(Vec::new(), rack_b, table);
        for client in &mut session.clients {
            if client.id == player_a {
                client.has_initial_meld = true;
                client.score = 10;
            } else {
                client.score = 20;
            }
        }

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);

        let round = session.round.as_ref().unwrap();
        assert_eq!(round.winner_id, Some(player_a));
        assert_eq!(round.winner_gain, 50);
        assert_eq!(round.current_player_id, player_a);
        assert_eq!(session.client(player_a).unwrap().score, 60);
        assert_eq!(session.client(player_b).unwrap().score, -30);

        let view = client_state_response(&session, player_a).unwrap();
        let round_view = view.round.unwrap();
        assert!(round_view.finished);
        assert_eq!(round_view.winner_name.as_deref(), Some("Ada"));
        assert_eq!(round_view.winner_gain, 50);
        assert!(!round_view.is_current_player);
        assert!(
            view.players
                .iter()
                .any(|player| { player.is_self && player.is_winner && player.score == 60 })
        );
    }

    #[test]
    fn a_finished_round_rejects_moves_checks_and_draws() {
        let table = vec![vec![
            number("4r", TileColor::Red, 4),
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ]];
        let (mut session, player_a, _) = test_session(Vec::new(), Vec::new(), table);
        session
            .clients
            .iter_mut()
            .find(|client| client.id == player_a)
            .unwrap()
            .has_initial_meld = true;
        session.check_turn(player_a).unwrap();
        assert!(session.round.as_ref().unwrap().winner_id.is_some());

        for error in [
            session.check_turn(player_a).unwrap_err(),
            session
                .apply_move(player_a, Vec::new(), Vec::new())
                .unwrap_err(),
            session.draw_tile(player_a).unwrap_err(),
        ] {
            assert_eq!(error.status, StatusCode::CONFLICT);
            assert_eq!(error.code, Some("roundFinished"));
        }
    }

    #[test]
    fn an_invalid_play_does_not_end_the_round() {
        let rack_a = vec![number("7b", TileColor::Blue, 7)];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());
        session
            .clients
            .iter_mut()
            .find(|client| client.id == player_a)
            .unwrap()
            .has_initial_meld = true;

        session
            .apply_move(player_a, vec![vec!["7b".to_owned()]], Vec::new())
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(!result.valid);
        assert_eq!(result.reason, Some(CheckReason::InvalidTable));
        assert!(!result.no_play);
        assert!(result.drawn_tile.is_none());
        assert!(session.round.as_ref().unwrap().winner_id.is_none());
        assert_eq!(session.client(player_a).unwrap().score, 0);
        assert_eq!(session.client(player_b).unwrap().score, 0);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
    }

    #[test]
    fn a_check_without_a_new_tile_draws_and_passes() {
        let rack_a = vec![number("9r", TileColor::Red, 9)];
        let rack_b = vec![number("8b", TileColor::Blue, 8)];
        let (mut session, player_a, player_b) = test_session(rack_a, rack_b, Vec::new());
        session
            .clients
            .iter_mut()
            .find(|client| client.id == player_a)
            .unwrap()
            .has_initial_meld = true;
        let drawn = number("10b", TileColor::Blue, 10);
        session.round.as_mut().unwrap().pool = vec![drawn.clone()];

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);
        assert!(result.no_play);
        assert_eq!(result.drawn_tile, Some(drawn));
        assert!(session.round.as_ref().unwrap().pool.is_empty());
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        let rack = &session.client(player_a).unwrap().rack;
        assert_eq!(rack.len(), 2);
        assert!(rack.iter().any(|tile| tile.id() == "10b"));
        assert!(session.round.as_ref().unwrap().winner_id.is_none());
    }

    #[test]
    fn a_check_without_a_new_tile_passes_when_the_pool_is_empty() {
        let rack_a = vec![number("9r", TileColor::Red, 9)];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());
        session.round.as_mut().unwrap().pool.clear();

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);
        assert!(result.no_play);
        assert!(result.drawn_tile.is_none());
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert_eq!(session.client(player_a).unwrap().rack.len(), 1);
    }

    #[test]
    fn drawing_from_an_empty_pool_does_not_end_the_turn() {
        let rack_a = vec![number("5r", TileColor::Red, 5)];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), Vec::new());
        session.round.as_mut().unwrap().pool.clear();

        let error = session.draw_tile(player_a).unwrap_err();
        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(error.code, Some("poolEmpty"));
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
        assert_eq!(session.client(player_a).unwrap().rack.len(), 1);
    }

    #[test]
    fn invalid_table_is_restored_and_reported() {
        let rack_a = vec![
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), Vec::new());

        session
            .apply_move(player_a, vec![vec!["5r".to_owned()]], vec!["6r".to_owned()])
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(!result.valid);
        assert_eq!(result.reason, Some(CheckReason::InvalidTable));
        assert_eq!(result.invalid_tile_ids, vec!["5r".to_owned()]);
        assert!(session.round.as_ref().unwrap().table.is_empty());
        assert_eq!(
            session
                .client(player_a)
                .unwrap()
                .rack
                .iter()
                .map(Tile::id)
                .collect::<Vec<_>>(),
            vec!["5r", "6r"]
        );
        assert!(!session.client(player_a).unwrap().has_initial_meld);
    }

    #[test]
    fn initial_meld_below_thirty_is_rejected_and_restored() {
        let rack_a = vec![
            number("2r", TileColor::Red, 2),
            number("3r", TileColor::Red, 3),
            number("4r", TileColor::Red, 4),
        ];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), Vec::new());

        session
            .apply_move(
                player_a,
                vec![vec!["2r".to_owned(), "3r".to_owned(), "4r".to_owned()]],
                Vec::new(),
            )
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(!result.valid);
        assert_eq!(result.reason, Some(CheckReason::InitialMeld));
        assert!(result.invalid_tile_ids.contains(&"2r".to_owned()));
        assert!(session.round.as_ref().unwrap().table.is_empty());
        assert_eq!(session.client(player_a).unwrap().rack.len(), 3);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
    }

    #[test]
    fn inserting_a_duplicate_in_the_middle_splits_a_run() {
        let table = vec![vec![
            number("4r", TileColor::Red, 4),
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
            number("7r", TileColor::Red, 7),
            number("8r", TileColor::Red, 8),
            number("9r", TileColor::Red, 9),
        ]];
        let rack_a = vec![number("6r-2", TileColor::Red, 6)];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), table);

        let table_ids = vec![vec![
            "4r".to_owned(),
            "5r".to_owned(),
            "6r".to_owned(),
            "6r-2".to_owned(),
            "7r".to_owned(),
            "8r".to_owned(),
            "9r".to_owned(),
        ]];
        session.apply_move(player_a, table_ids, Vec::new()).unwrap();

        let table = &session.round.as_ref().unwrap().table;
        assert_eq!(table.len(), 2);
        assert_eq!(table[0].len(), 3);
        assert_eq!(table[1].len(), 4);
        assert!(table.iter().all(|set| validate_set(set).is_some()));
    }

    #[test]
    fn removing_a_middle_tile_splits_the_remaining_run() {
        let table = vec![vec![
            number("1r", TileColor::Red, 1),
            number("2r", TileColor::Red, 2),
            number("3r", TileColor::Red, 3),
            number("4r", TileColor::Red, 4),
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
            number("7r", TileColor::Red, 7),
        ]];
        let (mut session, player_a, _) = test_session(Vec::new(), Vec::new(), table);

        let table_ids = vec![
            vec![
                "1r".to_owned(),
                "2r".to_owned(),
                "3r".to_owned(),
                "5r".to_owned(),
                "6r".to_owned(),
                "7r".to_owned(),
            ],
            vec!["4r".to_owned()],
        ];
        session.apply_move(player_a, table_ids, Vec::new()).unwrap();

        let table = &session.round.as_ref().unwrap().table;
        assert_eq!(table.len(), 3);
        assert_eq!(table[0].len(), 3);
        assert_eq!(table[1].len(), 3);
        assert!(table.iter().take(2).all(|set| validate_set(set).is_some()));
    }

    #[test]
    fn a_valid_set_is_not_split() {
        let rack_a = vec![
            number("1r", TileColor::Red, 1),
            number("2r", TileColor::Red, 2),
            number("3r", TileColor::Red, 3),
        ];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), Vec::new());
        session
            .apply_move(
                player_a,
                vec![vec!["1r".to_owned(), "2r".to_owned(), "3r".to_owned()]],
                Vec::new(),
            )
            .unwrap();

        assert_eq!(session.round.as_ref().unwrap().table.len(), 1);
    }

    #[test]
    fn splitting_requires_both_parts_to_have_three_tiles() {
        let table = vec![vec![
            number("1r", TileColor::Red, 1),
            number("2r", TileColor::Red, 2),
            number("3r", TileColor::Red, 3),
            number("3r-2", TileColor::Red, 3),
            number("4r", TileColor::Red, 4),
        ]];
        let (mut session, player_a, _) = test_session(Vec::new(), Vec::new(), table);
        session
            .apply_move(
                player_a,
                vec![vec![
                    "1r".to_owned(),
                    "2r".to_owned(),
                    "3r".to_owned(),
                    "3r-2".to_owned(),
                    "4r".to_owned(),
                ]],
                Vec::new(),
            )
            .unwrap();

        assert_eq!(session.round.as_ref().unwrap().table.len(), 1);
    }

    #[test]
    fn initial_meld_cannot_mix_with_existing_table_tiles() {
        let table = vec![vec![
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
            number("7r", TileColor::Red, 7),
        ]];
        let rack_a = vec![number("8r", TileColor::Red, 8)];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), table);

        session
            .apply_move(
                player_a,
                vec![vec![
                    "5r".to_owned(),
                    "6r".to_owned(),
                    "7r".to_owned(),
                    "8r".to_owned(),
                ]],
                Vec::new(),
            )
            .unwrap();

        let result = session.check_turn(player_a).unwrap();
        assert!(!result.valid);
        assert_eq!(result.reason, Some(CheckReason::InitialMeldMixed));
        assert_eq!(session.round.as_ref().unwrap().table[0].len(), 3);
        assert_eq!(session.client(player_a).unwrap().rack.len(), 1);
    }

    #[test]
    fn table_tiles_cannot_be_taken_into_the_rack() {
        let table = vec![vec![number("5r", TileColor::Red, 5)]];
        let rack_a = vec![number("10r", TileColor::Red, 10)];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), table);

        let error = session
            .apply_move(
                player_a,
                vec![vec!["10r".to_owned()]],
                vec!["5r".to_owned()],
            )
            .unwrap_err();
        assert_eq!(error.status, StatusCode::FORBIDDEN);
        assert_eq!(error.code, Some("notRetrievable"));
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
