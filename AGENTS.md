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
subtracts the value of their own remaining tiles.

## Step one scope

Step one ports the **user registration** from the sister project `../lexikonspiel` and
implements the **admin page** only. The gameplay/client interface and the round-master
button are intentionally not part of step one.

Implemented:

- One in-memory game session at a time. Starting a new session from the admin console
  deletes the previous session and all of its data, including players.
- Administrator page at `/admin`, protected by a fixed administrator password
  (`ADMIN_PASSWORD`, with a built-in default). Login creates a server-side session and
  sets an `HttpOnly`, `SameSite=Strict` cookie that is marked `Secure` when served over
  HTTPS. Admin sessions expire after eight hours or when the server restarts.
  Repeated failed logins are rate-limited.
- "Start new session" button, a QR code for the session, and a registration link of the
  shape `[server]/client/register?session=[sessionid]` (also shown as text).
- Player registration page at `/client/register`: the player enters a name; the client
  generates a UUID and sends name, UUID, and session id to the server. The server stores
  the name, UUID, and score in RAM and returns a greeting.
- Admin roster listing every registered player with name, UUID, and score; the roster
  refreshes automatically. The administrator can remove a player after a confirmation
  dialog, which revokes their access and removes their roster entry and score. The
  registration page polls the registration status and shows an explanatory notice when
  the session ends or the player is removed.
- English and German user interfaces with an EN/DE switch in the upper right corner.
  The choice is remembered between visits. New GUI text must be added to both language
  catalogs, and server error messages must not be shown untranslated.

Deliberately left out for now: rounds, tile racks, tile pool, melds, Joker handling,
scoring of the Rummikub game, the client gameplay interface, the scoreboard view, and
the "Round master" button.

## Technical conventions

- The server embeds the SPA assets in the binary; there is no separate static file
  server and no database.
- Only one session exists at a time. `POST /api/admin/session` replaces it.
- Session data is deleted when a new session is started or when the server restarts.
- All administrative API routes (except login and the auth-status check) require a
  valid server-side admin session.
- Server error messages are stable English identifiers; localized text lives in
  `web/i18n.js` so the GUI never displays untranslated server text.
- The UI must remain usable with touch only: no hover-only controls, no drag-only
  interactions, and controls with comfortable touch targets.

## Agent rules

- Read this file before starting any task.
- Keep the code building, formatted (`cargo fmt`), and tested (`cargo test`).
- Commit after a successful build and test. Never push.
