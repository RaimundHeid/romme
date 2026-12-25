# Romme

Romme is a live, in-memory server for playing Rummikub-style rounds with a room full of
players. The host console, player registration, round start, the game screen, tile
moving, meld validation, turn passing, drawing, round-end scoring, and starting
subsequent rounds are implemented.

The host opens `/admin`, starts a session, and shares a QR code. Players scan it, enter
their name, and appear on the host's roster. Once two to seven players are present, every
player presses **Start round** in their player lobby; when all present players have
pressed it, every player receives 14 hidden tiles and a random player takes the first turn. Players then see the
dark game table with the roster on the left, their own rack at the bottom, a running turn
clock, and the sort controls. Players can join during a round and draw their tiles from
the current pool, and can leave at any time; a leaving player's rack tiles return to the
pool. There is exactly one session at a time; starting a new session deletes the previous
one and all of its players. A session expires after four hours without a player or admin
API call. The complete interface is available in English and German.

The server is written in Rust with [Axum](https://github.com/tokio-rs/axum). The client
is a vanilla HTML/JavaScript single-page app served by the same process. No database,
accounts, or external services are required.

The product architecture and the full Rummikub rules are recorded in [AGENTS.md](AGENTS.md).

## Run it

```bash
cargo run
```

Then open <http://localhost:3000/admin>. The built-in administrator password is
`Pb96wMZj`; override it with `ADMIN_PASSWORD` for anything other than local development.

Configuration:

| Variable          | Default          | Purpose                                                                 |
| ----------------- | ---------------- | ----------------------------------------------------------------------- |
| `PORT`            | `3000`           | Port to bind when `BIND_ADDR` is not set.                                |
| `BIND_ADDR`       | `0.0.0.0:$PORT`  | Full socket address to bind.                                            |
| `PUBLIC_BASE_URL` | request origin   | Public URL used in QR codes and registration links, e.g. `https://play.example.com`. |
| `ADMIN_PASSWORD`  | built-in fixed password | Administrator password. Set this as a Fly secret in production. |
| `RUST_LOG`        | `romme=info,tower_http=info` | Logging filter.                                          |

Build a release binary with `cargo build --release`; the SPA assets are embedded in the
binary.

## How a session works

1. The host opens `/admin`, logs in, and presses **Start new session**. If a session is
   already running, the console asks for confirmation because starting a new one deletes
   the previous session.
2. The session UUID is created in memory. The console shows the session's QR code and a
   link of the form `https://[server]/player/register?session=[session-id]`.
3. A player opens the link, enters their name, and the player GUI generates a UUID for
   the device. The server stores the name, UUID, and score for that session and returns a
   greeting and registration confirmation. Every new player starts with a score of 0.
4. The admin roster refreshes automatically and shows every registered player and
   whether that player is ready. The host can remove a player after a confirmation
   dialog; removal deletes the player's roster entry, score, and access. The player has
   to scan the current QR code to rejoin.
5. Once two to seven players are present, each player presses **Start round** in their
   player lobby (welcome page or game lobby). The round starts automatically only after every present player has
   pressed it. If a player leaves before the start, the remaining players can start once
   all of them are ready. The server shuffles all participating players into a turn order
   and keeps it for the session. The first round starts with the first player in that
   order, and turns follow the same order; the next round's starter advances to the next
   position. The server also shuffles the complete 106-tile set (104 numbered tiles and
   2 Jokers), deals 14 tiles to each player, and keeps the rest in the pool.
6. Each player moves to `/player/game`, where all player avatars are stacked directly on
   top of each other at the lower left, with the player's own avatar at the bottom. The
   current turn is marked by a clock counting seconds upward in the centre of that
   player's avatar; there is no time limit. The sort buttons sit between the player's own
   avatar and the rack. The 14 tiles sit in a compact black two-row rack to the right of
   the sort buttons and left of the check control. Tiles fill the upper row completely
   (seven normally) before continuing at the lower left, so the deal is 7 + 7. The tray
   keeps its two-row size even when few tiles remain. **789** sorts runs by colour and
   **777** sorts groups by number; the chosen order is remembered locally. When a new
   turn starts, the player whose turn it is sees every table tile pulse with a white
   border for one second; other players see the normal board.
7. Players drag single tiles between their rack and the table. Tiles snap into
   horizontal sets when dropped on or just beside another table tile, with a small snap
   radius; empty table space farther away starts a new set. Inserting a tile in the middle
   of a run can split the row into two valid sets when both parts have at least three
   tiles; removing a middle tile splits the remainder similarly. Sets are re-packed into
   lines and only shrink when they cannot fit at rack size. The table is not re-arranged
   during a drag. After a move, single-number groups are ordered internally as
   black-red-blue-yellow, and all sets are ordered by their lowest number. The table fills
   from the top left, completing each row before the next.
8. The green check button validates every table set (groups, runs, Jokers) and the
   30-point initial meld. A run in the wrong order is marked in amber without restoring
   the turn and is remembered as the special “wrong order on checkout” situation. If the
   player checks again while the table still has errors, the turn-start state is restored,
   one tile is drawn from the pool when available, and the turn passes. After correcting
   the order, a normal check ends the turn. A player's first meld must be built from their own rack tiles
   and cannot use tiles already on the table. Invalid turns restore the turn-start table
   and rack and briefly highlight the wrong tiles. A valid turn passes to the next
   player and starts their clock. If no new tile from the rack reached the table, the
   turn-start state is restored, one pool tile is drawn when available, and the turn
   passes; the pool being empty only skips the draw.
9. The **+** button above the check button restores the turn-start state, draws one random
   pool tile into the player's rack, and passes the turn. It works without playing a tile
   and after a failed check. The button is disabled when the pool is empty.
10. When a valid check leaves a player with no tiles, the round ends. Every opponent's
    rack value is subtracted from that opponent's score, and the winner receives the sum
    of all opponents' racks. A Joker left on a rack counts 30 points. A round-summary
    popup above the rack shows the winner and final scores without covering the player
    cards, rack, sort buttons, pool, draw, or check controls. Player cards also show the
    scores.
11. Registration is capped at seven players at all times. A player can join during a
    running round while a seat is free; the server deals that player up to 14 tiles from
    the current pool, starts them at score 0, and includes them in the remaining turns.
    Players can leave at any time from their welcome page or the game screen. Leaving
    returns the player's rack tiles to the pool, removes their roster entry and score, and
    passes the turn on if they were the current player.
12. When a round ends, the result dialog shows **Start next round**. Every present player
    can accept, but at least two acceptances are required. Once the second player accepts,
    the 30-second window for the remaining players begins. The next round starts
    immediately when all present players have accepted, or with the accepting players when
    that window ends. Players who did not accept are not participants, but stay in the
    session and can join the running round later; they then draw up to 14 tiles from the
    current pool and keep their existing score. If fewer than two players accept, the
    result dialog remains open.
13. A subsequent round keeps the session scores and turn order, increments the round
    number, and advances the starting player to the next accepting participant in the kept
    turn order. Skipped players can join the running round later up to the seven-player
    session cap.
14. Session data is held only in RAM. Restarting the server clears the session. A session
    with no player or admin API activity for four hours expires; the next API call clears
    it and the player or admin sees the normal session-ended state. Starting a new session
    also deletes the previous session and every registration belonging to it, so old QR
    codes and links stop working.

## Local multi-player testing

Player registration is stored per browser **tab**, so several players can run in one
Chrome instance without overwriting each other. Open `/admin` in one tab, start a
session, and open the registration link in a *fresh* tab for each player. Every tab
generates its own player UUID and keeps its registration across reloads in that tab.

The language choice is shared across the browser profile. Rack order is stored per
session and player, so sorting one player's rack never affects another player's. Use
"Open link in new tab" rather than duplicating an already registered tab: Chrome copies
a duplicated tab's session storage, which would make it the same player.

Closing a player's tab ends that tab's local registration; re-open the invite link to
check in again. The admin can remove the abandoned roster entry.

## Languages

The interface is fully available in English and German. Admin and player pages show an
**EN/DE** switch in the upper right corner; the selected language is stored in
`localStorage` and survives reloads. On a first visit the app follows the browser
language (`de*` → German, otherwise English).

All UI strings live in the embedded [web/i18n.js](web/i18n.js) catalog. API field names
remain language-neutral; server error messages are mapped to localized UI messages
rather than displayed verbatim.

## Deploy to Fly.io

The repository includes a multi-stage [Dockerfile](Dockerfile) and a [fly.toml](fly.toml)
for an app named `romme` in Frankfurt (`fra`). The configuration runs exactly one
always-on machine, forces HTTPS, and health-checks `/admin`.

```bash
fly auth login
fly launch --no-deploy                       # adjust the app name if needed
fly secrets set ADMIN_PASSWORD='<administrator-password>' --app romme
fly deploy --remote-only --ha=false --app romme
```

The deployed console is at <https://romme.fly.dev/admin>. Session data is in memory, so
keep the deployment at one machine and avoid restarts during a live game.

## Admin access

The admin console and every `/api/admin/*` endpoint are password-protected. The login
creates a server-side admin session and sets a `romme_admin` cookie with `HttpOnly` and
`SameSite=Strict`; the cookie is marked `Secure` when the public URL is HTTPS. Sessions
expire after eight hours or when the server restarts.

Set `ADMIN_PASSWORD` to override the built-in fixed password, especially for a public
deployment. Five failed attempts from the same forwarded IP within fifteen
minutes are rejected with HTTP `429` until the window expires. The login screen and its
errors are available in English and German.

## HTTPS

The architecture calls for HTTPS in deployed environments. The app is designed to sit
behind an HTTPS reverse proxy (Caddy, nginx, a cloud load balancer, etc.) that
terminates TLS. Set `PUBLIC_BASE_URL` to the public `https://` origin so QR codes
contain HTTPS links, and make sure the proxy forwards the `Host` header or
`X-Forwarded-Host` / `X-Forwarded-Proto` headers.

Local development runs over plain HTTP because browsers cannot obtain a trusted
certificate for `localhost` by default. Do not expose the plain HTTP listener directly
to an untrusted network.

## REST API

| Method | Path | Description |
| ------ | ---- | ----------- |
| `POST` | `/api/admin/login` | Exchange the administrator password for an admin session cookie. |
| `GET` | `/api/admin/auth` | Report whether the current request has a valid admin session. |
| `GET` | `/api/admin/session` | The active session with its creation timestamp and players, or `null`. Requires admin auth. |
| `POST` | `/api/admin/session` | Start a new session, deleting the previous one. Requires admin auth. |
| `GET` | `/api/admin/session/qr.svg` | SVG QR code for the active session's registration URL. Requires admin auth. |
| `DELETE` | `/api/admin/session/players/<uuid>` | Remove a player from the active session. Requires admin auth. |
| `GET` | `/api/player/register/session/<uuid>` | Validate that a registration session is still active. Pass `?playerId=<uuid>` to also verify that the player is still registered. |
| `POST` | `/api/player/register` | Register a player with `{ "sessionId", "playerId", "name" }`. |
| `POST` | `/api/player/start` | Record a player's Start-round vote; starts the round automatically when every present player has voted. |
| `POST` | `/api/player/next-round` | Accept the invitation to start the next round. Requires at least two acceptances; the 30-second window starts with the second acceptance. Starts immediately when every present player has accepted, or with the accepting players when the window ends. |
| `POST` | `/api/player/join` | Let a player who skipped the next round join the running round and draw from the pool. |
| `POST` | `/api/player/leave` | Remove a player from the session and return their rack tiles to the pool. |
| `GET` | `/api/player/state?sessionId=<uuid>&playerId=<uuid>` | Game state for one player: roster, turn clock, pool count, table, readiness, and that player's private rack. |
| `POST` | `/api/player/move` | Replace the table and current player's rack with a new partition of the turn's tiles. |
| `POST` | `/api/player/check` | Validate the table and initial meld. A wrong-order run is returned as `wrongOrder` and marked; a second check with errors restores, draws, and passes. Other failures restore the turn-start state. |
| `POST` | `/api/player/draw` | Restore the turn-start state, draw one pool tile into the current player's rack, and pass the turn. |

`POST /api/player/register` returns `201 Created` with the stored player's name, UUID,
score, greeting, and confirmation message. Sessions carry a `createdAt` timestamp. Starting a
new session returns `terminatedSessionId` for the previous session, if there was one.
Stale sessions return `409 Conflict`; invalid payloads return `400 Bad Request`; missing
or expired admin authentication returns `401 Unauthorized`. A registration check for a
session that has ended returns `404` with code `sessionEnded`; a check for a removed
player returns `404` with code `playerRemoved`. An eighth registration returns `409` with
code `sessionFull`, before or during a round. A player who joins during a round is dealt
from the current pool and starts at score 0.

`GET /api/player/state` is the game view for one player. It returns every player's name,
score, tile count, and readiness, the requesting player's own rack, whether that player is
participating in the current round, and the next-round acceptance/countdown state when a
round has ended. The round carries the current player, the turn start time and elapsed seconds,
the pool size, the table sets, the tiles that can be taken back this turn, and whether
the first 30-point meld is still required.

`POST /api/player/move` accepts the full desired table (as an array of tile-ID arrays)
and rack. The server verifies that the request is a partition of the turn's tiles, that
only tiles from this turn's starting rack are returned to the rack, and that the caller
is the current player. An invalid table row is automatically split at valid set
boundaries when every resulting part has at least three tiles. `POST /api/player/check` validates all sets, including Jokers,
and the initial 30-point meld. A valid run that is out of order is marked and retained for
correction; a second check with unresolved errors applies the restore-and-draw penalty. Invalid turns are restored and the response identifies
the tiles to highlight; valid turns advance to the next player. `POST /api/player/draw`
restores the turn-start table and rack, appends one tile from the pool to the current
player's rack, and advances the turn; an empty pool returns `409` with code
`poolEmpty`. A valid check by a player with an empty rack ends the round and applies
scoring: each opponent loses the value of their remaining rack, and the winner gains the
sum of all opponents' racks. A Joker left on a rack counts 30 points. A check with no new
rack tile on the table restores the turn-start state, draws one tile when the pool is
not empty, and passes; the response includes `noPlay` and `drawnTile`. The session keeps
the randomized player order; the next round's starting player is the next position in
that order.

## Tests

```bash
cargo test
```

The integration tests exercise administrator authentication (including cookie
attributes and rate limiting), session creation and replacement, registration,
duplicate and stale registration rejection, the seven-player lobby cap, round start,
the 14-tile deal and unique tile distribution, private rack visibility, random starting
player, mid-round joiners, turn data, moves and turn partitions, invalid-check restoration,
meld and Joker validation (including Joker runs and mixed colours), wrong-order run
marking and the second-check penalty, randomized
turn order and next-round starter rotation, automatic splitting of runs at valid
boundaries, turn passing, no-play checks that draw from the pool, drawing (including
without a move, after a failed check, and from an empty pool), round-end scoring
including Joker values, all-present Start-round readiness, two-player next-round
acceptance and the 30-second timeout after the second acceptance, skipped-player late
joining, mid-round joining from the pool, leaving
a running round and returning rack tiles, the four-hour idle timeout, removal during a
round, round cancellation, QR generation, and SPA asset delivery including the
English/German translation catalog.

## Project layout

```
AGENTS.md            Architecture, Rummikub rules, scope, and agent rules
Dockerfile           Multi-stage production image
fly.toml             Fly.io app configuration (single machine, Frankfurt)
src/lib.rs           Axum app, in-memory session state, REST handlers, security headers
src/main.rs          Server bootstrap and graceful shutdown
web/index.html       SPA shell
web/app.js           SPA router, admin console, player registration, and game screen
web/i18n.js          English and German UI translations
web/styles.css       Responsive design for desktop and mobile
tests/api.rs         HTTP integration tests
```
