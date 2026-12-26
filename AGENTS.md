# Romme — Architecture, Rules, and Build Notes

This file is the single source of truth for the project. Read it before starting any
task so that the implementation stays consistent. Update it when the architecture,
scope, or rules change.

## Architecture

Romme has a client/server architecture. The server provides a REST interface to the
client. The server does not persist any data. The data required for a session is stored
in the RAM of the server and deleted when a new session is started.

The server is implemented in Rust with the Axum framework to implement the REST
interface. The client is implemented as a Single Page Application (SPA) in HTML and
JavaScript.

### Server

When the server is started it services the code of a Single Page Application and waits
for client requests. All communication between the server and the clients will be via
HTTPS.

### Player and admin GUIs (client)

The client uses the REST interface to access the server. It is implemented in
HTML+JavaScript. It works with desktop browsers and mobile browsers. This explicitly
means that the application is usable purely with touch interfaces.

## Game rules (Rummikub)

### Objective

The goal is to be the first player to empty their rack by forming valid sets of tiles.

### Tiles

- 104 numbered tiles (1–13) in four colors (red, blue, black, and orange), each
  appearing twice.
- 2 Joker tiles (wild tiles).

### Setup

Each player draws 14 tiles and places them on their rack, hidden from other players. The
remaining tiles form the tile pool.

### Groups and runs

- **Group:** A group of three or four tiles of the same number but in different colors
  (no duplicates).
- **Run:** A sequence of three or more consecutive numbers in the same color.

Joker tiles can substitute for any tile in a group or run.

### Initial meld

Each player's first move must include one or more valid groups or runs with a total
value of at least 30 points. The points are calculated as the sum of tile face values,
with Jokers assuming the value of the tile they represent.

Players who cannot make an initial meld draw one tile and forfeit their turn.

### Regular turns

On each turn, a player can place tiles on the table by:

- Making new groups or runs.
- Adding tiles to existing groups or runs.
- Manipulating existing tiles on the table to form new groups or runs. Note that at the
  end of a turn, all tiles on the table must be used in a valid group or run.

If not willing to play a tile (or unable to play a tile), a player can also draw a tile
from the tile pool.

### Winning

The game ends when a player plays all tiles from their rack.

The winner scores the sum of all opponents' tiles left on their racks. Each opponent
subtracts the value of their own remaining tiles. A numbered tile counts its face value;
a Joker left on a rack counts as 30 points.

## Current implementation status

### Step one — user registration and admin console (done)

- One in-memory game session at a time. Starting a new session from the admin console
  deletes the previous session and all of its data, including players.
- Administrator page at `/admin`, protected by a fixed administrator password
  (`ADMIN_PASSWORD`, with a built-in default). Login creates a server-side session and
  sets an `HttpOnly`, `SameSite=Strict` cookie that is marked `Secure` when served over
  HTTPS. Admin sessions expire after eight hours or when the server restarts.
  Repeated failed logins are rate-limited. The admin console and login use the player's
  blue and red palette at the console's existing muted saturation.
- "Start new session" button, a QR code for the session, and a registration link of the
  shape `[server]/player/register?session=[sessionid]` (also shown as text).
- Player registration page at `/player/register`: the player enters a name; the player GUI
  generates a UUID and sends name, UUID, and session id to the server. The server stores
  the name, UUID, and score in RAM and returns a greeting.
- Admin roster listing every registered player with name, UUID, and score; the roster
  refreshes automatically. The administrator can remove a player after a confirmation
  dialog, which revokes their access and removes their roster entry and score. The
  registration page polls its player state and shows an explanatory notice when the
  session ends or the player is removed.
- English and German user interfaces with an EN/DE switch in the upper right corner.
  The choice is remembered between visits. New GUI text must be added to both language
  catalogs, and server error messages must not be shown untranslated.

### Step two — start of a round and game screen (done)

- A round has **2–6 players**. Registration is capped at six players at all times; the
  seventh registration is rejected. Players may join or leave at any time while a seat is
  free. A player who joins during a round receives up to **14 tiles from the current
  pool**, starts at score **0**, and participates in the remaining turns. No player waits
  for the next round.
- Every present player must press **Start round** in their player lobby (welcome page or
  game lobby). The round starts automatically only when every present player has pressed
  it and there are at least two players. Players can leave during the lobby; if the remaining players have
  all pressed Start, the round starts. The admin cannot start the round on their own.
- Before the first round, the server maintains a shuffled **turn order** for the
  session (players registering before round 1 are inserted at random positions) and
  keeps it for the session. The first round starts with the first player
  in that order, and every turn follows the same order. For later rounds the starting
  player advances to the next position in the kept order. Players who join during a
  round are appended to the order; players who leave are removed from it. The server
  shuffles the complete 106-tile set, deals **14 random tiles** to every player, and
  keeps the remaining tiles in the pool.
- Leaving during a round returns that player's rack tiles to the pool and removes them
  from the roster, scores, participant list, and turn order. Table tiles already played
  stay on the table. If the current player leaves, the next player in the turn order
  takes over. If fewer than two players remain, the round is canceled.
- A session expires after **four hours without a player or admin API call**. Player and
  admin API calls count as activity. The next API call after the timeout clears the
  session; the normal session-ended UI is shown. Browser asset requests and Fly health
  checks do not count.
- The player game screen stacks all registered players' avatars directly on top of each
  other at the lower left, with a small vertical gap and the player's own avatar at the
  bottom. For each player, the avatar list starts at the top with the player who has
  the next turn, followed by the remaining players in turn order, so the player whose
  turn comes right before the viewer sits directly above the viewer's own avatar. Each
  player sees only their own rack; other players expose only their name,
  score, and tile count. The player whose turn it is has an enlarged avatar (a player's
  own avatar is enlarged only when it is their turn). When no turn timeout is configured
  (`0`s), that avatar pulsates with constant motion (a smooth breathing scale and
  expanding ring); when a timeout (`1–300`s) is active, it displays a countdown clock
  inside the avatar (white above 10s, red at 10s or less).
- The sort buttons sit at the bottom between the player's own avatar and the rack. The
  rack itself is a compact black two-row tray to the right of the sort buttons and left
  of the check control. Tiles stack compactly from the upper left; the upper row is
  filled completely (seven columns normally) before continuing at the lower left, so the
  deal is 7 + 7. The tray keeps its two-row size when few or no tiles remain. **789**
  sorts it as runs: colours grouped together, numbers ascending within each colour.
  **777** sorts it as groups: numbers grouped together, colours within each number.
  Jokers go last. The chosen order is remembered locally so polling does not reshuffle
  the rack.
- The green check button appears to the right of the rack when it is that player's turn.

### Step three — moving, snapping, and checking (done)

- A player can drag a single tile from the rack to the table, between table tiles, or
  back to their rack. Table tiles form horizontal sets. Dropping on or just beside a
  table tile adds the moved tile to that set and orders the set if it fits (as a run or
  group); otherwise the tile is placed on the table as a single-tile set. Dropping
  farther into empty table space starts a new set. Tiles snap together into sets with a
  small gap; separate sets have a larger gap.
- The player may only take back tiles that were on their rack at the start of the turn.
  Tiles that were already on the table cannot be moved into a rack.
- Inserting a tile into the middle of a run can split that row. The server splits an
  invalid row at valid set boundaries when every resulting part is a valid set with at
  least three tiles; removing a middle tile from a run splits the remainder the same way.
  A row that cannot be split validly is left for the check to reject and restore.
- Table sets are packed into lines. Tiles are kept at the same natural size as the rack
  whenever an arrangement fits. Gaps are tightened and sets are re-packed before any
  shrinking; only when no arrangement fits does the whole table shrink uniformly. The
  table is never re-arranged while a tile is being dragged.
- Existing table sets keep their order and are never re-sorted globally. New sets and
  non-fitting single tiles are appended to the end (right of the lowest row).
  Single-number groups still sort internally by colour **black, red, blue,
  yellow/orange**; runs keep their internal sequence, including a wrong-order run.
  Split sets stay at their original position with a gap at the split point. Rows fill
  from the top left and complete left-to-right before wrapping any overflowing set to
  the left of the row below.
- A run must be displayed in ascending consecutive order. A same-colour run in the wrong
  order is a legal set but is marked in amber on the first check without restoring the
  turn. The server remembers the wrong-order state for the current turn. If the player
  checks again while errors remain, the turn-start state is restored, one pool tile is
  drawn when available, and the turn passes. Correcting the order and checking normally
  ends the turn.
- The green check validates every table set (groups, runs, and Joker substitutions) and,
  if the player has not melded yet, the 30-point initial-meld rule. An unmelded player's
  first meld must be formed from tiles on their own rack; it cannot use tiles that were
  already on the table. When a Joker can represent more than one tile, the validator
  uses a valid interpretation that gives the set its highest value. On an invalid
  attempted play the turn-start table and rack are restored and the wrongly placed tiles
  are briefly highlighted. On success the turn passes to the next player in the
  session's turn order and that player's clock starts.
- If a valid check has **no new tile from the rack on the table**, the turn-start state
  is restored, one tile is drawn from the pool when available, and the turn passes. This
  includes pressing check without moving anything, rearranging the table without adding
  a tile, and attempting to pass before the initial meld. If the pool is empty the turn
  still passes without a draw. A player with an empty rack, a valid table, and a
  completed initial meld wins instead of drawing.
- The green bending-arrow button above the check button restores the table and the
  current player's rack to the turn-start state without drawing a tile or passing the
  turn. It remains usable even when the pool is empty.
- A valid check by a player whose rack is empty ends the round. Each opponent's rack
  value is subtracted from that opponent's score; the winner's score is increased by the
  total of all opponents' racks. Numbered tiles count their face value and a Joker
  counts 30. The result is shown as a round-summary popup above the rack (inside the
  table column), so player cards, rack, sort buttons, pool, draw, and check controls are
  not covered. Player cards display the updated scores.
- The administrator can configure a per-turn timeout from `0` to `300` seconds
  (default `0`, no timeout) via `PUT /api/admin/settings`. When the remaining time hits
  `0`, a valid table ends the turn as if Check was pressed; otherwise the turn-start
  state is restored, one tile is drawn from the pool if available, and the turn passes.
  The random turn order and next-round starter position are retained for subsequent
  rounds.

### Step four — session lifetime and dynamic participation (done)

- A session expires after four hours without an admin or player API call. Session
  activity is refreshed by the APIs; static assets and the `/admin` health check do not
  count.
- Every present player sees **Start round** in their player lobby, including the game
  lobby whenever no round is active. Readiness is recorded server-side; the round starts
  automatically when all present players are ready. The admin console shows who is ready and cannot start the round itself.
- Players can join or leave while a seat is free. A mid-round joiner draws up to 14
  tiles from the current pool and starts at score 0. A leaving player's rack tiles return
  to the pool; table tiles and the player's scores/registration are handled as described
  above.
- The player GUI has **Leave session** on both the welcome page and the game screen.
- The public API and UI use **player** terminology. **Client** is reserved for the
  technical SPA/client-server sense, including the player and admin GUIs together.

### Step five — subsequent rounds (done)

- When a round ends, the result dialog shows **Start next round** for every present
  player. Pressing it records acceptance; the button then shows a waiting state.
- At least two players must accept. The next round starts immediately when every present
  player has accepted, or after a 30-second window with the accepting players once the
  second player has accepted. The countdown starts with the second acceptance. If fewer
  than two players accept, the result dialog remains open.
- Players who did not accept are excluded from that round but remain in the session with
  their scores. Their game view shows **Join round**. Joining later draws up to 14 tiles
  from the current pool and keeps their existing score.
- A subsequent round increments the round number, keeps scores and the session turn
  order, and advances the starter to the next accepting participant. A next round needs
  at least two accepting players; skipped players can fill the remaining seats up to
  six later.
- The server exposes `POST /api/player/next-round` and `POST /api/player/join`. Player
  state includes `round.isParticipant` and `nextRound` with acceptance count,
  player count, and seconds remaining. Deadline expiry is checked lazily on player
  state and admin session requests, like the session idle timeout. The timer starts when
  the second acceptance is recorded.

## Player interface — target behaviour

The following describes the finished player interface so later steps stay consistent.

- All registered players are shown on the left, with the player's own avatar at the
  bottom.
- The remaining tiles of the current player are in a compact black two-row rack at the
  bottom, between the sort buttons and the check control. The **789** (runs by colour)
  and **777** (groups by number) buttons sit between the player's own avatar and the
  rack.
- When it is a player's turn, the player can move a tile from their personal rack to the
  table or reorder the tiles on the table. The player is free to move all tiles during
  their turn.
- A player's turn is indicated by an enlarged avatar (a player's own avatar is enlarged
  only when it is their turn) that pulsates with constant motion when no timeout is set
  (`0`s), or displays a countdown clock inside the avatar when a timeout (`1–300`s) is
  active (white above 10s, red at 10s or less).
- When it is a player's turn, the button to the right of the rack shows a green check
  sign. The player presses it when they are done moving tiles in the current turn.
- When the check button is pressed and the state on the table is not compliant with the
  rules, the initial state at the start of the player's turn is restored. The wrongly
  placed tiles are briefly highlighted before the restore.
- A green bending-arrow button above the check button restores the table and rack to
  the turn-start state without drawing a tile or passing the turn.
- Table tiles are snap-connected into horizontal sets, kept at rack size whenever they
  fit, and only shrink when the table is too crowded for any arrangement. Sets keep their
  existing order (new sets append to the end, split sets stay in place); groups still
  sort internally black-red-blue-yellow. Rows pack from the top left, wrapping an
  overflowing set to the left of the row below.
- A table row can be split by inserting a tile in the middle or removing a middle tile,
  provided every resulting set is valid and has at least three tiles.
- When the round ends, a round-summary popup above the rack shows the winner, the
  winner's gain, and every player's final score without covering the surrounding
  controls. It also shows **Start next round**, the acceptance count, and the 30-second
  countdown once two players have accepted. Player cards also show the current score.
  Turn feedback from checks and draws briefly appears above the rack. A wrong-order run
  is outlined in amber until corrected. When a new turn starts, only the player whose turn it is
  sees every table tile pulse with a white border for one second; the other players see
  the normal board.
- A player excluded from a running next round sees a **Join round** overlay and can draw
  up to 14 tiles from the current pool when joining.

## Technical conventions

- The server embeds the SPA assets in the binary; there is no separate static file
  server and no database.
- Only one session exists at a time. `POST /api/admin/session` replaces it.
- Every present player calls `POST /api/player/start`. The last required call deals the
  tiles and starts round one automatically; there is no admin Start-round endpoint.
  `GET /api/player/state` returns a player's private game view.
- `POST /api/player/leave` removes the player and returns their rack tiles to the pool.
  A player who joins mid-round calls the normal registration endpoint and draws from the
  current pool.
- `POST /api/player/next-round` records next-round acceptance. At least two acceptances
  are required; the 30-second window starts with the second. The server starts when every
  player accepts or when that window has elapsed, using the accepting players.
  `POST /api/player/join` lets an excluded player join the active round later.
- A next round uses only accepting players, with at least two acceptances required;
  non-participants keep their session slot and scores and may join later. Both the first
  and subsequent rounds cap participation at six players.
- All player/admin API calls refresh the four-hour idle timer. The session is cleared
  lazily on the first API call after the timeout.
- `POST /api/player/move` replaces the table and current player's rack with a new
  partition of the turn's tiles; `POST /api/player/check` validates, restores, and/or
  passes the turn; `POST /api/player/restore` restores the table and current player's
  rack to the turn-start state without drawing or passing; `POST /api/player/draw`
  restores, draws one pool tile, and passes the turn. Check responses use `wrongOrder` for the first out-of-order check and
  `wrongOrderPenalty` when the second check still has errors; player state exposes
  `wrongOrderTileIds` while the special situation is active.
- A wrong-order run remains a valid scoring set. The first check does not restore it;
  the second check with errors restores, draws one tile when possible, and passes.
- Session data is deleted when a new session is started or when the server restarts.
- All administrative API routes (except login and the auth-status check) require a
  valid server-side admin session.
- Server error messages are stable English identifiers; localized text lives in
  `web/i18n.js` so the GUI never displays untranslated server text.
- The UI must remain usable with touch only: no hover-only controls, drag interactions
  must work with touch, and controls must have comfortable touch targets.
- Player registration is **tab-scoped** (`sessionStorage`) so several players can be
  tested in one browser instance. Each new tab using the invite link becomes a separate
  player. The language choice remains in `localStorage`; the rack order is stored per
  session and player. The first tab that opens an older `localStorage` registration
  claims it and moves it into that tab. Duplicating a registered tab copies its
  session and therefore represents the same player, so use a fresh tab per player.

## Agent rules

- Read this file before starting any task.
- Keep the code building, formatted (`cargo fmt`), and tested (`cargo test`).
- Commit after a successful build and test. Never push.
