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

### Client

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
  Repeated failed logins are rate-limited. The admin console and login use the client's
  blue and red palette at the console's existing muted saturation.
- "Start new session" button, a QR code for the session, and a registration link of the
  shape `[server]/client/register?session=[sessionid]` (also shown as text).
- Player registration page at `/client/register`: the player enters a name; the client
  generates a UUID and sends name, UUID, and session id to the server. The server stores
  the name, UUID, and score in RAM and returns a greeting.
- Admin roster listing every registered player with name, UUID, and score; the roster
  refreshes automatically. The administrator can remove a player after a confirmation
  dialog, which revokes their access and removes their roster entry and score. The
  registration page polls its client state and shows an explanatory notice when the
  session ends or the player is removed.
- English and German user interfaces with an EN/DE switch in the upper right corner.
  The choice is remembered between visits. New GUI text must be added to both language
  catalogs, and server error messages must not be shown untranslated.

### Step two — start of a round and game screen (done)

- A round has **2–4 players**. Before a round starts, registration is capped at four
  players; the fifth registration is rejected. After a round starts, further players may
  register but **wait for the next round**: they receive no tiles and see a waiting
  screen.
- Before the first round, the server shuffles **all participating players** into a
  turn order and keeps it for the session. The first round starts with the first player
  in that order, and every turn follows the same order. For later rounds the starting
  player advances to the next position in the kept order. Late registrants are appended
  to the order; removed players are removed from it. The server shuffles the complete
  106-tile set, deals **14 random tiles** to every player, and keeps the remaining tiles
  in the pool.
- The client game screen stacks all registered players' avatars directly on top of each
  other at the lower left, with a small vertical gap and the client's own player at the
  bottom. Each player sees only their own rack; other players expose only their name,
  score, and tile count. The player whose turn it is has a clock in the centre of their
  avatar. There are no time limits, so the clock counts seconds upward.
- The sort buttons sit at the bottom between the client's own avatar and the rack. The
  rack itself is a compact black two-row tray to the right of the sort buttons and left
  of the check control. Tiles stack compactly from the upper left; the upper row is
  filled completely (seven columns normally) before continuing at the lower left, so the
  deal is 7 + 7. The tray keeps its two-row size when few or no tiles remain. **789**
  sorts it as runs: colours grouped together, numbers ascending within each colour.
  **777** sorts it as groups: numbers grouped together, colours within each number.
  Jokers go last. The chosen order is remembered locally so polling does not reshuffle
  the rack.
- The green check button appears to the right of the rack when it is that player's turn.

### Step three — moving, snapping, and checking (this step)

- A player can drag a single tile from the rack to the table, between table tiles, or
  back to their rack. Table tiles form horizontal sets. Dropping on or just beside a
  table tile inserts the tile beside it (left/right by pointer position); dropping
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
- The **+** button above the check button draws exactly one random tile from the pool
  into the current player's rack and then passes the turn. Before drawing, the table and
  rack are restored to the turn-start state, so drawing also works without placing a
  tile, after a failed check, and after any rearrangements. Drawing is disabled when the
  pool is empty.
- A valid check by a player whose rack is empty ends the round. Each opponent's rack
  value is subtracted from that opponent's score; the winner's score is increased by the
  total of all opponents' racks. Numbered tiles count their face value and a Joker
  counts 30. The result is shown as a round-summary popup above the rack (inside the
  table column), so player cards, rack, sort buttons, pool, draw, and check controls are
  not covered. Player cards display the updated scores.
- Deliberately not implemented yet: time limits and the admin flow for starting
  subsequent rounds. The random turn order and next-round starter position are already
  retained for when that flow is added.

## Client interface — target behaviour

The following describes the finished client interface so later steps stay consistent.

- All registered players are shown on the left, with the client's own player at the
  bottom.
- The remaining tiles of the current player are in a compact black two-row rack at the
  bottom, between the sort buttons and the check control. The **789** (runs by colour)
  and **777** (groups by number) buttons sit between the player's own avatar and the
  rack.
- When it is a player's turn, the player can move a tile from their personal rack to the
  table or reorder the tiles on the table. The player is free to move all tiles during
  their turn.
- A player's turn is indicated by a running clock in the centre of their avatar. There
  are no time limits; the clock counts seconds upward.
- When it is a player's turn, the button to the right of the rack shows a green check
  sign. The player presses it when they are done moving tiles in the current turn.
- When the check button is pressed and the state on the table is not compliant with the
  rules, the initial state at the start of the player's turn is restored. The wrongly
  placed tiles are briefly highlighted before the restore.
- A **+** button above the check button draws one tile from the pool, restores the
  turn-start state, and passes the turn. It is usable without playing a tile and after a
  failed check.
- Table tiles are snap-connected into horizontal sets, kept at rack size whenever they
  fit, and only shrink when the table is too crowded for any arrangement.
- A table row can be split by inserting a tile in the middle or removing a middle tile,
  provided every resulting set is valid and has at least three tiles.
- When the round ends, a round-summary popup above the rack shows the winner, the
  winner's gain, and every player's final score without covering the surrounding
  controls. Player cards also show the current score.

## Technical conventions

- The server embeds the SPA assets in the binary; there is no separate static file
  server and no database.
- Only one session exists at a time. `POST /api/admin/session` replaces it.
- `POST /api/admin/session/round` deals the tiles and starts round one;
  `GET /api/client/state` returns a client's private game view.
- `POST /api/client/move` replaces the table and current player's rack with a new
  partition of the turn's tiles; `POST /api/client/check` validates, restores, and/or
  passes the turn; `POST /api/client/draw` restores, draws one pool tile, and passes the
  turn.
- Session data is deleted when a new session is started or when the server restarts.
- All administrative API routes (except login and the auth-status check) require a
  valid server-side admin session.
- Server error messages are stable English identifiers; localized text lives in
  `web/i18n.js` so the GUI never displays untranslated server text.
- The UI must remain usable with touch only: no hover-only controls, drag interactions
  must work with touch, and controls must have comfortable touch targets.
- Player registration is **tab-scoped** (`sessionStorage`) so several players can be
  tested in one browser instance. Each new tab using the invite link becomes a separate
  client. The language choice remains in `localStorage`; the rack order is stored per
  session and client. The first tab that opens an older `localStorage` registration
  claims it and moves it into that tab. Duplicating a registered tab copies its
  session and therefore represents the same player, so use a fresh tab per player.

## Agent rules

- Read this file before starting any task.
- Keep the code building, formatted (`cargo fmt`), and tested (`cargo test`).
- Commit after a successful build and test. Never push.
