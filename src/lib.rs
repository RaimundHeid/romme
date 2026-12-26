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
    routing::{delete, get, post, put},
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
const MAX_PLAYERS: usize = 6;

const DEFAULT_ADMIN_PASSWORD: &str = "Pb96wMZj";
const ADMIN_COOKIE_NAME: &str = "romme_admin";
const ADMIN_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);
const NEXT_ROUND_WINDOW: Duration = Duration::from_secs(30);
const MAX_TURN_TIMEOUT_SECONDS: u64 = 300;
const MAX_LOGIN_FAILURES: u32 = 5;
const MAX_PASSWORD_CHARS: usize = 512;

/// Shared, in-memory state for the running server.
///
/// There is deliberately no persistence layer: a server restart discards the
/// only copy of the session and its players. Admin logins are also held in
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
    /// Optional per-turn timeout in seconds (0 disables the timeout; max 300).
    turn_timeout_seconds: u64,
}

impl ServerState {
    /// Expire the session after four hours without an admin or player call.
    fn expire_idle_session(&mut self, now: Instant) {
        if let Some(session) = self.session.as_ref()
            && now.duration_since(session.last_activity) >= SESSION_IDLE_TIMEOUT
        {
            self.session = None;
        }
    }
}

struct Session {
    id: Uuid,
    players: Vec<PlayerRecord>,
    round: Option<Round>,
    created_at: SystemTime,
    last_activity: Instant,
    turn_order: Vec<Uuid>,
    next_starter_index: usize,
    start_votes: HashSet<Uuid>,
    next_round_votes: HashSet<Uuid>,
    next_round_deadline: Option<Instant>,
}

impl Session {
    fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            players: Vec::new(),
            round: None,
            created_at: SystemTime::now(),
            last_activity: Instant::now(),
            turn_order: Vec::new(),
            next_starter_index: 0,
            start_votes: HashSet::new(),
            next_round_votes: HashSet::new(),
            next_round_deadline: None,
        }
    }

    fn created_at_millis(&self) -> u64 {
        self.created_at
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    fn player(&self, player_id: Uuid) -> Option<&PlayerRecord> {
        self.players.iter().find(|player| player.id == player_id)
    }

    #[cfg(test)]
    fn player_mut(&mut self, player_id: Uuid) -> Option<&mut PlayerRecord> {
        self.players
            .iter_mut()
            .find(|player| player.id == player_id)
    }

    /// Build the random turn order before the first round, then keep it in
    /// sync with later registrations and removals. Late registrants join at
    /// the end; the position of the next round's starter is retained.
    fn sync_turn_order(&mut self) {
        let player_ids = self
            .players
            .iter()
            .map(|player| player.id)
            .collect::<Vec<_>>();

        if self.turn_order.is_empty() {
            self.turn_order = player_ids;
            shuffle(&mut self.turn_order);
            self.next_starter_index = 0;
            return;
        }

        self.turn_order
            .retain(|player_id| player_ids.contains(player_id));
        for player_id in player_ids {
            if !self.turn_order.contains(&player_id) {
                self.turn_order.push(player_id);
            }
        }

        if self.turn_order.is_empty() {
            self.next_starter_index = 0;
        } else {
            self.next_starter_index %= self.turn_order.len();
        }
    }

    fn all_players_ready(&self) -> bool {
        self.players.len() >= 2
            && self.start_votes.len() == self.players.len()
            && self
                .players
                .iter()
                .all(|player| self.start_votes.contains(&player.id))
    }

    /// Record a player's Start-round vote and start the round when every
    /// currently present player has voted.
    fn mark_start(&mut self, player_id: Uuid) -> Result<bool, ApiError> {
        if let Some(round) = self.round.as_ref() {
            return Err(ApiError::conflict(if round.winner_id.is_some() {
                "This round is already complete."
            } else {
                "This round has already started."
            })
            .with_code("roundActive"));
        }
        if self.player(player_id).is_none() {
            return Err(ApiError::not_found(
                "This player is no longer registered for this session.",
            )
            .with_code("playerRemoved"));
        }

        self.start_votes.insert(player_id);
        if self.all_players_ready() {
            self.start_round()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Deal 14 tiles to every registered player. Romme supports two to six
    /// players per round. A shuffled turn order is created before the first
    /// round and kept for later rounds and every turn.
    fn start_round(&mut self) -> Result<(), ApiError> {
        if self.round.is_some() {
            return Err(
                ApiError::conflict("This session already has a round in progress.")
                    .with_code("roundActive"),
            );
        }

        if !(2..=MAX_PLAYERS).contains(&self.players.len()) {
            return Err(
                ApiError::bad_request("A round needs two to six players.").with_code("playerCount")
            );
        }
        if self.start_votes.len() != self.players.len() {
            return Err(ApiError::conflict(
                "Every player must press Start round before the round can begin.",
            )
            .with_code("notAllReady"));
        }

        self.sync_turn_order();
        let turn_order = self.turn_order.clone();
        let start_index = self.next_starter_index % turn_order.len();
        let first_player = turn_order[start_index];
        self.next_starter_index = (start_index + 1) % turn_order.len();

        let mut deck = full_tile_set();
        shuffle(&mut deck);
        let mut deck = deck.into_iter();

        for player in &mut self.players {
            player.rack = deck.by_ref().take(14).collect();
            player.has_initial_meld = false;
            player.turn_rack_snapshot.clear();
        }
        let pool = deck.collect::<Vec<_>>();

        let participants = turn_order;
        let first_rack_snapshot = self
            .player(first_player)
            .map(|player| rack_tile_ids(&player.rack))
            .unwrap_or_default();

        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == first_player)
        {
            player.turn_rack_snapshot = first_rack_snapshot;
        }

        self.start_votes.clear();
        self.next_round_votes.clear();
        self.next_round_deadline = None;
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
            wrong_order_pending: false,
        });

        Ok(())
    }

    /// Start the next round with the players who accepted the invitation.
    /// One participant is enough: the round can start while others decide to
    /// join later. Non-participants keep their session and scores.
    fn start_next_round(&mut self, voters: &HashSet<Uuid>) -> Result<bool, ApiError> {
        let (number, finished) = match self.round.as_ref() {
            Some(round) => (round.number, round.winner_id.is_some()),
            None => return Ok(false),
        };
        if !finished {
            return Err(
                ApiError::conflict("The current round has not finished yet.")
                    .with_code("roundNotFinished"),
            );
        }

        if self.turn_order.is_empty() {
            self.sync_turn_order();
        }
        let participants = self
            .turn_order
            .iter()
            .filter(|player_id| voters.contains(*player_id))
            .copied()
            .collect::<Vec<_>>();
        if participants.len() < 2 {
            return Ok(false);
        }

        let order_len = self.turn_order.len();
        let start_offset = self.next_starter_index % order_len;
        let start_position = (0..order_len)
            .map(|offset| (start_offset + offset) % order_len)
            .find(|index| voters.contains(&self.turn_order[*index]))
            .unwrap_or(0);
        let first_player = self.turn_order[start_position];
        self.next_starter_index = (start_position + 1) % order_len;

        for player in &mut self.players {
            player.rack.clear();
            player.turn_rack_snapshot.clear();
            player.has_initial_meld = false;
        }

        let mut deck = full_tile_set();
        shuffle(&mut deck);
        let mut deck = deck.into_iter();
        for player_id in &participants {
            let rack = deck.by_ref().take(14).collect::<Vec<_>>();
            if let Some(player) = self
                .players
                .iter_mut()
                .find(|player| player.id == *player_id)
            {
                player.rack = rack;
            }
        }
        let pool = deck.collect::<Vec<_>>();

        let first_rack_snapshot = self
            .player(first_player)
            .map(|player| rack_tile_ids(&player.rack))
            .unwrap_or_default();
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == first_player)
        {
            player.turn_rack_snapshot = first_rack_snapshot;
        }

        self.start_votes.clear();
        self.next_round_votes.clear();
        self.next_round_deadline = None;
        self.round = Some(Round {
            number: number + 1,
            participants,
            current_player_id: first_player,
            turn_started_at: SystemTime::now(),
            table: Vec::new(),
            turn_table_snapshot: Vec::new(),
            pool,
            winner_id: None,
            winner_gain: 0,
            wrong_order_pending: false,
        });
        Ok(true)
    }

    /// Start the next round as soon as everyone has accepted, or with the
    /// players who accepted when the 30-second window has elapsed. If nobody
    /// accepted, the round waits for a first acceptance.
    fn maybe_start_next_round(&mut self, now: Instant) -> bool {
        let finished = self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some());
        if !finished {
            return false;
        }

        if self.next_round_votes.len() < 2 {
            self.next_round_deadline = None;
            return false;
        }

        let everyone_agreed = self.next_round_votes.len() == self.players.len();
        if everyone_agreed {
            let voters = self.next_round_votes.clone();
            return self.start_next_round(&voters).unwrap_or(false);
        }

        let deadline = match self.next_round_deadline {
            Some(deadline) => deadline,
            None => {
                let deadline = now + NEXT_ROUND_WINDOW;
                self.next_round_deadline = Some(deadline);
                deadline
            }
        };
        if now < deadline {
            return false;
        }

        let voters = self.next_round_votes.clone();
        self.start_next_round(&voters).unwrap_or(false)
    }

    fn mark_next_round(&mut self, player_id: Uuid) -> Result<(), ApiError> {
        if self.player(player_id).is_none() {
            return Err(ApiError::not_found(
                "This player is no longer registered for this session.",
            )
            .with_code("playerRemoved"));
        }
        let finished = self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some());
        if !finished {
            return Err(
                ApiError::conflict("The current round has not finished yet.")
                    .with_code("roundNotFinished"),
            );
        }

        self.next_round_votes.insert(player_id);
        self.maybe_start_next_round(Instant::now());
        Ok(())
    }

    /// Let a player who skipped the next-round agreement join the active round.
    fn join_current_round(&mut self, player_id: Uuid) -> Result<(), ApiError> {
        let round = self
            .round
            .as_ref()
            .ok_or_else(|| ApiError::conflict("There is no active round."))?;
        if round.winner_id.is_some() {
            return Err(
                ApiError::conflict("This round is already complete.").with_code("roundFinished")
            );
        }
        if round.participants.contains(&player_id) {
            return Ok(());
        }
        if self.player(player_id).is_none() {
            return Err(ApiError::not_found(
                "This player is no longer registered for this session.",
            )
            .with_code("playerRemoved"));
        }

        let mut rack = Vec::new();
        if let Some(round) = self.round.as_mut() {
            for _ in 0..14 {
                if let Some(tile) = round.pool.pop() {
                    rack.push(tile);
                }
            }
        }
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.rack = rack;
            player.turn_rack_snapshot.clear();
            player.has_initial_meld = false;
        }
        if let Some(round) = self.round.as_mut() {
            round.participants.push(player_id);
        }
        if !self.turn_order.contains(&player_id) {
            self.turn_order.push(player_id);
        }
        Ok(())
    }

    /// Removes a player and keeps the round consistent. Returns true when the
    /// round had to be canceled because fewer than two players remain.
    fn remove_player(&mut self, player_id: Uuid) -> bool {
        self.start_votes.remove(&player_id);
        self.next_round_votes.remove(&player_id);
        let round_finished = self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some());
        let was_participant = self
            .round
            .as_ref()
            .is_some_and(|round| round.participants.contains(&player_id));
        let current_index = self
            .round
            .as_ref()
            .filter(|round| round.current_player_id == player_id)
            .and_then(|round| {
                round
                    .participants
                    .iter()
                    .position(|participant| *participant == player_id)
            });

        if let Some(position) = self
            .turn_order
            .iter()
            .position(|participant| *participant == player_id)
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

        if let Some(round) = self.round.as_mut()
            && round.winner_id.is_none()
            && let Some(player) = self
                .players
                .iter_mut()
                .find(|player| player.id == player_id)
        {
            round.pool.append(&mut player.rack);
        }
        self.players.retain(|player| player.id != player_id);

        if round_finished {
            self.maybe_start_next_round(Instant::now());
            return false;
        }

        if self.round.is_none() && self.all_players_ready() {
            let _ = self.start_round();
        }

        if !was_participant {
            return false;
        }

        let mut round_canceled = false;
        let mut next_current_player = None;

        if let Some(round) = self.round.as_mut() {
            round
                .participants
                .retain(|participant| *participant != player_id);

            if round.participants.len() < 2 {
                round_canceled = true;
            } else if let Some(index) = current_index {
                next_current_player = Some(round.participants[index % round.participants.len()]);
            }
        }

        if round_canceled {
            self.round = None;
            for player in &mut self.players {
                player.rack.clear();
                player.turn_rack_snapshot.clear();
            }
        } else if let Some(next_player) = next_current_player {
            let rack_snapshot = self
                .player(next_player)
                .map(|player| rack_tile_ids(&player.rack))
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
                round.wrong_order_pending = false;
            }
            if let Some(player) = self
                .players
                .iter_mut()
                .find(|player| player.id == next_player)
            {
                player.turn_rack_snapshot = rack_snapshot;
            }
        }

        round_canceled
    }

    /// Replace the table and the current player's rack with a new partition of
    /// the turn's tiles. Only the current player may move tiles, and only tiles
    /// the player had on their rack at the start of the turn may go back there.
    fn apply_move(
        &mut self,
        player_id: Uuid,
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
            let player = self.player(player_id).ok_or_else(|| {
                ApiError::not_found("This player is no longer registered for this session.")
                    .with_code("playerRemoved")
            })?;

            (
                round.table.clone(),
                player.rack.clone(),
                round.turn_table_snapshot.clone(),
                player.turn_rack_snapshot.clone(),
                round.current_player_id,
            )
        };

        if current_player_id != player_id {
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
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.rack = new_rack;
        }

        Ok(())
    }

    /// Restore the table and the current player's rack to the state they had at
    /// the start of the turn. The tiles are looked up by ID from the current
    /// table and rack, so all turn tiles must still be present.
    fn restore_turn_start(&mut self, player_id: Uuid) -> Result<(), ApiError> {
        let (table_snapshot, rack_snapshot, table, rack) = {
            let round = self
                .round
                .as_ref()
                .ok_or_else(|| ApiError::conflict("There is no active round."))?;
            let player = self.player(player_id).ok_or_else(|| {
                ApiError::not_found("This player is no longer registered for this session.")
                    .with_code("playerRemoved")
            })?;

            (
                round.turn_table_snapshot.clone(),
                player.turn_rack_snapshot.clone(),
                round.table.clone(),
                player.rack.clone(),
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
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.rack = restored_rack;
        }

        Ok(())
    }

    fn draw_pool_tile(&mut self, player_id: Uuid) -> Option<Tile> {
        let tile = self.round.as_mut()?.pool.pop()?;
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.rack.push(tile.clone());
        }
        Some(tile)
    }

    /// Restore the turn-start state, draw one tile from the pool into the
    /// player's rack, and pass the turn. Drawing is available even when the
    /// player did not place a tile or after a failed check.
    fn draw_tile(&mut self, player_id: Uuid) -> Result<Tile, ApiError> {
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

        if current_player_id != player_id {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "It is not your turn.")
                .with_code("notYourTurn"));
        }
        if self.player(player_id).is_none() {
            return Err(ApiError::not_found(
                "This player is no longer registered for this session.",
            )
            .with_code("playerRemoved"));
        }
        if pool_empty {
            return Err(ApiError::conflict("The tile pool is empty.").with_code("poolEmpty"));
        }

        self.restore_turn_start(player_id)?;

        let tile = self
            .round
            .as_mut()
            .and_then(|round| round.pool.pop())
            .ok_or_else(|| ApiError::conflict("The tile pool is empty.").with_code("poolEmpty"))?;

        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.rack.push(tile.clone());
        }

        if self.advance_turn().is_none() {
            return Err(ApiError::conflict(
                "The next player could not be determined.",
            ));
        }

        Ok(tile)
    }

    /// Restore the table and the current player's rack to the state they had at
    /// the start of the turn without drawing a tile or passing the turn.
    fn restore_turn(&mut self, player_id: Uuid) -> Result<(), ApiError> {
        if self
            .round
            .as_ref()
            .is_some_and(|round| round.winner_id.is_some())
        {
            return Err(
                ApiError::conflict("The round is already complete.").with_code("roundFinished")
            );
        }

        let current_player_id = self
            .round
            .as_ref()
            .ok_or_else(|| ApiError::conflict("There is no active round."))?
            .current_player_id;

        if current_player_id != player_id {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "It is not your turn.")
                .with_code("notYourTurn"));
        }
        if self.player(player_id).is_none() {
            return Err(ApiError::not_found(
                "This player is no longer registered for this session.",
            )
            .with_code("playerRemoved"));
        }

        self.restore_turn_start(player_id)?;
        self.clear_wrong_order();
        Ok(())
    }

    /// Validate the table and the player's initial meld. If the check fails,
    /// restore the turn-start table and rack and return the tiles that should be
    /// highlighted. If it succeeds, mark the initial meld as done and pass the
    /// turn. Empty-rack detection and scoring are intentionally not handled yet.
    fn check_turn(&mut self, player_id: Uuid) -> Result<CheckResult, ApiError> {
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
            let player = self.player(player_id).ok_or_else(|| {
                ApiError::not_found("This player is no longer registered for this session.")
                    .with_code("playerRemoved")
            })?;

            (
                round.table.clone(),
                player.rack.clone(),
                round.turn_table_snapshot.clone(),
                player.turn_rack_snapshot.clone(),
                round.current_player_id,
                player.has_initial_meld,
            )
        };

        if current_player_id != player_id {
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

        let wrong_order_ids = wrong_order_tile_ids(&table);
        let wrong_order_pending = self
            .round
            .as_ref()
            .is_some_and(|round| round.wrong_order_pending);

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
            if wrong_order_pending {
                if table_valid && wrong_order_ids.is_empty() {
                    self.clear_wrong_order();
                } else {
                    return self.wrong_order_penalty(player_id);
                }
            } else if table_valid && !wrong_order_ids.is_empty() {
                return Ok(self.remember_wrong_order(&wrong_order_ids));
            }

            if rack.is_empty() && table_valid && has_initial_meld {
                self.finish_round(player_id);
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
            self.restore_turn_start(player_id)?;
            let drawn_tile = self.draw_pool_tile(player_id);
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

        if wrong_order_pending {
            if table_valid && initial_meld_valid && wrong_order_ids.is_empty() {
                self.clear_wrong_order();
            } else {
                return self.wrong_order_penalty(player_id);
            }
        } else if table_valid && initial_meld_valid && !wrong_order_ids.is_empty() {
            return Ok(self.remember_wrong_order(&wrong_order_ids));
        }

        if !table_valid || !initial_meld_valid {
            let mut seen = HashSet::new();
            invalid_tile_ids.retain(|tile_id| seen.insert(tile_id.clone()));

            self.restore_turn_start(player_id)?;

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

        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.has_initial_meld = true;
        }

        if rack.is_empty() {
            self.finish_round(player_id);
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

    fn remember_wrong_order(&mut self, tile_ids: &[String]) -> CheckResult {
        if let Some(round) = self.round.as_mut() {
            round.wrong_order_pending = true;
        }
        CheckResult {
            valid: false,
            reason: Some(CheckReason::WrongOrder),
            invalid_tile_ids: tile_ids.to_vec(),
            no_play: false,
            drawn_tile: None,
        }
    }

    fn clear_wrong_order(&mut self) {
        if let Some(round) = self.round.as_mut() {
            round.wrong_order_pending = false;
        }
    }

    /// A second check with an unresolved ordering problem restores the turn
    /// start, gives the player one pool tile when available, and passes the
    /// turn.
    fn wrong_order_penalty(&mut self, player_id: Uuid) -> Result<CheckResult, ApiError> {
        self.restore_turn_start(player_id)?;
        let drawn_tile = self.draw_pool_tile(player_id);
        if self.advance_turn().is_none() {
            return Err(ApiError::conflict(
                "The next player could not be determined.",
            ));
        }
        if let Some(round) = self.round.as_mut() {
            round.wrong_order_pending = false;
        }
        Ok(CheckResult {
            valid: false,
            reason: Some(CheckReason::WrongOrderPenalty),
            invalid_tile_ids: Vec::new(),
            no_play: false,
            drawn_tile,
        })
    }

    /// End the round, award the winner the total of all opponents' racks and
    /// subtract every opponent's own rack value from their score.
    fn finish_round(&mut self, winner_id: Uuid) -> i64 {
        let mut winner_gain = 0i64;
        for player in &mut self.players {
            if player.id == winner_id {
                continue;
            }
            let loss = player.rack.iter().map(tile_score).sum::<i64>();
            winner_gain += loss;
            player.score -= loss;
        }
        if let Some(winner) = self
            .players
            .iter_mut()
            .find(|player| player.id == winner_id)
        {
            winner.score += winner_gain;
        }
        if let Some(round) = self.round.as_mut() {
            round.winner_id = Some(winner_id);
            round.winner_gain = winner_gain;
        }
        self.next_round_votes.clear();
        self.next_round_deadline = None;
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
            .player(next_player)
            .map(|player| rack_tile_ids(&player.rack))
            .unwrap_or_default();

        if let Some(round) = self.round.as_mut() {
            round.current_player_id = next_player;
            round.turn_started_at = SystemTime::now();
            round.turn_table_snapshot = table_snapshot;
        }
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.id == next_player)
        {
            player.turn_rack_snapshot = rack_snapshot;
        }
        if let Some(round) = self.round.as_mut() {
            round.wrong_order_pending = false;
        }

        Some(next_player)
    }

    /// Expire the current player's turn if a timeout (> 0s) is configured and
    /// has elapsed. If the table layout is currently valid, end the turn as if
    /// the player pressed Check; otherwise restore the turn-start state, draw
    /// one tile from the pool when available, and pass the turn.
    fn maybe_expire_turn(&mut self, timeout_seconds: u64) -> bool {
        if timeout_seconds == 0 {
            return false;
        }
        let Some((current_player_id, turn_started_at)) = self
            .round
            .as_ref()
            .filter(|round| round.winner_id.is_none())
            .map(|round| (round.current_player_id, round.turn_started_at))
        else {
            return false;
        };

        let elapsed = SystemTime::now()
            .duration_since(turn_started_at)
            .unwrap_or_default();
        if elapsed < Duration::from_secs(timeout_seconds) {
            return false;
        }

        self.expire_turn(current_player_id);
        true
    }

    fn expire_turn(&mut self, player_id: Uuid) {
        let table_valid = self
            .round
            .as_ref()
            .is_some_and(|round| round.table.iter().all(|set| validate_set(set).is_some()));

        if table_valid
            && let Ok(result) = self.check_turn(player_id)
            && result.valid
        {
            return;
        }

        let _ = self.restore_turn_start(player_id);
        self.clear_wrong_order();
        let _ = self.draw_pool_tile(player_id);
        let _ = self.advance_turn();
    }

    fn view(&self, base_url: &str) -> SessionView {
        SessionView {
            id: self.id,
            created_at: self.created_at_millis(),
            register_url: format!("{base_url}/player/register?session={}", self.id),
            qr_url: "/api/admin/session/qr.svg".to_owned(),
            players: self
                .players
                .iter()
                .map(|player| PlayerView {
                    name: player.name.clone(),
                    uuid: player.id,
                    score: player.score,
                    tile_count: player.rack.len(),
                    ready: self.start_votes.contains(&player.id),
                })
                .collect(),
            round: self.round.as_ref().map(|round| round.admin_view(self)),
        }
    }
}

struct PlayerRecord {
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
    wrong_order_pending: bool,
}

impl Round {
    fn admin_view(&self, session: &Session) -> AdminRoundView {
        let current_player_name = session
            .player(self.current_player_id)
            .map(|player| player.name.clone())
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
                .and_then(|winner_id| session.player(winner_id))
                .map(|player| player.name.clone()),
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

/// Split an invalid table set at valid set boundaries, then apply the stable
/// table order: groups sort internally by black-red-blue-yellow; every set is
/// sorted by its lowest number. Runs keep their internal sequence so a
/// wrong-order run is still visible for correction.
fn normalize_table(table: Vec<Vec<Tile>>) -> Vec<Vec<Tile>> {
    let mut sets = table
        .into_iter()
        .flat_map(|set| partition_table_set(&set).unwrap_or_else(|| vec![set]))
        .collect::<Vec<_>>();

    for set in &mut sets {
        if set_is_group(set) {
            set.sort_by_key(tile_color_order);
        }
    }
    sets
}

fn tile_color_order(tile: &Tile) -> u8 {
    match tile {
        Tile::Number { color, .. } => match color {
            TileColor::Black => 0,
            TileColor::Red => 1,
            TileColor::Blue => 2,
            TileColor::Orange => 3,
        },
        Tile::Joker { .. } => 4,
    }
}

fn set_is_group(set: &[Tile]) -> bool {
    let naturals = set
        .iter()
        .filter_map(|tile| match tile {
            Tile::Number { color, value, .. } => Some((*color, *value)),
            Tile::Joker { .. } => None,
        })
        .collect::<Vec<_>>();
    if naturals.is_empty() {
        return false;
    }
    let joker_count = set.len() - naturals.len();
    validate_group(&naturals, joker_count, set.len()).is_some()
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

/// A run is legal when sorted but only "ordered" if its displayed sequence
/// matches one of the possible consecutive runs (Jokers may fill any slot).
fn run_order_is_valid(set: &[Tile]) -> bool {
    let naturals = set
        .iter()
        .filter_map(|tile| match tile {
            Tile::Number { color, value, .. } => Some((*color, *value)),
            Tile::Joker { .. } => None,
        })
        .collect::<Vec<_>>();
    let joker_count = set.len() - naturals.len();
    if validate_run(&naturals, joker_count, set.len()).is_none() {
        return true;
    }

    (1..=13usize.saturating_sub(set.len()) + 1).any(|start| {
        set.iter().enumerate().all(|(index, tile)| match tile {
            Tile::Joker { .. } => true,
            Tile::Number { value, .. } => usize::from(*value) == start + index,
        })
    })
}

fn wrong_order_tile_ids(table: &[Vec<Tile>]) -> Vec<String> {
    table
        .iter()
        .filter(|set| validate_set(set).is_some() && !run_order_is_valid(set))
        .flat_map(|set| set.iter().map(|tile| tile.id().to_owned()))
        .collect()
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

fn seconds_until(deadline: Instant) -> u64 {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        0
    } else {
        remaining.as_millis().div_ceil(1000) as u64
    }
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
    players: Vec<PlayerView>,
    round: Option<AdminRoundView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerView {
    name: String,
    uuid: Uuid,
    score: i64,
    tile_count: usize,
    ready: bool,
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

fn remaining_turn_seconds(started_at: SystemTime, timeout_seconds: u64) -> Option<u64> {
    if timeout_seconds == 0 {
        return None;
    }
    let deadline = started_at + Duration::from_secs(timeout_seconds);
    let remaining = deadline
        .duration_since(SystemTime::now())
        .unwrap_or_default();
    if remaining.is_zero() {
        Some(0)
    } else {
        Some(remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSessionResponse {
    session: Option<SessionView>,
    turn_timeout_seconds: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminSettingsRequest {
    turn_timeout_seconds: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StartSessionResponse {
    session: SessionView,
    terminated_session_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemovePlayerResponse {
    session: SessionView,
    removed_player_id: Uuid,
    round_canceled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerStateQuery {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerStateResponse {
    session_id: Uuid,
    player: PlayerSummaryView,
    players: Vec<ScoreboardPlayerView>,
    round: Option<PlayerRoundView>,
    next_round: Option<NextRoundView>,
    start_ready: bool,
    ready_count: usize,
    player_count: usize,
    all_ready: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NextRoundView {
    agreed: bool,
    votes: usize,
    player_count: usize,
    seconds_remaining: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerSummaryView {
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
    ready: bool,
    is_self: bool,
    is_current_turn: bool,
    is_winner: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerRoundView {
    number: u32,
    current_player_id: Uuid,
    current_player_name: String,
    turn_started_at: u64,
    turn_elapsed_seconds: u64,
    turn_timeout_seconds: u64,
    turn_remaining_seconds: Option<u64>,
    pool_tile_count: usize,
    is_current_player: bool,
    is_participant: bool,
    finished: bool,
    winner_id: Option<Uuid>,
    winner_name: Option<String>,
    winner_gain: i64,
    initial_meld_required: bool,
    retrievable_tile_ids: Vec<String>,
    wrong_order_tile_ids: Vec<String>,
    table: Vec<Vec<Tile>>,
    rack: Vec<Tile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MoveTilesRequest {
    session_id: Uuid,
    player_id: Uuid,
    table: Vec<Vec<String>>,
    rack: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckTurnRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckTurnResponse {
    valid: bool,
    reason: Option<CheckReason>,
    invalid_tile_ids: Vec<String>,
    no_play: bool,
    drawn_tile: Option<Tile>,
    state: PlayerStateResponse,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerStartRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerLeaveRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerNextRoundRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerJoinRoundRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DrawTileRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DrawTileResponse {
    drawn_tile: Tile,
    state: PlayerStateResponse,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreTurnRequest {
    session_id: Uuid,
    player_id: Uuid,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreTurnResponse {
    state: PlayerStateResponse,
}

#[derive(Debug, Deserialize)]
struct AdminLoginRequest {
    password: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationSessionQuery {
    player_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterRequest {
    session_id: Uuid,
    player_id: Uuid,
    name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationResponse {
    player_id: Uuid,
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
    WrongOrder,
    WrongOrderPenalty,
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
        .route("/api/admin/settings", put(update_admin_settings))
        .route("/api/admin/session/qr.svg", get(session_qr))
        .route(
            "/api/admin/session/players/{player_id}",
            delete(remove_player),
        )
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));

    Router::new()
        .route("/", get(|| async { Redirect::temporary("/admin") }))
        .route("/admin", get(index))
        .route("/player", get(index))
        .route("/player/game", get(index))
        .route("/player/register", get(index))
        .route("/assets/styles.css", get(styles))
        .route("/assets/app.js", get(app_js))
        .route("/assets/i18n.js", get(i18n_js))
        .route("/favicon.svg", get(favicon))
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/auth", get(admin_auth_status))
        .merge(protected_admin)
        .route("/api/player/register", post(register_player))
        .route(
            "/api/player/register/session/{session_id}",
            get(validate_registration_session),
        )
        .route("/api/player/state", get(player_state))
        .route("/api/player/start", post(start_player_session))
        .route("/api/player/next-round", post(next_round))
        .route("/api/player/join", post(join_current_round))
        .route("/api/player/leave", post(leave_player_session))
        .route("/api/player/move", post(move_tiles))
        .route("/api/player/check", post(check_turn))
        .route("/api/player/draw", post(draw_tile))
        .route("/api/player/restore", post(restore_turn))
        .fallback(spa_fallback)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            session_activity,
        ))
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
    for name in ["fly-player-ip", "x-forwarded-for"] {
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
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    if let Some(session) = server.session.as_mut() {
        session.maybe_start_next_round(Instant::now());
        session.maybe_expire_turn(timeout);
    }

    Json(AdminSessionResponse {
        session: server
            .session
            .as_ref()
            .map(|session| session.view(&base_url)),
        turn_timeout_seconds: timeout,
    })
}

async fn update_admin_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AdminSettingsRequest>,
) -> Result<Json<AdminSessionResponse>, ApiError> {
    if payload.turn_timeout_seconds > MAX_TURN_TIMEOUT_SECONDS {
        return Err(
            ApiError::bad_request("Turn timeout must be between 0 and 300 seconds.")
                .with_code("invalidTurnTimeout"),
        );
    }

    let base_url = state.base_url(&headers);
    let mut server = state.inner.write().await;
    let changed = server.turn_timeout_seconds != payload.turn_timeout_seconds;
    server.turn_timeout_seconds = payload.turn_timeout_seconds;
    let timeout = server.turn_timeout_seconds;

    if let Some(session) = server.session.as_mut() {
        session.maybe_start_next_round(Instant::now());
        if changed
            && let Some(round) = session.round.as_mut()
            && round.winner_id.is_none()
        {
            round.turn_started_at = SystemTime::now();
        }
    }

    Ok(Json(AdminSessionResponse {
        session: server
            .session
            .as_ref()
            .map(|session| session.view(&base_url)),
        turn_timeout_seconds: timeout,
    }))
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

async fn remove_player(
    State(state): State<AppState>,
    Path(player_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<RemovePlayerResponse>, ApiError> {
    let base_url = state.base_url(&headers);
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .ok_or_else(|| ApiError::not_found("There is no active session."))?;

    if session.player(player_id).is_none() {
        return Err(ApiError::not_found(
            "This player is no longer in the session.",
        ));
    }

    let round_canceled = session.remove_player(player_id);

    Ok(Json(RemovePlayerResponse {
        session: session.view(&base_url),
        removed_player_id: player_id,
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

    if let Some(player_id) = query.player_id
        && session.player(player_id).is_none()
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "This player is no longer registered for this session.",
        )
        .with_code("playerRemoved"));
    }

    Ok(Json(json!({ "valid": true })))
}

async fn player_state(
    State(state): State<AppState>,
    Query(query): Query<PlayerStateQuery>,
) -> Result<Json<PlayerStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == query.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active. Ask the host for a new QR code.")
                .with_code("sessionEnded")
        })?;

    if session.player(query.player_id).is_none() {
        return Err(
            ApiError::not_found("This player is no longer registered for this session.")
                .with_code("playerRemoved"),
        );
    }
    session.maybe_start_next_round(Instant::now());
    session.maybe_expire_turn(timeout);
    Ok(Json(player_state_response(
        session,
        query.player_id,
        timeout,
    )?))
}

async fn start_player_session(
    State(state): State<AppState>,
    Json(payload): Json<PlayerStartRequest>,
) -> Result<Json<PlayerStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.mark_start(payload.player_id)?;
    Ok(Json(player_state_response(
        session,
        payload.player_id,
        timeout,
    )?))
}

async fn leave_player_session(
    State(state): State<AppState>,
    Json(payload): Json<PlayerLeaveRequest>,
) -> Result<StatusCode, ApiError> {
    let mut server = state.inner.write().await;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    if session.player(payload.player_id).is_none() {
        return Err(
            ApiError::not_found("This player is no longer registered for this session.")
                .with_code("playerRemoved"),
        );
    }
    session.remove_player(payload.player_id);
    Ok(StatusCode::NO_CONTENT)
}

fn ordered_player_ids(session: &Session, self_id: Uuid) -> Vec<Uuid> {
    let mut participants = Vec::with_capacity(session.players.len());
    let mut others = Vec::new();

    if let Some(round) = session.round.as_ref() {
        for &id in &round.participants {
            if session.player(id).is_some() && !participants.contains(&id) {
                participants.push(id);
            }
        }
        for &id in &session.turn_order {
            if session.player(id).is_some() && !participants.contains(&id) && !others.contains(&id)
            {
                others.push(id);
            }
        }
    } else {
        for &id in &session.turn_order {
            if session.player(id).is_some() && !participants.contains(&id) {
                participants.push(id);
            }
        }
    }

    for player in &session.players {
        if !participants.contains(&player.id) && !others.contains(&player.id) {
            if session.round.is_some() {
                others.push(player.id);
            } else {
                participants.push(player.id);
            }
        }
    }

    if let Some(self_pos) = participants.iter().position(|&id| id == self_id) {
        let len = participants.len();
        participants.rotate_left((self_pos + 1) % len);
        let self_id = participants.pop();
        participants.extend(others);
        if let Some(self_id) = self_id {
            participants.push(self_id);
        }
        participants
    } else {
        let mut order = participants;
        order.extend(others.into_iter().filter(|&id| id != self_id));
        if session.player(self_id).is_some() {
            order.push(self_id);
        }
        order
    }
}

fn player_state_response(
    session: &Session,
    player_id: Uuid,
    turn_timeout_seconds: u64,
) -> Result<PlayerStateResponse, ApiError> {
    let player = session.player(player_id).ok_or_else(|| {
        ApiError::not_found("This player is no longer registered for this session.")
            .with_code("playerRemoved")
    })?;

    let round = session.round.as_ref();
    let players = ordered_player_ids(session, player_id)
        .into_iter()
        .filter_map(|id| session.player(id))
        .map(|entry| ScoreboardPlayerView {
            name: entry.name.clone(),
            score: entry.score,
            tile_count: entry.rack.len(),
            ready: session.start_votes.contains(&entry.id),
            is_self: entry.id == player_id,
            is_current_turn: round.is_some_and(|round| {
                round.winner_id.is_none() && round.current_player_id == entry.id
            }),
            is_winner: round.is_some_and(|round| round.winner_id == Some(entry.id)),
        })
        .collect::<Vec<_>>();

    let round_view = round.map(|round| {
        let finished = round.winner_id.is_some();
        let is_current_player = !finished && round.current_player_id == player_id;
        let is_participant = round.participants.contains(&player_id);
        let current_player_name = session
            .player(round.current_player_id)
            .map(|player| player.name.clone())
            .unwrap_or_else(|| "Unknown player".to_owned());
        let rack_ids = player
            .rack
            .iter()
            .map(|tile| tile.id())
            .collect::<std::collections::HashSet<_>>();
        let retrievable_tile_ids = if is_current_player {
            player
                .turn_rack_snapshot
                .iter()
                .filter(|tile_id| !rack_ids.contains(tile_id.as_str()))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        let wrong_order_tile_ids = if round.wrong_order_pending {
            wrong_order_tile_ids(&round.table)
        } else {
            Vec::new()
        };

        PlayerRoundView {
            number: round.number,
            current_player_id: round.current_player_id,
            current_player_name,
            turn_started_at: system_time_millis(round.turn_started_at),
            turn_elapsed_seconds: if finished {
                0
            } else {
                elapsed_seconds(round.turn_started_at)
            },
            turn_timeout_seconds,
            turn_remaining_seconds: if finished {
                None
            } else {
                remaining_turn_seconds(round.turn_started_at, turn_timeout_seconds)
            },
            pool_tile_count: round.pool.len(),
            is_current_player,
            is_participant,
            finished,
            winner_id: round.winner_id,
            winner_name: round
                .winner_id
                .and_then(|winner_id| session.player(winner_id))
                .map(|player| player.name.clone()),
            winner_gain: round.winner_gain,
            initial_meld_required: is_current_player && !player.has_initial_meld,
            retrievable_tile_ids,
            wrong_order_tile_ids,
            table: round.table.clone(),
            rack: player.rack.clone(),
        }
    });

    let next_round = if round.is_some_and(|round| round.winner_id.is_some()) {
        Some(NextRoundView {
            agreed: session.next_round_votes.contains(&player_id),
            votes: session.next_round_votes.len(),
            player_count: session.players.len(),
            seconds_remaining: session.next_round_deadline.map(seconds_until),
        })
    } else {
        None
    };

    Ok(PlayerStateResponse {
        session_id: session.id,
        player: PlayerSummaryView {
            name: player.name.clone(),
            uuid: player.id,
            score: player.score,
        },
        players,
        round: round_view,
        next_round,
        start_ready: session.start_votes.contains(&player_id),
        ready_count: session.start_votes.len(),
        player_count: session.players.len(),
        all_ready: session.all_players_ready(),
    })
}

async fn next_round(
    State(state): State<AppState>,
    Json(payload): Json<PlayerNextRoundRequest>,
) -> Result<Json<PlayerStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.mark_next_round(payload.player_id)?;
    Ok(Json(player_state_response(
        session,
        payload.player_id,
        timeout,
    )?))
}

async fn join_current_round(
    State(state): State<AppState>,
    Json(payload): Json<PlayerJoinRoundRequest>,
) -> Result<Json<PlayerStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.join_current_round(payload.player_id)?;
    Ok(Json(player_state_response(
        session,
        payload.player_id,
        timeout,
    )?))
}

async fn move_tiles(
    State(state): State<AppState>,
    Json(payload): Json<MoveTilesRequest>,
) -> Result<Json<PlayerStateResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.maybe_expire_turn(timeout);
    session.apply_move(payload.player_id, payload.table, payload.rack)?;

    Ok(Json(player_state_response(
        session,
        payload.player_id,
        timeout,
    )?))
}

async fn check_turn(
    State(state): State<AppState>,
    Json(payload): Json<CheckTurnRequest>,
) -> Result<Json<CheckTurnResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.maybe_expire_turn(timeout);
    let result = session.check_turn(payload.player_id)?;
    let state = player_state_response(session, payload.player_id, timeout)?;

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
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.maybe_expire_turn(timeout);
    let drawn_tile = session.draw_tile(payload.player_id)?;
    let state = player_state_response(session, payload.player_id, timeout)?;

    Ok(Json(DrawTileResponse { drawn_tile, state }))
}

async fn restore_turn(
    State(state): State<AppState>,
    Json(payload): Json<RestoreTurnRequest>,
) -> Result<Json<RestoreTurnResponse>, ApiError> {
    let mut server = state.inner.write().await;
    let timeout = server.turn_timeout_seconds;
    let session = server
        .session
        .as_mut()
        .filter(|session| session.id == payload.session_id)
        .ok_or_else(|| {
            ApiError::not_found("This session is no longer active.").with_code("sessionEnded")
        })?;

    session.maybe_expire_turn(timeout);
    session.restore_turn(payload.player_id)?;
    let state = player_state_response(session, payload.player_id, timeout)?;

    Ok(Json(RestoreTurnResponse { state }))
}

async fn register_player(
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

    if session.player(payload.player_id).is_some() {
        return Err(
            ApiError::conflict("This device is already registered for this session.")
                .with_code("duplicatePlayer"),
        );
    }

    if session.players.len() >= MAX_PLAYERS {
        return Err(ApiError::conflict(
            "This session already has six players. A player must leave before another can join.",
        )
        .with_code("sessionFull"));
    }

    let mut rack = Vec::new();
    let mut joined_round = false;
    if let Some(round) = session.round.as_mut()
        && round.winner_id.is_none()
    {
        for _ in 0..14 {
            if let Some(tile) = round.pool.pop() {
                rack.push(tile);
            }
        }
        round.participants.push(payload.player_id);
        joined_round = true;
    }

    session.players.push(PlayerRecord {
        id: payload.player_id,
        name: name.clone(),
        score: 0,
        rack,
        turn_rack_snapshot: Vec::new(),
        has_initial_meld: false,
    });
    if !session.turn_order.contains(&payload.player_id) {
        if session.round.is_none() {
            let insert_at =
                (Uuid::new_v4().as_u128() % (session.turn_order.len() as u128 + 1)) as usize;
            session.turn_order.insert(insert_at, payload.player_id);
        } else {
            session.turn_order.push(payload.player_id);
        }
    }

    Ok((
        StatusCode::CREATED,
        Json(RegistrationResponse {
            player_id: payload.player_id,
            name: name.clone(),
            score: 0,
            greeting: format!("Welcome, {name}!"),
            message: if joined_round {
                "You joined the current round. Your tiles were drawn from the pool.".to_owned()
            } else {
                "You are registered for this session. Press Start round when you are ready."
                    .to_owned()
            },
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

/// Player and admin API calls count as session activity. Idle sessions are
/// dropped before the request is handled; browser assets and health checks do
/// not extend the session.
async fn session_activity(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/api/") {
        let now = Instant::now();
        let mut server = state.inner.write().await;
        server.expire_idle_session(now);
        if let Some(session) = server.session.as_mut() {
            session.last_activity = now;
        }
    }
    next.run(request).await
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
        session.players = vec![
            PlayerRecord {
                id: player_a,
                name: "Ada".to_owned(),
                score: 0,
                turn_rack_snapshot: rack_tile_ids(&rack_a),
                has_initial_meld: false,
                rack: rack_a,
            },
            PlayerRecord {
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
            wrong_order_pending: false,
        });
        (session, player_a, player_b)
    }

    fn add_test_player(session: &mut Session, name: &str) -> Uuid {
        let id = Uuid::new_v4();
        session.players.push(PlayerRecord {
            id,
            name: name.to_owned(),
            score: 0,
            rack: Vec::new(),
            turn_rack_snapshot: Vec::new(),
            has_initial_meld: false,
        });
        session.turn_order.push(id);
        id
    }

    #[test]
    fn run_order_is_checked_without_rejecting_the_set() {
        let unordered = [
            number("9r", TileColor::Red, 9),
            number("8r", TileColor::Red, 8),
            number("10r", TileColor::Red, 10),
        ];
        let ordered = [
            number("8r", TileColor::Red, 8),
            number("9r", TileColor::Red, 9),
            number("10r", TileColor::Red, 10),
        ];
        assert!(validate_set(&unordered).is_some());
        assert!(validate_set(&ordered).is_some());
        assert!(!run_order_is_valid(&unordered));
        assert!(run_order_is_valid(&ordered));

        let joker_first = [
            joker("j1"),
            number("12r", TileColor::Red, 12),
            number("13r", TileColor::Red, 13),
        ];
        assert!(run_order_is_valid(&joker_first));
        let joker_middle = [
            number("12r", TileColor::Red, 12),
            joker("j1"),
            number("13r", TileColor::Red, 13),
        ];
        assert!(!run_order_is_valid(&joker_middle));
    }

    #[test]
    fn wrong_order_first_check_is_remembered_and_penalized_on_second_check() {
        let table = vec![vec![
            number("9r", TileColor::Red, 9),
            number("8r", TileColor::Red, 8),
            number("10r", TileColor::Red, 10),
        ]];
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), table);
        session.player_mut(player_a).unwrap().has_initial_meld = true;
        session
            .round
            .as_mut()
            .unwrap()
            .pool
            .push(number("5b", TileColor::Blue, 5));

        let first = session.check_turn(player_a).unwrap();
        assert!(!first.valid);
        assert_eq!(first.reason, Some(CheckReason::WrongOrder));
        assert!(session.round.as_ref().unwrap().wrong_order_pending);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
        assert_eq!(
            player_state_response(&session, player_a, 0)
                .unwrap()
                .round
                .unwrap()
                .wrong_order_tile_ids
                .len(),
            3
        );

        let second = session.check_turn(player_a).unwrap();
        assert!(!second.valid);
        assert_eq!(second.reason, Some(CheckReason::WrongOrderPenalty));
        assert!(second.drawn_tile.is_some());
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert!(!session.round.as_ref().unwrap().wrong_order_pending);
        assert_eq!(session.player(player_a).unwrap().rack.len(), 1);
    }

    #[test]
    fn correcting_the_order_lets_the_turn_end_normally() {
        let rack_a = vec![
            number("9r", TileColor::Red, 9),
            number("8r", TileColor::Red, 8),
            number("10r", TileColor::Red, 10),
            number("5b", TileColor::Blue, 5),
        ];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());
        session.player_mut(player_a).unwrap().has_initial_meld = true;

        session
            .apply_move(
                player_a,
                vec![vec!["9r".to_owned(), "8r".to_owned(), "10r".to_owned()]],
                vec!["5b".to_owned()],
            )
            .unwrap();
        let first = session.check_turn(player_a).unwrap();
        assert_eq!(first.reason, Some(CheckReason::WrongOrder));
        assert!(session.round.as_ref().unwrap().wrong_order_pending);

        session
            .apply_move(
                player_a,
                vec![vec!["8r".to_owned(), "9r".to_owned(), "10r".to_owned()]],
                vec!["5b".to_owned()],
            )
            .unwrap();
        let corrected = session.check_turn(player_a).unwrap();
        assert!(corrected.valid);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert!(!session.round.as_ref().unwrap().wrong_order_pending);
    }

    #[test]
    fn table_keeps_set_order_and_group_colors_and_run_sequence() {
        let group_12 = vec![
            number("12r", TileColor::Red, 12),
            number("12b", TileColor::Blue, 12),
            number("12k", TileColor::Black, 12),
        ];
        let run_8 = vec![
            number("9r", TileColor::Red, 9),
            number("8r", TileColor::Red, 8),
            number("10r", TileColor::Red, 10),
        ];
        let group_5 = vec![
            number("5r", TileColor::Red, 5),
            number("5b", TileColor::Blue, 5),
            number("5o", TileColor::Orange, 5),
            number("5k", TileColor::Black, 5),
        ];
        let group_3 = vec![
            number("3b", TileColor::Blue, 3),
            number("3r", TileColor::Red, 3),
            number("3k", TileColor::Black, 3),
        ];

        let ordered = normalize_table(vec![group_12, run_8, group_5, group_3]);
        let first_values = ordered
            .iter()
            .map(|set| match &set[0] {
                Tile::Number { value, .. } => *value,
                Tile::Joker { .. } => 0,
            })
            .collect::<Vec<_>>();
        assert_eq!(first_values, vec![12, 9, 5, 3]);

        let colors = ordered[2]
            .iter()
            .filter_map(|tile| match tile {
                Tile::Number { color, .. } => Some(*color),
                Tile::Joker { .. } => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            colors,
            vec![
                TileColor::Black,
                TileColor::Red,
                TileColor::Blue,
                TileColor::Orange
            ]
        );

        let run_ids = ordered[1]
            .iter()
            .map(|tile| tile.id().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(run_ids, vec!["9r", "8r", "10r"]);
    }

    #[test]
    fn splitting_a_set_keeps_both_parts_in_place() {
        let before = vec![
            number("12k", TileColor::Black, 12),
            number("12r", TileColor::Red, 12),
            number("12b", TileColor::Blue, 12),
        ];
        let combined = vec![
            number("1r", TileColor::Red, 1),
            number("2r", TileColor::Red, 2),
            number("3r-a", TileColor::Red, 3),
            number("3r-b", TileColor::Red, 3),
            number("4r", TileColor::Red, 4),
            number("5r", TileColor::Red, 5),
        ];
        let after = vec![
            number("10k", TileColor::Black, 10),
            number("10r", TileColor::Red, 10),
            number("10b", TileColor::Blue, 10),
        ];

        let normalized = normalize_table(vec![before, combined, after]);
        let ids = normalized
            .iter()
            .map(|set| set.iter().map(|tile| tile.id()).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec![
                vec!["12k", "12r", "12b"],
                vec!["1r", "2r", "3r-a"],
                vec!["3r-b", "4r", "5r"],
                vec!["10k", "10r", "10b"],
            ]
        );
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
        assert!(session.player(player_a).unwrap().has_initial_meld);
        let round = session.round.as_ref().unwrap();
        assert_eq!(round.current_player_id, player_b);
        assert_eq!(table_tile_count(&round.table), 3);
        assert_eq!(
            session.player(player_b).unwrap().turn_rack_snapshot,
            vec!["9b".to_owned()]
        );
    }

    #[test]
    fn run_of_eleven_twelve_thirteen_and_a_joker_completes_the_initial_meld() {
        for (label, set) in [
            ("joker first", ["j1", "12r", "13r"]),
            ("joker between", ["11r", "j1", "13r"]),
            ("joker last", ["11r", "12r", "j1"]),
        ] {
            let rack_a = vec![
                number("11r", TileColor::Red, 11),
                number("12r", TileColor::Red, 12),
                number("13r", TileColor::Red, 13),
                joker("j1"),
                number("5b", TileColor::Blue, 5),
            ];
            let (mut session, player_a, player_b) =
                test_session(rack_a, vec![number("9b", TileColor::Blue, 9)], Vec::new());

            let rack_ids = ["11r", "12r", "13r", "j1", "5b"]
                .into_iter()
                .filter(|tile_id| !set.contains(tile_id))
                .map(str::to_owned)
                .collect::<Vec<_>>();
            session
                .apply_move(
                    player_a,
                    vec![set.iter().map(|id| (*id).to_owned()).collect()],
                    rack_ids,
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
                session.player(player_a).unwrap().has_initial_meld,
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
        assert!(session.player(player_a).unwrap().has_initial_meld);
    }

    #[test]
    fn idle_sessions_expire_after_four_hours() {
        let (mut session, _, _) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.last_activity = Instant::now() - Duration::from_secs(4 * 60 * 60 + 1);
        let mut server = ServerState {
            session: Some(session),
            turn_timeout_seconds: 0,
        };
        server.expire_idle_session(Instant::now());
        assert!(server.session.is_none());

        let (session, _, _) = test_session(Vec::new(), Vec::new(), Vec::new());
        let mut server = ServerState {
            session: Some(session),
            turn_timeout_seconds: 0,
        };
        server.expire_idle_session(Instant::now());
        assert!(server.session.is_some());
    }

    #[test]
    fn next_round_starts_when_every_player_accepts() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a, player_b];
        session.next_starter_index = 1;
        session.finish_round(player_a);
        assert!(session.next_round_deadline.is_none());

        session.mark_next_round(player_a).unwrap();
        assert_eq!(session.round.as_ref().unwrap().number, 1);
        assert!(session.next_round_deadline.is_none());
        session.mark_next_round(player_b).unwrap();

        let round = session.round.as_ref().unwrap();
        assert_eq!(round.number, 2);
        assert!(round.winner_id.is_none());
        assert_eq!(round.participants.len(), 2);
        assert_eq!(session.next_round_votes.len(), 0);
        assert!(session.next_round_deadline.is_none());
        assert_eq!(session.player(player_a).unwrap().rack.len(), 14);
        assert_eq!(session.player(player_b).unwrap().rack.len(), 14);
    }

    #[test]
    fn next_round_starts_at_the_deadline_after_two_acceptances() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a, player_b];
        let player_c = add_test_player(&mut session, "Linus");
        session.next_starter_index = 1;
        session.finish_round(player_a);

        session.mark_next_round(player_a).unwrap();
        assert!(session.next_round_deadline.is_none());
        session.mark_next_round(player_b).unwrap();
        assert!(session.next_round_deadline.is_some());
        assert_eq!(session.round.as_ref().unwrap().number, 1);

        session.next_round_deadline = Some(Instant::now() - Duration::from_secs(1));
        assert!(session.maybe_start_next_round(Instant::now()));

        let round = session.round.as_ref().unwrap();
        assert_eq!(round.number, 2);
        assert_eq!(round.participants, vec![player_a, player_b]);
        assert_eq!(session.player(player_a).unwrap().rack.len(), 14);
        assert_eq!(session.player(player_b).unwrap().rack.len(), 14);
        assert!(session.player(player_c).unwrap().rack.is_empty());
    }

    #[test]
    fn one_acceptance_does_not_start_a_next_round() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a, player_b];
        add_test_player(&mut session, "Linus");
        session.finish_round(player_a);
        session.mark_next_round(player_a).unwrap();
        session.next_round_deadline = Some(Instant::now() - Duration::from_secs(1));
        assert!(!session.maybe_start_next_round(Instant::now()));
        assert_eq!(session.round.as_ref().unwrap().number, 1);
    }

    #[test]
    fn player_state_exposes_next_round_and_participation_flags() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a, player_b];
        let player_c = add_test_player(&mut session, "Linus");
        session.finish_round(player_a);

        let state = player_state_response(&session, player_a, 0).unwrap();
        let next = state.next_round.unwrap();
        assert_eq!(next.votes, 0);
        assert_eq!(next.player_count, 3);
        assert!(!next.agreed);
        assert!(next.seconds_remaining.is_none());
        assert!(state.round.as_ref().unwrap().is_participant);

        session.mark_next_round(player_a).unwrap();
        let state = player_state_response(&session, player_a, 0).unwrap();
        let next = state.next_round.unwrap();
        assert!(next.agreed);
        assert!(next.seconds_remaining.is_none());

        session.mark_next_round(player_b).unwrap();
        let state = player_state_response(&session, player_c, 0).unwrap();
        assert!(state.next_round.unwrap().seconds_remaining.is_some());

        session.next_round_deadline = Some(Instant::now() - Duration::from_secs(1));
        session.maybe_start_next_round(Instant::now());
        let state_a = player_state_response(&session, player_a, 0).unwrap();
        let state_b = player_state_response(&session, player_b, 0).unwrap();
        let state_c = player_state_response(&session, player_c, 0).unwrap();
        assert!(state_a.round.as_ref().unwrap().is_participant);
        assert!(state_b.round.as_ref().unwrap().is_participant);
        assert!(!state_c.round.as_ref().unwrap().is_participant);
        assert!(state_a.next_round.is_none());
    }

    #[test]
    fn a_player_who_skipped_can_join_the_new_round_later() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a, player_b];
        let player_c = add_test_player(&mut session, "Linus");
        session.finish_round(player_a);
        session.mark_next_round(player_a).unwrap();
        session.mark_next_round(player_b).unwrap();
        session.next_round_deadline = Some(Instant::now() - Duration::from_secs(1));
        session.maybe_start_next_round(Instant::now());

        assert!(
            !session
                .round
                .as_ref()
                .unwrap()
                .participants
                .contains(&player_c)
        );
        session.join_current_round(player_c).unwrap();
        assert_eq!(session.round.as_ref().unwrap().participants.len(), 3);
        assert_eq!(session.player(player_c).unwrap().rack.len(), 14);
    }

    #[test]
    fn a_next_round_does_not_start_without_any_acceptance() {
        let (mut session, player_a, _) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.turn_order = vec![player_a];
        session.finish_round(player_a);
        session.next_round_deadline = Some(Instant::now() - Duration::from_secs(1));
        assert!(!session.maybe_start_next_round(Instant::now()));
        assert_eq!(session.round.as_ref().unwrap().number, 1);
    }

    #[test]
    fn avatar_order_rotates_from_next_turn_to_self() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        let player_c = add_test_player(&mut session, "Linus");
        let player_d = add_test_player(&mut session, "Katherine");
        session.turn_order = vec![player_a, player_b, player_c, player_d];
        session.round.as_mut().unwrap().participants = session.turn_order.clone();

        let names = |session: &Session, viewer| {
            player_state_response(session, viewer, 0)
                .unwrap()
                .players
                .into_iter()
                .map(|p| p.name)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            names(&session, player_a),
            vec!["Grace", "Linus", "Katherine", "Ada"]
        );
        assert_eq!(
            names(&session, player_b),
            vec!["Linus", "Katherine", "Ada", "Grace"]
        );
        assert_eq!(
            names(&session, player_c),
            vec!["Katherine", "Ada", "Grace", "Linus"]
        );
        assert_eq!(
            names(&session, player_d),
            vec!["Ada", "Grace", "Linus", "Katherine"]
        );

        // If a player skips a round, participants stay rotated with the next
        // participant at the top and self at the bottom.
        session.round.as_mut().unwrap().participants = vec![player_a, player_c, player_d];
        assert_eq!(
            names(&session, player_a),
            vec!["Linus", "Katherine", "Grace", "Ada"]
        );
        assert_eq!(
            names(&session, player_c),
            vec!["Katherine", "Ada", "Grace", "Linus"]
        );
        assert_eq!(
            names(&session, player_d),
            vec!["Ada", "Linus", "Grace", "Katherine"]
        );
        assert_eq!(
            names(&session, player_b),
            vec!["Ada", "Linus", "Katherine", "Grace"]
        );

        // Before the first round, the session turn order is still rotated
        // relative to each viewer.
        session.round = None;
        assert_eq!(
            names(&session, player_a),
            vec!["Grace", "Linus", "Katherine", "Ada"]
        );
        assert_eq!(
            names(&session, player_c),
            vec!["Katherine", "Ada", "Grace", "Linus"]
        );
    }

    #[test]
    fn shuffled_turn_order_is_kept_and_rotates_for_the_next_round() {
        let (mut session, player_a, player_b) = test_session(Vec::new(), Vec::new(), Vec::new());
        session.round = None;
        session.turn_order.clear();
        session.next_starter_index = 0;
        session.start_votes.extend([player_a, player_b]);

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
        session.start_votes.extend([player_a, player_b]);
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
        for player in &mut session.players {
            if player.id == player_a {
                player.has_initial_meld = true;
                player.score = 10;
            } else {
                player.score = 20;
            }
        }

        let result = session.check_turn(player_a).unwrap();
        assert!(result.valid);

        let round = session.round.as_ref().unwrap();
        assert_eq!(round.winner_id, Some(player_a));
        assert_eq!(round.winner_gain, 50);
        assert_eq!(round.current_player_id, player_a);
        assert_eq!(session.player(player_a).unwrap().score, 60);
        assert_eq!(session.player(player_b).unwrap().score, -30);

        let view = player_state_response(&session, player_a, 0).unwrap();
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
            .players
            .iter_mut()
            .find(|player| player.id == player_a)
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
            .players
            .iter_mut()
            .find(|player| player.id == player_a)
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
        assert_eq!(session.player(player_a).unwrap().score, 0);
        assert_eq!(session.player(player_b).unwrap().score, 0);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
    }

    #[test]
    fn a_check_without_a_new_tile_draws_and_passes() {
        let rack_a = vec![number("9r", TileColor::Red, 9)];
        let rack_b = vec![number("8b", TileColor::Blue, 8)];
        let (mut session, player_a, player_b) = test_session(rack_a, rack_b, Vec::new());
        session
            .players
            .iter_mut()
            .find(|player| player.id == player_a)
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
        let rack = &session.player(player_a).unwrap().rack;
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
        assert_eq!(session.player(player_a).unwrap().rack.len(), 1);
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
        assert_eq!(session.player(player_a).unwrap().rack.len(), 1);
    }

    #[test]
    fn restoring_a_turn_reverts_table_and_rack_without_drawing_or_passing() {
        let rack_a = vec![
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        let pool = vec![number("10b", TileColor::Blue, 10)];
        let (mut session, player_a, _) = test_session(rack_a, Vec::new(), Vec::new());
        session.round.as_mut().unwrap().pool = pool;

        session
            .apply_move(player_a, vec![vec!["5r".to_owned()]], vec!["6r".to_owned()])
            .unwrap();
        session.round.as_mut().unwrap().wrong_order_pending = true;

        session.restore_turn(player_a).unwrap();

        assert!(session.round.as_ref().unwrap().table.is_empty());
        assert_eq!(session.round.as_ref().unwrap().pool.len(), 1);
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);
        assert!(!session.round.as_ref().unwrap().wrong_order_pending);
        assert_eq!(
            session
                .player(player_a)
                .unwrap()
                .rack
                .iter()
                .map(Tile::id)
                .collect::<Vec<_>>(),
            vec!["5r", "6r"]
        );
    }

    #[test]
    fn turn_timeout_with_valid_table_ends_turn_like_check() {
        let rack_a = vec![
            number("10r", TileColor::Red, 10),
            number("11r", TileColor::Red, 11),
            number("12r", TileColor::Red, 12),
        ];
        let pool = vec![number("1b", TileColor::Blue, 1)];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());
        session.round.as_mut().unwrap().pool = pool;

        session
            .apply_move(
                player_a,
                vec![vec!["10r".to_owned(), "11r".to_owned(), "12r".to_owned()]],
                Vec::new(),
            )
            .unwrap();
        session.round.as_mut().unwrap().turn_started_at =
            SystemTime::now() - Duration::from_secs(31);

        // Timeout 0 never expires.
        assert!(!session.maybe_expire_turn(0));
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_a);

        // Timeout 30 expires and checks the valid table (wins round because rack is empty).
        assert!(session.maybe_expire_turn(30));
        assert_eq!(session.round.as_ref().unwrap().winner_id, Some(player_a));
        assert_eq!(session.round.as_ref().unwrap().pool.len(), 1);
        assert_ne!(player_a, player_b);
    }

    #[test]
    fn turn_timeout_with_invalid_table_restores_draws_and_passes() {
        let rack_a = vec![
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        let pool = vec![number("9b", TileColor::Blue, 9)];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());
        session.round.as_mut().unwrap().pool = pool;

        session
            .apply_move(player_a, vec![vec!["5r".to_owned()]], vec!["6r".to_owned()])
            .unwrap();
        session.round.as_mut().unwrap().turn_started_at =
            SystemTime::now() - Duration::from_secs(15);

        assert!(session.maybe_expire_turn(10));
        assert!(session.round.as_ref().unwrap().table.is_empty());
        assert!(session.round.as_ref().unwrap().pool.is_empty());
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert_eq!(session.player(player_a).unwrap().rack.len(), 3);
    }

    #[test]
    fn turn_timeout_with_invalid_table_and_empty_pool_just_passes() {
        let rack_a = vec![
            number("5r", TileColor::Red, 5),
            number("6r", TileColor::Red, 6),
        ];
        let (mut session, player_a, player_b) = test_session(rack_a, Vec::new(), Vec::new());

        session
            .apply_move(player_a, vec![vec!["5r".to_owned()]], vec!["6r".to_owned()])
            .unwrap();
        session.round.as_mut().unwrap().turn_started_at =
            SystemTime::now() - Duration::from_secs(15);

        assert!(session.maybe_expire_turn(10));
        assert!(session.round.as_ref().unwrap().table.is_empty());
        assert_eq!(session.round.as_ref().unwrap().current_player_id, player_b);
        assert_eq!(session.player(player_a).unwrap().rack.len(), 2);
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
                .player(player_a)
                .unwrap()
                .rack
                .iter()
                .map(Tile::id)
                .collect::<Vec<_>>(),
            vec!["5r", "6r"]
        );
        assert!(!session.player(player_a).unwrap().has_initial_meld);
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
        assert_eq!(session.player(player_a).unwrap().rack.len(), 3);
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
        assert_eq!(table.iter().filter(|set| set.len() == 3).count(), 2);
        assert_eq!(table.iter().filter(|set| set.len() == 1).count(), 1);
        assert!(
            table
                .iter()
                .filter(|set| set.len() == 3)
                .all(|set| validate_set(set).is_some())
        );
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
        assert_eq!(session.player(player_a).unwrap().rack.len(), 1);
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
