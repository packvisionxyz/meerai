# Desktop Launcher, Daemon, and Remote Access

Specifies the headless `meerai daemon` lifecycle, HTTP/SSE API contract, authenticated single-operator remote URL access (Cloudflare Tunnel / Access / reverse proxy), the standalone two-mode Flutter desktop app (`meerai-desktop`), and the archived React/Wasm browser client record. The daemon serves HTTP/SSE APIs only (no web UI).

| | |
| --- | --- |
| **Status** | Implemented: headless `meerai daemon`, remote access hardening (Bearer + opt-in CORS), Flutter desktop app (`meerai-desktop` Agent & Hub) with native Rust FFI bridge (`meerai-desktop/rust`), `cloudflared` plugin, installers, and `deploy/` templates. Legacy web SPA archived (no longer served). |
| **Audience** | Maintainers of `meerai-daemon` / `meerai-engine` / `meerai-cli`, desktop shell contributors, API consumers, security reviewers |
| **Scope** | `crates/meerai-daemon`, `crates/meerai-protocol`, `crates/meerai-host`, `crates/meerai-common`, `meerai-cli`, `meerai-desktop`, `deploy/`, `docs/architecture.md`, `docs/threat-model.md` |
| **Related** | [design-tokens.md](design-tokens.md) · [architecture.md](architecture.md) · [hub.md](hub.md) · [harness-spec.md](harness-spec.md) · [tui-design.md](tui-design.md) · [threat-model.md](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Single-operator desktop and remote access lets an operator run Meerai without a terminal via the Flutter desktop shell/tray app and expose Agent/Hub remotely over authenticated HTTPS (Cloudflare Tunnel/Access or VPS reverse proxy). The native process keeps credentials, tool execution, and live state; clients render projections of the same authoritative session log. Multi-user and multi-tenant hosting remain explicit non-goals.

## 2. Implemented (Phases 1–3, core Phase 4)

Verified against the repository tree on 2026-12-07:

- **Host server config (`server.yml`):** `crates/meerai-common/src/server_config.rs` defines `ServerConfig`, `ExposureMode` (`LocalOnly`, `LocalTunnel`, `RemoteServer`), `ServerAuthMode`, `QuitBehavior` (`StopServer`, `DetachServer`), `PublicOrigin`, `CloudflareAccessConfig`, `load_server_config`, and `save_server_config` (`0o600` on Unix). Precedence in `meerai-cli/src/web_cmd.rs`: `CLI > env > server.yml > defaults`.
- **Daemon & keychain CLI:** `meerai daemon [start | status | stop | config]` and `meerai daemon secret [status | generate | set --stdin | get | clear] [--slot serve|api_token|remote_api_token|cloudflared_token]` (`NativeKeychainBackend`). Handles `SIGINT` and Unix `SIGTERM` / Windows graceful-then-`taskkill /F /T`. Single-instance lock status via `read_lock_status` (`crates/meerai-daemon/src/lock.rs`).
- **Origin-aware `Host`, CSRF, and opt-in CORS:** `crates/meerai-daemon/src/auth.rs` (`OriginPolicy`, `ValidatedOrigin`, `validate_host_with_policy`, `validate_state_changing_for_policy`, `match_cors_origin`) allows loopback + explicit `https://` `public_origins`, rejecting HTTP downgrades and untrusted origins. `cors_allowed_origins` defaults to empty (zero CORS headers, `405` on `OPTIONS`), allows exact `https://` origins only (never `*`), and does not relax `Host` checks.
- **Fail-closed auth, Bearer, cookies, and bootstrap tokens:** `validate_serve_config` (`crates/meerai-daemon/src/server.rs`) refuses `ServeAuth::None` (without Bearer token or Cloudflare Access), `DEFAULT_SERVE_SECRET` (`12345678`), non-https public/CORS origins, and non-loopback binds under `LocalOnly`/`LocalTunnel` before binding. `BearerToken` (`api_token` slot / `MEERAI_API_TOKEN`) keeps only a SHA-256 hash in memory with constant-time compare and isolated `bearer_backoff`. `SessionCookieStore` and `BootstrapTokenStore` back `/api/auth/login`, `/api/auth/logout`, `/api/auth/status`, loopback-only `POST /api/auth/bootstrap`, and single-use `GET /api/auth/bootstrap`.
- **Cloudflare Access JWT verification:** `crates/meerai-daemon/src/cloudflare_access.rs` (`CloudflareAccessVerifier`) verifies `Cf-Access-Jwt-Assertion` / `CF_Authorization` RS256 JWTs against JWKS (`iss`, `aud`, `exp`, optional `allowed_emails`), caches keys in memory, fails closed (`503`) if JWKS is unreachable, and isolates `cf_backoff` from `basic_backoff` and `bearer_backoff`.
- **Health, status, and webhook bypass:** `GET /api/health` is unauthenticated liveness; `GET /api/daemon/status` reports runtime dirs and vault modes under operator auth; `POST /api/hub/hooks/{id}` authenticates by per-trigger secret.
- **Flutter Desktop (`meerai-desktop/`):** isolated from Cargo workspace; monochrome two-mode shell (Agent & Hub) with 38px top bar and collapsible sidebars (`Cmd/Ctrl+B`). Supervises `meerai daemon` via `Process.start` + HTTP/SSE (`DaemonController`; sends configured `public_origins` `Host` header for managed `remote_server` health probes). Native OS notifications for Hub attention items (click-to-open on Linux via `notify-send --wait --action`). 9-section `Settings` modal (`PREFERENCES`: General, Keyboard Shortcuts; `AGENT`: Preferences, AI Providers; `HUB`: AI Providers, Secrets Vault; `SYSTEM`: Access & Remote, Plugins, Status & Logs) plus Hub `Workspace & Team` modal; Agent and Hub vaults stay isolated.
- **Native Rust FFI bridge (`meerai-desktop/rust/`):** loaded via `dart:ffi` for markdown AST, syntax highlighting, slash commands, DTO validation, and the local Agent Terminal PTY (`rust/src/pty.rs`). The PTY runs user-level local shells under OS policy (not a sandbox); the rest is pure in-memory parsing with zero daemon vault, network, or policy authority.
- **Opt-in desktop plugins (`desktop.yml`):** `meerai-desktop/lib/plugins/` registers disabled-by-default plugins. The `cloudflared` plugin stays idle until enabled, locates a user-installed binary (never bundled), checks `LocalTunnel` compatibility, renders ingress/webhook-bypass snippets, and optionally supervises `cloudflared tunnel --no-autoupdate run` using `cloudflared_token` or named `config.yml`.
- **Remote Flutter targeting:** `remote_server_url` in `desktop.yml` switches `DaemonController.serverTarget` to `ServerTarget.remote` using `remote_api_token` (Bearer). Never sends the local Basic secret to a remote host and never falls back to local on an invalid URL. Access tab edits `cors_allowed_origins` (exact `https://` only).
- **Packaging, CI, and headless templates:** `.dmg`, `.msi`, `.AppImage` installers bundle `meerai` sidecar + `meerai_desktop_bridge` (no Node/pnpm/Wasm). CI gates in `.github/workflows/ci.yml` and `release-desktop.yml`. `Makefile` exposes `run-desktop*`, `desktop-bridge`, `desktop-test`, `install*`. `deploy/` provides `meerai.service`, `com.meerai.daemon.plist`, `docker-compose.yml`, `Caddyfile`, `nginx.conf`, and `cloudflared-config.yml` ([deploy/README.md](../deploy/README.md)).
- **Deferred:** native media/`flutter_webrtc`, desktop auto-update checks, and iOS/Android clients have no code or dependency today.

## 3. Key Decisions

| ID | Decision | Chosen | Rejected / Note |
| --- | --- | --- | --- |
| Q1 | Single-operator remote access | Approved (2026-12-07), strictly single-operator | Multi-user / multi-tenant SaaS |
| Q2 | Runtime topology | Headless `meerai daemon` supervised as sidecar; also runs standalone | Monolithic in-process GUI server |
| Q3 | Network exposure | 3-variant `ExposureMode` (`LocalOnly`, `LocalTunnel`, `RemoteServer`) in `server.yml` | Defaulting to `0.0.0.0` or blindly trusting `X-Forwarded-Host` |
| Q4 | Desktop framework | **Flutter Desktop** (`BSD-3-Clause`) + HTTP/SSE + Rust C-ABI FFI bridge | Tauri v2 (`WebView2`/WebKitGTK bugs), Electron (~150 MB), Flutter+WebView, GPUI, Rune |
| Q5 | Remote auth | Fail-closed strong Basic/cookie, Bearer token, and/or origin-side Cloudflare Access JWT | Edge-only auth with `ServeAuth::None` at origin |
| Q6 | Config separation | Settings dialog owns host lifecycle/access only; providers/workspaces stay in Agent & Hub | Duplicating provider/workspace config in tray dialog |
| Q7 | Local UX | High-entropy OS keychain secret (`meerai daemon secret`) + Basic auth on loopback | `ServeAuth::None` on `LocalOnly` (bootstrap token API retained, unused by Flutter) |
| Q8 | Desktop plugins | Static `DesktopPlugin` interface in `desktop.yml`, all disabled by default; user-installed `cloudflared` | Bundling `cloudflared` or dynamic hot-swappable Rust plugins |

## 4. Configuration and Exposure Matrix

### 4.1 `server.yml` (`<config_dir>/meerai/server.yml`)

Separate from Agent `settings.yml` and Hub `hub/`; never read from project `.meerai/`. Secrets live in the encrypted vault / OS keychain, never plaintext in `server.yml`.

- `port: u16` (default `28860`)
- `default_workspace: Option<PathBuf>`
- `exposure: ExposureMode` (`local_only` | `local_tunnel` | `remote_server`)
- `bind_addr: Option<IpAddr>` (`remote_server` only; default `127.0.0.1`)
- `public_origins: Vec<PublicOrigin>` (validated `https://` origins)
- `cors_allowed_origins: Vec<PublicOrigin>` (default `[]`; exact `https://` only; forbidden under `local_only`)
- `auth.mode: ServerAuthMode` (`basic` | `session_cookie` | `cloudflare_access` | `cloudflare_access_or_secret`), `auth.username: Option<String>`, `auth.cloudflare_access: Option<{ team_domain, audience, allowed_emails }>`
- `autostart_server: bool`, `launch_at_login: bool`

### 4.2 Exposure mode matrix

| Mode | Bind | Allowed `Host` | Allowed `Origin` | Default `12345678` | Auth Modes | Webhook (`/api/hub/hooks/{id}`) |
| --- | --- | --- | --- | --- | --- | --- |
| `LocalOnly` | `127.0.0.1:<port>` | `127.0.0.1:<port>`, `localhost:<port>` | `http://127.0.0.1:<port>`, `http://localhost:<port>` | Legacy CLI only; desktop uses keychain secret | Basic, Session Cookie | Loopback secret check |
| `LocalTunnel` | `127.0.0.1:<port>` | Loopback + `public_origins` hosts | Loopback + exact `public_origins` + `cors_allowed_origins` | **Forbidden** | Strong Basic/Cookie, Bearer, CF Access JWT, or combined | Per-trigger secret (+ scoped Access bypass if external) |
| `RemoteServer` | `bind_addr:<port>` | Loopback (if local bind) + `public_origins` hosts | Exact `public_origins` + `cors_allowed_origins` (+ loopback if local) | **Forbidden** | Strong Basic/Cookie, Bearer, CF Access JWT, or combined | Per-trigger secret over TLS edge |

### 4.3 Tray states and failure paths

- **Tray states:** `Stopped` (Start Server, Settings, Open Logs, Quit), `Starting`, `Running` (Open Hub, Open Agent, Open Public URL, Restart, Stop, Settings, Quit), `Running (Needs Attention)` (`Hub Inbox (N pending)` top item), `Error` (Settings, View Logs, Retry, Quit).
- **Failure paths:** `daemon.lock` collision reports owning PID/port; weak/missing auth on non-local mode fails closed (`ConfigError`) before bind; cold/unreachable Cloudflare JWKS returns `401`/`503`; untrusted `Host`/`Origin` returns `403` (header name logged, no secrets); missing `MEERAI_VAULT_PASSPHRASE` / `MEERAI_HUB_VAULT_PASSPHRASE` on headless startup fails closed.

## 5. Requirements

| ID | Requirement | Priority | Status |
| --- | --- | --- | --- |
| `R1`–`R2` | Persistent `server.yml` + CLI/env overrides + `ExposureMode` | NEED / INSIST | Implemented (`server_config.rs`, `web_cmd.rs`) |
| `R3`–`R4` | Origin-aware `Host`/`Origin` CSRF checks + fail-closed remote auth | INSIST | Implemented (`auth.rs`, `server.rs`) |
| `R5`–`R6` | Cloudflare Access JWT verification + isolated backoff | INSIST | Implemented (`cloudflare_access.rs`, `server.rs`) |
| `R7`–`R8` | Webhook trigger-secret auth + `meerai daemon` lifecycle/health APIs | NEED | Implemented (`GET /api/health`, `GET /api/daemon/status`) |
| `R9` | High-entropy local credentials (keychain Basic auth) | WANT | Implemented (`meerai daemon secret`) |
| `R10`–`R13` | Flutter tray, Settings modal, installers (`.dmg`/`.msi`/`.AppImage`), autostart & `QuitBehavior` | NEED / WANT | Implemented (`meerai-desktop/`, `release-desktop.yml`) |
| `R14`–`R15` | Headless `deploy/` templates + opt-in `cloudflared` plugin | NEED / WANT | Implemented (`deploy/`, `lib/plugins/cloudflared/`) |
| `R16` | Native Flutter Agent/Hub views (`flutter_webrtc` deferred) | WANT | Agent/Hub implemented; media deferred |
| `R17` | Native OS notifications for Hub approvals/escalations/failures | WANT | Implemented (`notification_service.dart`) |
| `R18` | Profile isolation, project tighten-only, zero GUI deps in Cargo workspace | INSIST | Implemented ([hub.md](hub.md)) |

## 6. Acceptance Criteria (Phases 1–4)

- **AC-1 (`LocalOnly` default):** binds `127.0.0.1:28860`, rejects non-loopback `Host`, serves HTTP/SSE APIs only (non-API returns JSON `404`), fails clearly on busy port / live `daemon.lock`.
- **AC-2 (Fail-closed remote auth):** `local_tunnel` / `remote_server` with `ServeAuth::None` or `12345678` and no CF Access config exits non-zero before binding.
- **AC-3 (Public origin CSRF):** valid `https://` `public_origins` passes `Host`/`Origin`; untrusted returns `403 Forbidden` (`ApiErrorCode::Forbidden`).
- **AC-4 (CF Access JWT):** valid signed `Cf-Access-Jwt-Assertion` (`iss`, `aud`, `exp`, optional `allowed_emails`) succeeds without Basic auth; invalid returns `401`/`403` (unreachable cold JWKS returns `503`).
- **AC-5 (Webhook isolation):** `POST /api/hub/hooks/{id}` with valid trigger secret succeeds without CF JWT; invalid/missing returns `401`/`403` with zero Hub runs.
- **AC-6 (Zero-CLI startup):** launch tray → pick workspace/port → `Start Server` → `Open Hub` connects authenticated native Hub view.
- **AC-7 (Single-instance coordination):** detects live CLI `daemon.lock` without corrupting lock or spawning a duplicate Hub engine.
- **AC-8 (Background persistence):** closing window/Settings leaves daemon running and updates tray pending count badge.
- **AC-9 (Headless VPS/container):** runs under `systemd`/Docker with vault passphrases; missing passphrase fails closed instead of creating an unencrypted store.
- **AC-10 (Native notifications):** unfocused Hub approval/question triggers OS notification; denied permission degrades gracefully to tray badge only.

## 7. Non-goals and Open Questions

**Non-goals:** multi-user auth/RBAC/multi-tenancy; SaaS control plane or built-in relay; duplicating provider/workspace settings in tray dialog; weakening Agent/Hub isolation ([hub.md](hub.md)); embedding a web UI in a Flutter WebView or combining Tauri + Flutter; GUI deps inside the Rust Cargo workspace.

**Open questions:**

- **Signing certificates (open):** will CI provision `APPLE_CERTIFICATE` and `WINDOWS_CERTIFICATE` for signed desktop installers ([threat-model.md](threat-model.md) §2.14, §5.6)?
- **Resolved:** `LocalOnly` uses OS keychain Basic auth (`Q7`); `cloudflared` is an opt-in, disabled-by-default plugin using a user-installed binary (`Q8`).

## 8. Daemon HTTP/SSE API & Archived Browser Client

### 8.1 Host seams, session ownership, and worker protocol

- **Host & engine seams:** `meerai-host` owns `SessionOpener`, `OpenedSession`, `WorkspaceQuery`, and `SessionRegistry` ([`crates/meerai-host/src/session.rs`](../crates/meerai-host/src/session.rs), [`crates/meerai-host/src/registry.rs`](../crates/meerai-host/src/registry.rs)), plus diff review, syntax highlighting, theme resolution, update status, and workspace search. `meerai-engine` wires shared `SessionHost`, `EngineAcpSpawner`, and isolated `RuntimeProfile::{Agent, Hub}` runtimes. `meerai-tui` runs multi-instance with zero `meerai-hub` or `meerai-daemon` dependency.
- **Session ownership:** `SessionLock` ([`crates/meerai-session/src/session.rs`](../crates/meerai-session/src/session.rs)) uses an advisory `session.lock` (`try_lock`, mode `0600` on Unix, PID holder hint) so two processes cannot write one session. `Session::fork_stored` reads a stored log without the exclusive lock.
- **Worker constraints** (`spawn_worker`, [`crates/meerai-agents/src/multi_turn_agent/worker.rs`](../crates/meerai-agents/src/multi_turn_agent/worker.rs)): the registry is the sole event consumer and fans out to clients; stale `Approve` IDs are rejected before forwarding; a second `SubmitPrompt` while a turn runs is rejected as busy (clients queue locally or steer explicitly).
- **Replay vs live state** ([`crates/meerai-session/src/replay.rs`](../crates/meerai-session/src/replay.rs)): `Session::load_events` is read-only and omits in-flight deltas and pending requests. The registry folds live events into snapshot + SSE stream.

### 8.2 Request rules, CSP, and single-instance lock

Exposure modes, Bearer tokens, session cookies, bootstrap tokens, and Cloudflare Access JWTs are specified in §2 and §4. Additional `meerai-daemon` (`hyper` HTTP/1) request rules ([`crates/meerai-daemon/src/auth.rs`](../crates/meerai-daemon/src/auth.rs)):

- **HTTP Basic:** constant-time compare (`subtle`); secrets require ≥8 chars and no control characters; failed auth backs off from 50 ms to 1 s; rejections log by reason only, never the secret.
- **State-changing requests:** require `POST`, `PUT`, or `DELETE`, `Content-Type: application/json`, and `Origin` matching the allowed origin policy (loopback, exact `https://` `public_origins`, or opt-in exact `https://` `cors_allowed_origins`).
- **Workspace moves:** host-owned; `WorkspaceChanged` publishes only after the originating turn completes (`carry` posts `/api/sessions/{id}/workspace`; `new` posts `/api/sessions` with `cwd`). `cwd` must resolve inside the launched workspace (`401` otherwise under `ServeAuth::None`).
- **Auth-disabled caveat:** when auth is enabled, every route requires auth. In the unsupported library-only `ServeAuth::None` state, only snapshot, SSE, session creation, and prompt stay open; privileged routes return `401`. Launch surfaces always configure auth (`--user` / `MEERAI_SERVE_USER` default `meerai`; legacy `meerai web` defaulted to `meerai` / `12345678`, overridden with `--user`, `--password`, `MEERAI_SERVE_SECRET`, or `--auth`).
- **Single-instance lock:** `meerai daemon` acquires `daemon.lock` (legacy `meerai web` used `web.lock`) with stale-PID recovery and port metadata, binding `127.0.0.1:28860` (`--port` overrides).
- **Historical static/CSP rules (archived SPA):** static handler rejected path traversal and served `.wasm` as `application/wasm` with CSP `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' blob: data:; font-src 'self'`.

### 8.3 Wire protocol (`meerai-protocol`, formerly `meerai-web-protocol`)

`meerai-protocol` ([`crates/meerai-protocol/src/lib.rs`](../crates/meerai-protocol/src/lib.rs)) is serde-only and compiles for `wasm32-unknown-unknown`. It defines snapshot, view events, intents, and DTOs for sessions, turns, approvals, questions, workspace, providers, settings, Hub, Studio, and ACP. Clients never receive provider secrets, raw session files, or direct tool invocation. It stays separate from `meerai-agents` (`genai`, `tokio`), `meerai-session`, and `meerai-core` so non-native clients remain decoupled.

### 8.4 HTTP and SSE routes

Launch surfaces always configure auth. Rows marked "open only if auth disabled" reflect a library-state caveat, not a supported launch mode. Hub and Studio endpoints live under `/api/hub/*` ([hub.md](hub.md)) and `/api/studio/*` ([studio.md](studio.md)).

| Method | Path | Purpose | Auth rule |
| --- | --- | --- | --- |
| GET | `/api/snapshot` | Registry and active-session snapshot with `event_id` | Auth; open only if auth disabled |
| GET | `/api/events` | SSE stream (`?after=` or `Last-Event-ID`) | Auth; open only if auth disabled |
| POST | `/api/sessions` | Create a native or ACP session | Auth; open only if auth disabled |
| POST | `/api/sessions/{id}/prompt` | Submit a prompt | Auth; open only if auth disabled |
| GET | `/api/sessions/history` | Stored session list (includes `heldBy` lock holder) | Auth; `401` if auth disabled |
| GET | `/api/sessions/{id}` | Session detail | Auth; `401` if auth disabled |
| GET | `/api/sessions/{id}/events` | Session event history | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/open` | Open a stored session | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/activate` | Make a session active | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/close` | Close the worker | Auth; `401` if auth disabled |
| DELETE | `/api/sessions/{id}` | Delete stored history | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/fork` | Fork a session | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/btw` | Open transient read-only side session (`{ "text"?: string }`, `transient: true`) | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/steer` | Steer the running turn | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/cancel` | Cancel the turn | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/compact` | Compact context (optional `focus`) | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/reset` | Start fresh conversation (shadows prior turns; keeps system prompt) | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/rewind` | Rewind code, conversation, or both | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/model` | Set model | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/mode` | Set approval mode | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/apply-agent` | Apply agent definition | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/apply-skill` | Apply skill definition | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/shell` | Run user shell (`{ "command": "...", "runId"?: "..." }`) | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/approvals/{request}` | Decide an approval | Auth; `401` if auth disabled |
| POST | `/api/sessions/{id}/questions/{request}` | Answer a question | Auth; `401` if auth disabled |
| GET | `/api/workspace/files` | List workspace files and directories | Auth; `401` if auth disabled |
| GET | `/api/fs/list` | List host dirs/files (`?path=` accepts abs, `~/`, drive, UNC, or relative) | Auth; `401` if auth disabled |
| GET | `/api/workspace/search` | Search names or content | Auth; `401` if auth disabled |
| GET | `/api/workspace/preview` | Preview a file | Auth; `401` if auth disabled |
| GET | `/api/workspace/changes` | List working-tree changes | Auth; `401` if auth disabled |
| GET | `/api/workspace/diff` | Working-tree diff | Auth; `401` if auth disabled |
| POST | `/api/workspace/stage` | Stage or unstage one path (`path`, `stage`) | Auth; `401` if auth disabled |
| GET | `/api/providers` | Provider catalog and credential status | Auth; `401` if auth disabled |
| POST | `/api/providers/{id}/api-key` | Store API key | Auth; `401` if auth disabled |
| DELETE | `/api/providers/{id}/credential` | Remove stored credential | Auth; `401` if auth disabled |
| POST | `/api/providers/{id}/base-url` | Set or clear base URL | Auth; `401` if auth disabled |
| POST | `/api/providers/{id}/chatgpt/start` | Start ChatGPT sign-in | Auth; `401` if auth disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/paste` | Paste redirect URL | Auth; `401` if auth disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/cancel` | Cancel sign-in attempt | Auth; `401` if auth disabled |
| POST | `/api/actions` | Run host action (`/memory`, `/routing`, `/packs`, `/context`, `/pin-turn`, `/context-policy`, `/summarize`, `/subagent`, `/open`) | Auth; `401` if auth disabled |
| GET | `/api/memories` | List or search project memories (`?query=`) | Auth; `401` if auth disabled |
| GET | `/api/routes` | List task model routes | Auth; `401` if auth disabled |
| GET | `/api/packs` | List installed packs | Auth; `401` if auth disabled |
| GET | `/api/definitions/diagnostics` | Agent and skill diagnostics | Auth; `401` if auth disabled |
| GET | `/api/sessions/{id}/context` | Latest context breakdown | Auth; `401` if auth disabled |
| GET | `/api/sessions/{id}/blobs/{key}` | Read spilled tool-output blob | Auth; `401` if auth disabled |
| POST | `/api/settings` | Update settings | Auth; `401` if auth disabled |
| POST | `/api/reload` | Reload configuration | Auth; `401` if auth disabled |

### 8.5 Approval decisions

| Control | Key | Decision | Grant |
| --- | --- | --- | --- |
| Approve once | `y` / `Enter` | `Accept` | None |
| Allow turn | `t` | `Accept` (`Turn`) | Turn grant, cleared at turn end |
| Allow session | `a` | `AcceptForSession` | Session grant |
| Decline | `n` | `Decline` | None |
| With reason | `r` | `DeclineWithReason` | None |
| Cancel request | `c` | `Cancel` | None |

In the archived browser UI, `Esc` closed the dialog leaving the request pending (`c` cancelled it), unlike the TUI where `Esc` and `c` both cancel. In the question dialog, `Esc` cancels in both clients. First valid decision wins; later decisions fail as stale.

### 8.6 Archived React/Wasm browser client

The loopback React 19 + TypeScript + Tailwind CSS v4 + shadcn/ui + Zustand SPA (backed by `meerai-web-core` `wasm-bindgen` `cdylib` for `comrak` Markdown AST, syntax tokens, and `meerai-commands` completions) is **archived** and no longer served by `meerai daemon` (non-API paths return JSON `404`).

- **Historical Agent parity:** tabs, History & Inspector rails (`Session`, `Diagnose`, `File changes`, `MCP servers`), turn rail, collapsed activity digests, Markdown/code/diffs, 3-row composer (`@`/`/` completion, image drop up to 1568 px / 3.75 MB as session blobs, `AttachPickerDialog` via `GET /api/fs/list`), FIFO queue & steer, approvals, questions, rewind/fork/delete, `!command` shell runs, Control panel (`/context`, `/loop`, `/memory`, `/routing`, `/packs`, `/definitions`, `/subagent`, `/vault-reset`), provider/ChatGPT sign-in/custom provider form, ACP tabs, and Settings. SSE resumed via `?after=` with `ResyncRequired` reload and backoff.
- **Historical Hub parity:** `Board` (`/hub/board`) + 6 classic tabs (`Chat`, `Team`, `Work`, `Triggers`, `Ops`, `Workspace`), unified `hub-attention.ts` derivation, `HubInspector`, notifications popover, trust review modal, 3-step New Workspace wizard, isolated Hub vault (`Copy keys from Agent vault`), and `/api/hub/*` routes behind auth (except secret-authenticated `POST /api/hub/hooks/{id}`).
- **Archived Hub URL routes:** `/hub` (last classic tab or `Chat`), `/hub/board`, `/hub/chat/{sessionId}`, `/hub/work/{active|history}`, `/hub/workspace/{general|brain|integrations|extensions|access}`, `/hub/attention` · `/hub/attention/{kind}` (`approval`, `question`, `permission`, `env`, `failed_run`, `stale_session`, `trust`).
- **Historical build/dev scripts:** `scripts/gen-favicon.py` generated icons in `assets/`; `scripts/build-web.py` built `meerai-web-core` + `meerai-web-bindgen` + Vite into `target/web/`; `make dev` / `scripts/dev.py` ran a `watchexec` hot-restart loop.

Archived browser shortcuts (`Alt` = `Option` on macOS; handlers skipped text fields except approval/question decisions):

| Action | Shortcut | Action | Shortcut |
| --- | --- | --- | --- |
| Command palette | `Alt+K` | Focus composer | `Alt+A` |
| Next / prev tab | `Alt+]` / `Alt+[` | Select tab 1–9 | `Alt+1`…`Alt+9` |
| Move tab left / right | `Alt+Shift+[` / `Alt+Shift+]` | Close tab view | `Alt+W` |
| Toggle inspector | `Ctrl+B` | Toggle left rail | `Alt+S` |
| Cycle approval mode | `Alt+M` | Model picker | `Alt+L` |
| Workspace diff | `Alt+Shift+D` | Workspace search | `Alt+Shift+F` |
| Steer queued/draft | `Alt+G` | Cancel turn | `Alt+X` |
| Copy latest answer | `Alt+C` | Help | `?` |
| Approval decisions | `y` `t` `a` `n` `r` `c` | Close dialog | `Esc` |

`ThemeTokensDto` → CSS variable mapping (canonical values in [design-tokens.md](design-tokens.md); `#rgb`, `#rrggbb`, or CSS color names only; invalid values fall back to defaults):

| DTO field | CSS variable | DTO field | CSS variable |
| --- | --- | --- | --- |
| `background` | `--m-bg` | `warning` | `--m-warning` |
| `surface` | `--m-surface` | `success` | `--m-success` |
| `surface_high` | `--m-surface-high` | `info` | `--m-info` |
| `text` | `--m-text` | `diff_added` | `--m-diff-added` |
| `muted` | `--m-muted` | `diff_removed` | `--m-diff-removed` |
| `faint` | `--m-faint` | `diff_context` | `--m-diff-context` |
| `accent` | `--m-accent` | `code_function` | `--m-code-function` |
| `interactive` | `--m-interactive` | `border` | `--m-border` |
| `error` | `--m-error` | | |

### 8.7 Protocol and client invariants

- The host is the sole authority for workers, turns, history, policy, grants, and pending requests; clients never invoke tools directly.
- State reducers carry no DOM types; UI actions emit explicit `UiEffect` values.
- Untrusted content renders as text: no `dangerouslySetInnerHTML`, `innerHTML`, raw Markdown HTML, or remote image loads.
- Disconnect, reload, modal close, or focus change never decides a request or cancels a shared turn.
- First valid decision for a pending request wins; later decisions fail as stale.
- Submitting a prompt while a turn runs is rejected by the host; queueing is client-side (or server-side runs in Hub).
- Browser storage held no transcript, draft, queue, or secret.
- Default launch binds loopback with mandatory auth; `plan` mode remains hard read-only across every surface.
