# Romme

Romme is a live, in-memory server for playing Rummikub-style rounds with a room full of
players. This repository is at **step one**: the host console and the player
registration are implemented. The gameplay client and the round-master flow come later.

The host opens `/admin`, starts a session, and shares a QR code. Players scan it, enter
their name, and appear on the host's roster with a server-assigned score. There is
exactly one session at a time; starting a new session deletes the previous one and all
of its players. The complete interface is available in English and German.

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
   link of the form `https://[server]/client/register?session=[session-id]`.
3. A player opens the link, enters their name, and the client generates a UUID for the
   device. The server stores the name, UUID, and score for that session and returns a
   greeting and registration confirmation.
4. The admin roster refreshes automatically and shows every registered player. The host
   can remove a player after a confirmation dialog; removal deletes the player's roster
   entry, score, and access. The player has to scan the current QR code to rejoin.
5. Session data is held only in RAM. Restarting the server clears the session. Starting
   a new session also deletes the previous session and every registration belonging to
   it, so old QR codes and links stop working.

## Languages

The interface is fully available in English and German. Admin and client pages show an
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
deployment. Five failed attempts from the same forwarded client IP within fifteen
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
| `GET` | `/api/admin/session` | The active session with its creation timestamp and clients, or `null`. Requires admin auth. |
| `POST` | `/api/admin/session` | Start a new session, deleting the previous one. Requires admin auth. |
| `GET` | `/api/admin/session/qr.svg` | SVG QR code for the active session's registration URL. Requires admin auth. |
| `DELETE` | `/api/admin/session/clients/<uuid>` | Remove a client from the active session. Requires admin auth. |
| `GET` | `/api/register/session/<uuid>` | Validate that a registration session is still active. Pass `?clientId=<uuid>` to also verify that the device is still registered. |
| `POST` | `/api/register` | Register a client with `{ "sessionId", "clientId", "name" }`. |

`POST /api/register` returns `201 Created` with the stored client's name, UUID, score,
greeting, and confirmation message. Sessions carry a `createdAt` timestamp. Starting a
new session returns `terminatedSessionId` for the previous session, if there was one.
Stale sessions return `409 Conflict`; invalid payloads return `400 Bad Request`; missing
or expired admin authentication returns `401 Unauthorized`. A registration check for a
session that has ended returns `404` with code `sessionEnded`; a check for a removed
device returns `404` with code `clientRemoved`. The registration page polls this check
and switches to an explanatory notice when the session ends or the player is removed.

## Tests

```bash
cargo test
```

The integration tests exercise administrator authentication (including cookie
attributes and rate limiting), session creation and replacement, registration,
duplicate and stale registration rejection, roster data, removal, session validation,
QR generation, and SPA asset delivery including the English/German translation catalog.

## Project layout

```
AGENTS.md            Architecture, Rummikub rules, scope, and agent rules
Dockerfile           Multi-stage production image
fly.toml             Fly.io app configuration (single machine, Frankfurt)
src/lib.rs           Axum app, in-memory session state, REST handlers, security headers
src/main.rs          Server bootstrap and graceful shutdown
web/index.html       SPA shell
web/app.js           Client-side router, admin console, and registration view
web/i18n.js          English and German UI translations
web/styles.css       Responsive design for desktop and mobile
tests/api.rs         HTTP integration tests
```
