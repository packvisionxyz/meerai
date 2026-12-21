# Desktop Launcher, Daemon, and Remote Access

Specifies non-developer system tray and desktop startup, persistent server/daemon lifecycle, and authenticated single-operator remote URL access (including Cloudflare Tunnel and Cloudflare Access) over the existing Meerai engine and the native Flutter desktop UI (`meerai-desktop`). The daemon serves HTTP/SSE APIs only; it serves no web UI.

| | |
| --- | --- |
| **Status** | Implemented: headless `meerai daemon`, remote access hardening (Bearer token + opt-in CORS), standalone two-mode Flutter desktop app (`meerai-desktop` Agent & Hub modes) with bundled native Rust FFI bridge (`meerai-desktop/rust`), and `cloudflared` plugin. Legacy web SPA is archived under `archive/`. |
| **Audience** | Product owners, maintainers of `meerai-daemon` / `meerai-engine` / `meerai-cli`, desktop shell contributors, and security reviewers |
| **Scope** | `crates/meerai-daemon`, `crates/meerai-common`, `meerai-cli`, Flutter desktop shell (`meerai-desktop`), `docs/architecture.md`, `docs/threat-model.md` |
| **Related** | [design-tokens.md](design-tokens.md) · [architecture.md](architecture.md) · [browser-ui.md](browser-ui.md) · [agent-vs-hub.md](agent-vs-hub.md) · [hub.md](hub.md) · [threat-model.md](threat-model.md) |

## 1. Overview

Starting Meerai Hub or the Agent interface originally required a developer terminal command (`meerai daemon` in `meerai-cli/src/web_cmd.rs`), which left server settings ephemeral (CLI flags and environment variables only) and blocked non-developer users. Running Meerai behind Cloudflare Tunnel, Cloudflare WAF/Access, or a VPS reverse proxy was also blocked by hardcoded loopback `Host`/`Origin` checks and an unsafe default password. Both blockers are now addressed: `meerai daemon` persists `server.yml`, validates configured `https://` origins, and refuses weak remote credentials.

**Target outcome:** A single operator installs and starts Meerai without a terminal via a system tray app and config dialog, accesses Agent and Hub locally or remotely over an authenticated HTTPS URL (including Cloudflare Tunnel + Access), and can evolve the same server core into a full desktop app or headless VPS deployment without rewriting the runtime.

**Done condition:** Phases 1–4 pass their acceptance criteria, `docs/architecture.md` and `docs/threat-model.md` reflect the updated trust boundaries, `make verify` passes, and non-local exposure refuses weak or default credentials.

## 2. Current state (Implemented — Phases 1–2)

Verified against the repository tree on 2026-12-07:

- **Host server configuration (`server.yml`):** `crates/meerai-common/src/server_config.rs` defines `ServerConfig`, `ExposureMode` (`LocalOnly`, `LocalTunnel`, `RemoteServer`), `ServerAuthMode`, `QuitBehavior` (`StopServer`, `DetachServer`), `PublicOrigin`, `CloudflareAccessConfig`, `load_server_config`, and `save_server_config` (`0o600` on Unix). `meerai-cli/src/web_cmd.rs` merges overrides in strict `CLI > env > server.yml > defaults` order.
- **CLI web, daemon, and keychain secret commands:** `meerai-cli/src/cli.rs` and `meerai-cli/src/main.rs` provide `meerai daemon`, `meerai daemon [start | status | stop | config]`, and `meerai daemon secret [status | generate | set --stdin | get | clear] [--slot serve|api_token|remote_api_token|cloudflared_token]` (backed by `NativeKeychainBackend`), handling both `SIGINT` and Unix `SIGTERM` / Windows graceful-then-`taskkill /F /T` shutdown, with `read_lock_status` in `crates/meerai-daemon/src/lock.rs`.
- **Origin-aware `Host`, CSRF, and opt-in CORS validation:** `crates/meerai-daemon/src/auth.rs` implements `OriginPolicy`, `ValidatedOrigin`, `validate_host_with_policy`, `validate_state_changing_for_policy`, and `match_cors_origin`, allowing loopback hosts and configured `https://` `public_origins` while rejecting HTTP downgrades and untrusted origins. Opt-in `cors_allowed_origins` defaults to empty (zero CORS headers, `405` on `OPTIONS`) and allows only validated `https://` origins (never `*`) without relaxing `Host` validation.
- **Fail-closed remote authentication, Bearer API tokens, session cookies, and bootstrap tokens:** `crates/meerai-daemon/src/server.rs` (`validate_serve_config`) refuses `ServeAuth::None` (without Bearer token or Cloudflare Access), `DEFAULT_SERVE_SECRET` (`12345678`), non-https public/CORS origins, and non-loopback binds under `LocalOnly`/`LocalTunnel` before binding the socket. Opt-in `BearerToken` (`api_token` keychain slot or `MEERAI_API_TOKEN`) stores only a SHA-256 hash in memory, compares in constant time, and isolates failure backoff (`bearer_backoff`) from Basic and Cloudflare JWT auth. `SessionCookieStore` and `BootstrapTokenStore` power `/api/auth/login`, `/api/auth/logout`, `/api/auth/status`, `POST /api/auth/bootstrap` (loopback-only), and single-use `GET /api/auth/bootstrap`.
- **Cloudflare Access JWT verification and isolated backoff:** `crates/meerai-daemon/src/cloudflare_access.rs` (`CloudflareAccessVerifier`) verifies `Cf-Access-Jwt-Assertion` / `CF_Authorization` RS256 JWTs against JWKS (`iss`, `aud`, `exp`, optional `allowed_emails`), caching keys in memory and failing closed (`503`) when JWKS is unreachable. `AppState` isolates `basic_backoff` from `cf_backoff`.
- **Health, daemon status, and webhook bypass:** `GET /api/health` (`HealthResponse`) serves unauthenticated liveness status; `GET /api/daemon/status` (`DaemonStatusResponse`) includes runtime config/data dirs and vault modes under operator auth. `POST /api/hub/hooks/{id}` (`crates/meerai-daemon/src/server.rs`) remains authenticated by per-trigger webhook secrets.
- **Flutter Desktop two-mode app (`meerai-desktop/`):** Isolated from the Rust Cargo workspace (`meerai-desktop/`), launching directly into a unified minimalist monochrome shell (**Agent** coding workbench and chat-first **Hub** Assistant) with a single 38px top bar and collapsible sidebars (`Cmd/Ctrl+B`). It auto-bootstraps and supervises the headless `meerai daemon` via `Process.start` + HTTP/SSE (`DaemonController`, passing the configured `public_origins` `Host` header for managed `remote_server` health probes without relaxing server `OriginPolicy`), loads the standalone Rust C-ABI FFI bridge (`meerai-desktop/rust/`) via `dart:ffi` (parsing, syntax highlighting, slash commands, DTO validation, plus local PTY for the Agent Terminal drawer), fires native OS notifications when Hub attention items arrive while unfocused (click-to-open supported on Linux via `notify-send --wait --action`), and places configuration inside a 9-section left-nav `Settings` modal (`PREFERENCES`: `General`, `Keyboard Shortcuts`; `AGENT`: `Preferences`, `AI Providers`; `HUB`: `AI Providers`, `Secrets Vault`; `SYSTEM`: `Access & Remote`, `Plugins`, `Status & Logs`) plus a per-workspace `Workspace & Team` modal in Hub while keeping Agent and Hub vaults strictly isolated.
- **Opt-in Desktop Plugins (`desktop.yml`, disabled by default):** `meerai-desktop/lib/plugins/` registers disabled-by-default desktop integrations toggled in `Plugins` and stored in `<config_dir>/meerai/desktop.yml`. The `cloudflared` plugin (`meerai-desktop/lib/plugins/cloudflared/`) stays idle until enabled by the user, locates a user-installed `cloudflared` binary (never bundled), validates `LocalTunnel` compatibility, renders ingress/webhook-bypass setup snippets, and can optionally supervise `cloudflared tunnel --no-autoupdate run` using a keychain-stored `TUNNEL_TOKEN` (`meerai daemon secret --slot cloudflared_token`) or named `config.yml`.
- **Desktop installers & CI workflows:** `meerai-desktop/packaging/`, `.github/workflows/ci.yml`, and `.github/workflows/release-desktop.yml` gate both the native Rust bridge and Flutter analyze/test suite and build selectable-platform installers (`.dmg`, `.msi`, `.AppImage`) bundling both the headless `meerai` sidecar and the compiled `meerai_desktop_bridge` native library with zero Node, pnpm, or Wasm requirements. Local development and install targets (`make run-desktop`, `make run-desktop-macos`, `make run-desktop-linux`, `make run-desktop-windows`, `make desktop-bridge`, `make desktop-test`, `make install`, `make install-cli`, `make install-desktop`) live in `Makefile`.
- **Updated security and architecture contracts:** [architecture.md](architecture.md) and [threat-model.md](threat-model.md#L441-L462) reflect single-operator remote/tunnel access and the Flutter desktop shell.
- **Headless deployment templates (`deploy/`):** `meerai.service` (systemd), `com.meerai.daemon.plist` (launchd), `docker-compose.yml`, `Caddyfile`, `nginx.conf`, and `cloudflared-config.yml` run `meerai daemon start` behind a TLS proxy or tunnel with fail-closed secrets. See [deploy/README.md](../deploy/README.md).
- **Remote Flutter targeting:** The Access tab `Remote Server` card sets `remote_server_url` in `desktop.yml`; `DaemonController.serverTarget` then uses `ServerTarget.remote` with the dedicated `remote_api_token` keychain slot (Bearer) and never falls back to sending the local operator Basic secret to a remote host or silently falling back to the local daemon on an invalid URL. The Access tab also edits `cors_allowed_origins` (exact `https://` only, no wildcards).
- **Remaining deferred items:** Native media/`flutter_webrtc`, desktop auto-update checks, and iOS/Android clients remain deferred follow-ons. They have no code or dependency today.

## 3. Decisions

**Q1 — Relax single-operator desktop and remote access non-goal**
- **Chosen:** Yes (approved by product owner on 2026-12-07), strictly single-operator.
- **Why:** Non-developers need a GUI launcher without CLI commands, and operators want remote URL access via Cloudflare Tunnel/Access or a VPS.
- **Rejected:** Multi-user or multi-tenant hosting — requires per-user identity, ACLs, and workspace tenancy, which remain explicit non-goals.
- **Revisit if:** Product direction shifts to team/multi-tenant SaaS hosting.

**Q2 — Runtime topology (headless daemon + thin shells vs monolithic GUI binary)**
- **Chosen:** Decoupled headless `meerai` daemon (`meerai-engine` + `meerai-daemon`) supervised as a sidecar by the desktop/tray shell, and runnable standalone on VPS, Docker, `systemd`, or `launchd`.
- **Why:** Keeps Hub running if the tray or desktop UI restarts/closes, reuses one server core across local tray, full desktop, tunnel, and VPS modes, and keeps GUI dependencies out of `meerai-cli` and `meerai-tui`.
- **Rejected:** Monolithic in-process GUI-only server — couples UI crashes to Hub uptime, duplicates server packaging, and bloats CLI builds.
- **Revisit if:** Local IPC or sidecar supervision creates unresolvable lifecycle bugs on a supported OS.

**Q3 — Network exposure and trust model (`ExposureMode`)**
- **Chosen:** Narrow 3-variant enum (`LocalOnly`, `LocalTunnel`, `RemoteServer`) stored in persistent host server config (`<config_dir>/meerai/server.yml`). `LocalTunnel` keeps `127.0.0.1` binding (zero inbound LAN/WAN ports) while allowlisting explicit `https://` public origins and forbidding `DEFAULT_SERVE_SECRET` and `ServeAuth::None`.
- **Why:** Prevents accidental `0.0.0.0` exposure and host-header injection while supporting reverse proxies and tunnels cleanly.
- **Rejected:** Blindly trusting `X-Forwarded-Host` headers or defaulting to `0.0.0.0` — weakens CSRF and Host validation.
- **Revisit if:** An operator requires mTLS-only direct binds without a reverse proxy.

**Q4 — Desktop shell framework (Flutter Desktop + `meerai daemon` + native Rust FFI bridge)**
- **Chosen:** **Flutter Desktop** (`meerai-desktop`, BSD-3-Clause) supervising the headless `meerai daemon` via `Process.start` and HTTP/SSE (`meerai-protocol`), plus a bundled Rust C-ABI FFI bridge (`meerai-desktop/rust/`) loaded via `dart:ffi` for markdown AST, syntax highlighting, slash commands, protocol validation, and the local Agent Terminal PTY (`rust/src/pty.rs`). Flutter owns the system tray, 9-section Settings modal, native folder picker, launch-at-login, and the native Agent and Hub views. The daemon serves no web UI; the legacy React SPA is archived under `archive/`. Optional native `flutter_webrtc` media and iOS/Android clients remain deferred.
- **Why:** Avoids OS WebView rendering and WebRTC bugs (`WebView2` DirectComposition/HDR lag on Windows and `WebKitGTK` WebRTC/codec gaps on Linux), renders Agent and Hub natively in Flutter over the same daemon HTTP/SSE API, and keeps Dart/GUI dependencies out of the Rust workspace. The PTY executes user-level local shells under OS policy (not a sandbox); the rest of the FFI bridge is pure in-memory parsing with zero daemon vault, network, or policy authority.
- **Alternatives compared:**

| Option | Stack & License | Tray & OS Integration | Phase 4 Full App Path | Trade-offs & Fit |
| :--- | :--- | :--- | :--- | :--- |
| **Flutter Desktop + native views (Chosen)** | Dart + Impeller/Skia (`BSD-3-Clause`) communicating with `meerai daemon` over HTTP/SSE; pure-Rust C-ABI FFI bridge via `dart:ffi` | Tray (`tray_manager`), native dialogs, launch-at-login, native Agent/Hub views | Native Flutter views over `meerai-protocol`; native `flutter_webrtc` and optional mobile deferred | Avoids WebView2/WebKitGTK completely; no browser dependency; adds Dart toolchain in `meerai-desktop` (~30–50 MB runtime) |
| **Tauri v2** | Rust + OS WebView (`MIT` / `Apache-2.0`) | Built-in `TrayIconBuilder`, autostart, sidecar bundler | Reuses a web UI inside OS WebView | Rejected: inherits Windows `WebView2` WebRTC/HDR/DirectComposition lag and Linux `WebKitGTK` WebRTC/codec gaps |
| **Flutter + embedded WebView / Tauri + Flutter** | Flutter hosting `webview_windows` / `flutter_inappwebview`, or dual shells | Duplicate or composited host surfaces | Attempts to render a web UI inside Flutter | Rejected: Windows Flutter WebViews still wrap `WebView2`, adding compositing overhead; `webview_cef` bundles ~150 MB Chromium; combining Tauri + Flutter duplicates shells |
| **Electron** | Node + bundled Chromium (`MIT`) | Mature tray + installers | Reuses a web UI in pinned Chromium | Rejected: ~100–150 MB bundle and ~100–200 MB idle RAM for a background tray utility |
| **GPUI (`zed-industries/gpui`)** | Pure Rust GPU (`Apache-2.0`, Rust 2024) | Community `gpui-tray` only | Requires full Rust UI rewrite | Rejected: standalone distributions outside Zed monorepo (`gpui-ce`, `gpui-box`) churn frequently and require rewriting the UI immediately |
| **Rune (`anomalyco/rune`)** | Pure Rust GPU + Taffy (`MIT`) | Built-in `App::tray` + headless PNG/tree testing | Requires full Rust UI rewrite | Rejected: pre-release git-only dependency (`rev = ...`, `deny.toml` `unknown-git` warning) and unstable API |

- **Rejected:** Tauri v2, embedding a web UI inside a Flutter WebView, combining Tauri + Flutter, Electron, GPUI, and Rune for the reasons above.
- **Revisit if:** Team preference shifts away from maintaining Dart in `meerai-desktop`, or upstream `gpui`/`rune` stabilizes with zero-rewrite parity requirements.

**Q5 — Remote authentication and Cloudflare Access integration (Phase 1)**
- **Chosen:** Fail-closed authentication for non-local modes supporting (a) strong operator secret (Basic auth or `HttpOnly`/`Secure`/`SameSite=Lax` session cookie login) and/or (b) Cloudflare Access JWT verification (`Cf-Access-Jwt-Assertion` verified against `https://<team>.cloudflareaccess.com/cdn-cgi/access/certs` JWKS, checking signature, `aud`, `iss`, expiration, and optional allowed email list using `jsonwebtoken`).
- **Why:** Origin-side verification ensures a misconfigured Cloudflare edge policy or local proxy bypass never exposes Agent or Hub tools. External webhooks (`/api/hub/hooks/{id}`) keep per-trigger secret auth and require a scoped Cloudflare Access bypass rule (or remain unexposed) when used externally.
- **Rejected:** Relying solely on Cloudflare edge rules with `ServeAuth::None` at origin, or permitting `DEFAULT_SERVE_SECRET` (`12345678`) on remote modes.
- **Revisit if:** Additional identity providers (OIDC/Tailscale `Tailscale-User-Login`) are requested in later phases.

**Q6 — Separation of config surfaces (Settings dialog vs Agent/Hub modes)**
- **Chosen:** The Settings dialog owns **host lifecycle and access settings only** (port, default workspace, autostart, exposure mode, public origins, CORS origins, auth/Cloudflare Access config, remote server URL, status/logs). LLM providers, models, workspaces, Hub teams, crons, and MCP remain in the native Agent and Hub modes with isolated vaults.
- **Why:** Prevents configuration drift and preserves strict Agent vs Hub profile isolation ([agent-vs-hub.md](agent-vs-hub.md)).
- **Rejected:** Duplicating provider or workspace settings inside the tray dialog.
- **Revisit if:** First-run onboarding requires an empty-state provider prompt before the daemon starts.

**Q7 — Local desktop UX without default-password friction**
- **Chosen:** In `LocalOnly` mode, generate a high-entropy secret stored in the OS vault/keychain so local users do not type `12345678`. The Flutter shell authenticates to the loopback daemon with that secret (Basic) and never opens a browser. The server-side `BootstrapTokenStore` and `POST /api/auth/bootstrap` remain for API compatibility but have no Flutter caller. CLI `meerai daemon` remains backward-compatible for developers.
- **Why:** Eliminates password prompts for local non-developer users without disabling authentication on privileged routes.
- **Rejected:** Disabling auth (`ServeAuth::None`) on `LocalOnly` (weakens privileged parity routes per [threat-model.md](threat-model.md#L449-L452)).
- **Revisit if:** A future shell needs a browser-based bootstrap flow again.

**Q8 — Desktop plugin architecture (opt-in, disabled by default)**
- **Chosen:** Register optional desktop integrations statically inside `meerai-desktop/lib/plugins/` behind a `DesktopPlugin` interface and `DesktopPluginManager`, persisted in `<config_dir>/meerai/desktop.yml` with **every plugin disabled by default**. `cloudflared` is the first plugin and uses a **user-installed `cloudflared` binary only** (never bundled), doing zero binary probes, keychain reads, tray additions, or process spawns while disabled.
- **Why:** Non-tunnel users avoid background probes, UI clutter, and third-party tunnel bloat, while keeping [architecture.md](architecture.md#L33) intact (no dynamic hot-swappable plugin runtime in Rust and no third-party binary redistribution).
- **Rejected:** Bundling `cloudflared` in installers, enabling `cloudflared` checks by default, or mixing desktop UI plugin flags into headless `server.yml`.
- **Revisit if:** An independent distribution channel or additional opt-in desktop integrations require separate plugin packaging.

## 4. Target behavior (Planned)

### 4.1 Persistent server config (`<config_dir>/meerai/server.yml`)

All fields below are planned:

- **Location:** Host-level `<config_dir>/meerai/server.yml` (separate from Agent `<config_dir>/meerai/settings.yml` and Hub `<config_dir>/meerai/hub/`, never read from project `.meerai/`).
- **Precedence:** CLI flags (`--port`, `--password`, `--exposure`, `--public-origin`, `--cors-origin`, etc.) and environment variables (`MEERAI_SERVE_USER`, `MEERAI_SERVE_SECRET`, `MEERAI_API_TOKEN`, `MEERAI_SERVE_EXPOSURE`, `MEERAI_PUBLIC_ORIGINS`, `MEERAI_CORS_ALLOWED_ORIGINS`) override `server.yml` for that process without mutating the file.
- **Schema shape (narrow types):**
  - `port: u16` (default `28860`)
  - `default_workspace: Option<PathBuf>`
  - `exposure: ExposureMode` (`local_only` | `local_tunnel` | `remote_server`)
  - `bind_addr: Option<IpAddr>` (used only when `exposure == remote_server`; defaults to `127.0.0.1`)
  - `public_origins: Vec<PublicOrigin>` (validated `https://` origins)
  - `cors_allowed_origins: Vec<PublicOrigin>` (default `[]`; validated `https://` origins only; forbidden under `local_only`; never `*`)
  - `auth.mode: ServerAuthMode` (`basic` | `session_cookie` | `cloudflare_access` | `cloudflare_access_or_secret`)
  - `auth.username: Option<String>`
  - `auth.cloudflare_access: Option<{ team_domain: String, audience: String, allowed_emails: Vec<String> }>`
  - `autostart_server: bool`
  - `launch_at_login: bool`
- **Secret storage:** Passwords and session-cookie HMAC signing keys are stored in the encrypted vault / OS keychain, never in plaintext inside `server.yml`.

### 4.2 Exposure mode matrix (Planned)

| Mode | Bind Address | Allowed `Host` | Allowed `Origin` (CSRF) | Default Secret (`12345678`) | TLS Requirement | Auth Modes | Webhook Path (`/api/hub/hooks/{id}`) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `LocalOnly` (default) | `127.0.0.1:<port>` | `127.0.0.1:<port>`, `localhost:<port>` | `http://127.0.0.1:<port>`, `http://localhost:<port>` | Allowed only for legacy CLI compatibility; tray generates high-entropy secret | None (loopback) | Basic, Session Cookie | Loopback secret check |
| `LocalTunnel` | `127.0.0.1:<port>` (zero inbound ports) | Loopback + hosts parsed from `public_origins` | Loopback + exact `public_origins` + exact `cors_allowed_origins` (when set) | **Forbidden (fail closed)** | Terminated by tunnel/edge (`https://` public origin required) | Strong Basic/Cookie, Bearer `api_token`, Cloudflare Access JWT, or combined | Per-trigger secret; requires scoped Access bypass rule if external |
| `RemoteServer` | Configured `bind_addr:<port>` (recommended `127.0.0.1` behind reverse proxy) | Loopback (if local bind) + hosts parsed from `public_origins` | Exact `public_origins` + exact `cors_allowed_origins` (when set; loopback if bound locally) | **Forbidden (fail closed)** | Terminated by reverse proxy / TLS edge | Strong Basic/Cookie, Bearer `api_token`, Cloudflare Access JWT, or combined | Per-trigger secret; HTTPS via edge |

### 4.3 Tray menu and Config dialog (Planned, Phase 2)

**Tray states:**

| Server State | Tray Label / Badge | Available Primary Actions |
| :--- | :--- | :--- |
| `Stopped` | Gray status dot — `Server stopped` | `Start Server`, `Settings…`, `Open Logs Folder`, `Quit` |
| `Starting` | Spinner/amber dot — `Starting…` | `Settings…`, `Open Logs Folder`, `Quit` |
| `Running` | Green status dot — `Running on :<port>` | `Open Hub`, `Open Agent`, `Open Public URL` (if configured), `Restart`, `Stop Server`, `Settings…`, `Quit` |
| `Running (Needs Attention)` | Green dot + count badge (`N pending`) | Same as `Running`, plus top item `Hub Inbox (N pending)` linking directly to Hub inbox |
| `Error` | Red dot — short reason (for example port conflict or missing auth) | `Open Settings…`, `View Logs`, `Retry Start`, `Quit` |

**Config dialog tabs:**

1. **General:** Listen port, Default Agent workspace (native folder picker), Auto-start server when tray opens, Launch tray at OS login, Quit behavior (`Stop server on quit` vs `Keep server running in background`).
2. **Access & Security:** Exposure mode (`Local only` vs `Behind tunnel / reverse proxy`), Public URLs allowlist, Operator password/token (Generate / Rotate / Copy), Cloudflare Access settings (Team domain, Audience tag, Allowed emails, Test JWKS fetch).
3. **Status & Logs:** Running PID, version, Agent/Hub data directory paths, vault lock state, live server status, tail of recent server logs.

### 4.4 Failure paths (Planned)

- **Port conflict / `daemon.lock` active:** Surface the owning PID and port from `daemon.lock`; allow `Open Running Instance` or choosing another port.
- **Weak/missing auth on non-local exposure:** Refuse startup (`ConfigError`) before binding the socket when `exposure != LocalOnly` and auth is `None` or equals `DEFAULT_SERVE_SECRET`.
- **Cloudflare JWKS fetch failure:** Cache JWKS keys in memory with a bounded TTL and refresh on unknown `kid`; fail closed (`401` / `503`) if no valid key is cached.
- **Untrusted `Host` or `Origin`:** Return `403 Forbidden` and log the rejected header name without leaking secrets.
- **Missing passphrase on headless server:** Fail closed on startup if no OS keychain is available and `MEERAI_VAULT_PASSPHRASE` / `MEERAI_HUB_VAULT_PASSPHRASE` is unset when opening an initialized passphrase vault.

## 5. Requirements

| ID | Requirement | Priority | Phase | Evidence / Gap |
| :--- | :--- | :--- | :--- | :--- |
| `R1` | Persist host server configuration in `<config_dir>/meerai/server.yml` with CLI/env overrides | NEED | 1 | Implemented (`crates/meerai-common/src/server_config.rs`, `meerai-cli/src/web_cmd.rs`) |
| `R2` | Define narrow `ExposureMode` (`LocalOnly`, `LocalTunnel`, `RemoteServer`) | INSIST | 1 | Implemented (`crates/meerai-common/src/server_config.rs`, `crates/meerai-daemon/src/server.rs`) |
| `R3` | Validate `Host` and state-changing `Origin` headers against configured `public_origins` (`https://`) | INSIST | 1 | Implemented (`crates/meerai-daemon/src/auth.rs`) |
| `R4` | Fail closed on startup if `LocalTunnel` or `RemoteServer` uses `ServeAuth::None` or `DEFAULT_SERVE_SECRET` | INSIST | 1 | Implemented (`crates/meerai-daemon/src/server.rs`, `meerai-cli/src/web_cmd.rs`) |
| `R5` | Verify Cloudflare Access `Cf-Access-Jwt-Assertion` JWTs (JWKS, `aud`, `iss`, exp, optional email allowlist) | INSIST | 1 | Implemented (`crates/meerai-daemon/src/cloudflare_access.rs`) |
| `R6` | Scope or isolate auth backoff/rate limits so invalid external probes do not lock out valid Cloudflare JWT sessions | INSIST | 1 | Implemented (`basic_backoff` / `cf_backoff` in `crates/meerai-daemon/src/server.rs`) |
| `R7` | Preserve `/api/hub/hooks/{id}` trigger-secret auth and document scoped Access bypass rules | NEED | 1 | Implemented (`crates/meerai-daemon/src/server.rs`, `docs/threat-model.md`) |
| `R8` | Provide headless `meerai daemon` / clean start-stop-status lifecycle and health endpoint | NEED | 1 | Implemented (`meerai-cli/src/main.rs`, `web_cmd.rs`, `GET /api/health`, `GET /api/daemon/status`) |
| `R9` | Generate high-entropy local credentials for the desktop shell | WANT | 1–2 | Implemented (`meerai daemon secret`, `DaemonController` Basic auth to loopback; server `BootstrapTokenStore` retained for API compatibility, no Flutter caller) |
| `R10` | Ship cross-platform Flutter Desktop system tray icon with status and Hub pending-approval indicator | NEED | 2 | Implemented (`meerai-desktop/lib/shell/tray_bridge.dart`, `assets/tray/`) |
| `R11` | Ship native Flutter Config dialog (`General`, `Access & Security`, `Status & Logs`) with native folder picker | NEED | 2 | Implemented (`meerai-desktop/lib/ui/`) |
| `R12` | Package single-file installers bundling Flutter desktop shell + `meerai` sidecar (`.dmg`, `.msi`, `.AppImage`) | NEED | 2 | Implemented (`meerai-desktop/packaging/`, `.github/workflows/release-desktop.yml`) |
| `R13` | Support launch-at-login toggle and configurable quit behavior (stop vs detach daemon) | WANT | 2 | Implemented (`QuitBehavior`, `launch_at_startup`, `DaemonController.handleAppQuit`) |
| `R14` | Provide headless server deployment templates (`systemd`, `launchd`, Docker Compose, Caddy/Nginx/Cloudflare Tunnel) | NEED | 3 | Implemented (`deploy/meerai.service`, `deploy/com.meerai.daemon.plist`, `deploy/docker-compose.yml`, `deploy/Caddyfile`, `deploy/nginx.conf`, `deploy/cloudflared-config.yml`) |
| `R15` | Display optional `cloudflared` tunnel status and guided config snippet inside Config dialog | WANT | 3 | Implemented (`meerai-desktop/lib/plugins/cloudflared/`, disabled by default in `desktop.yml`) |
| `R16` | Add native Flutter desktop views (Hub inbox, Agent/Hub screens) over HTTP/SSE; native media/`flutter_webrtc` deferred | WANT | 4 | Implemented for Agent/Hub views (`meerai-desktop/lib/features/agent/`, `meerai-desktop/lib/features/hub/`); `flutter_webrtc` deferred (no code or dependency) |
| `R17` | Fire native OS notifications for Hub approvals, escalations, and failed runs | WANT | 4 | Implemented (`meerai-desktop/lib/shell/notification_service.dart`: macOS `osascript`, Linux `notify-send`, Windows PowerShell WinRT toast; tap-to-open is best-effort where the OS reports it) |
| `R18` | Preserve Agent/Hub profile isolation, project tighten-only rules, and zero Dart/GUI deps in `meerai-cli` / `meerai-tui` / Cargo workspace | INSIST | All | Implemented baseline (`docs/agent-vs-hub.md`, `AGENTS.md`) |

## 6. Phased Plan & Acceptance Criteria

### Phase 1 — Server Config, Daemon Lifecycle, and Safe Remote/Cloudflare Auth

- **Scope:** Persistent `server.yml`, `ExposureMode`, public-origin `Host`/`Origin` CSRF checks, fail-closed remote auth, Cloudflare Access JWT verification, session cookie auth, `meerai daemon` control/health contract, and updated [architecture.md](architecture.md) / [threat-model.md](threat-model.md).
- **Surfaces touched:** `crates/meerai-common`, `crates/meerai-daemon`, `crates/meerai-protocol`, `meerai-cli`, `docs/architecture.md`, `docs/threat-model.md`.
- **Deferred:** Desktop shell UI, OS installers, `cloudflared` helper, `systemd`/Docker templates.
- **Done condition:** `make verify` passes plus integration tests covering `AC-1` through `AC-5`.

**Acceptance criteria:**

- **AC-1 — Default `LocalOnly` regression preserved:**
  Given no `server.yml` exists, when `meerai daemon` starts with default flags, then it binds `127.0.0.1:28860`, rejects non-loopback `Host` headers, and serves the Agent and Hub HTTP/SSE APIs. Non-API paths return JSON `404`; the daemon serves no web UI.
  Failure: If `127.0.0.1:28860` is busy or `daemon.lock` is held by a live process, startup fails with a clear PID/port error.

- **AC-2 — Non-local exposure refuses weak/default credentials:**
  Given `exposure: local_tunnel` or `exposure: remote_server`, when the server starts with `ServeAuth::None` or `DEFAULT_SERVE_SECRET` (`12345678`) and no Cloudflare Access config, then startup fails closed before binding the TCP listener and prints the remediation message.
  Failure: The process exits non-zero and never opens a listening socket.

- **AC-3 — Public `https://` origin passes Host and CSRF checks; untrusted origin fails:**
  Given `exposure: local_tunnel` and `public_origins: ["https://hub.example.com"]`, when an API client sends `POST /api/sessions` with `Host: hub.example.com`, `Origin: https://hub.example.com`, `Content-Type: application/json`, and valid credentials, then the request succeeds.
  Failure: A request with `Host: evil.example.com` or `Origin: https://evil.example.com` returns `403 Forbidden` with `ApiErrorCode::Forbidden`.

- **AC-4 — Cloudflare Access JWT validation enforces audience, issuer, and signature:**
  Given Cloudflare Access auth is enabled with `team_domain` and `audience`, when a request carries a valid signed `Cf-Access-Jwt-Assertion` matching `iss`, `aud`, expiry, and optional `allowed_emails`, then the request is authorized without Basic auth.
  Failure: A missing, expired, wrong-audience, untrusted-signature, or unlisted-email JWT returns `401 Unauthorized` (or `403` for email mismatch) without falling back to unauthenticated access.

- **AC-5 — Webhook ingest stays isolated behind trigger secrets:**
  Given `exposure: local_tunnel` with Cloudflare Access enabled for the UI, when an external caller sends `POST /api/hub/hooks/{id}` with a valid trigger secret and no `Cf-Access-Jwt-Assertion`, then webhook ingestion succeeds.
  Failure: An invalid or missing trigger secret returns `401`/`403` and triggers zero Hub runs.

### Phase 2 — Flutter System Tray App and Config Dialog

- **Scope:** New Flutter Desktop shell (`meerai-desktop`), tray menu, 4-tab Settings modal (`General`, `Access`, `Plugins`, `Status & Logs`), sidecar supervision of `meerai daemon` via `Process.start` + loopback HTTP/SSE, pure-Rust C-ABI FFI bridge via `dart:ffi`, native Agent and Hub views, and installer packaging.
- **Surfaces touched:** New `meerai-desktop/` directory (isolated from Cargo workspace), `Makefile`, `.github/workflows/release-desktop.yml`, user install docs.
- **Deferred:** `cloudflared` tunnel status/management, VPS deployment templates, native media, and desktop auto-update checks.
- **Done condition:** Signed or unsigned desktop artifacts build for macOS/Windows/Linux and pass `AC-6` through `AC-8`.

**Acceptance criteria:**

- **AC-6 — Zero-CLI startup and workspace configuration:**
  Given a fresh install with no terminal open, when a user launches the tray app, picks a workspace folder and port in `Settings…`, clicks `Start Server`, and clicks `Open Hub`, then the Flutter window shows the native Hub view connected to the authenticated daemon at the configured workspace.
  Failure: If startup fails (for example port in use), the tray icon enters `Error` state and exposes the actionable log line in `Status & Logs`.

- **AC-7 — Single-instance coordination with CLI `meerai daemon`:**
  Given `meerai daemon` is already running via CLI (`daemon.lock` held), when the tray app starts, then it detects the running server and offers `Open Hub`, `Open Agent`, or `Stop External Server` instead of crashing on bind.
  Failure: The tray app never corrupts `daemon.lock` or spawns a conflicting second Hub engine against the same SQLite database.

- **AC-8 — Background persistence and pending Hub attention badge:**
  Given the tray server is running and a Hub worker enters `Parked` / approval-needed state, when the user closes the Flutter window to the tray and the Settings dialog, then the daemon keeps running and the tray menu displays the pending count badge linking to the Hub inbox.
  Failure: Closing the Config dialog must not terminate the tray app or stop the daemon.

### Phase 3 — Remote Server Packaging and Cloudflare Tunnel Tooling

- **Scope:** Opt-in `cloudflared` desktop plugin (implemented: disabled by default in `desktop.yml`, user-installed binary detection, setup snippets, and optional process supervision) plus headless `systemd`, `launchd`, Docker Compose, and Caddy/Nginx/Cloudflare Tunnel deployment templates (`deploy/`, implemented).
- **Surfaces touched:** `meerai-desktop/lib/plugins/`, `meerai-cli` (`daemon secret --slot`), deployment templates (`deploy/` or `docs/`).
- **Deferred:** Native media/`flutter_webrtc` and desktop auto-update checks.
- **Done condition:** Headless deployment verified on Linux behind reverse proxy / Cloudflare Tunnel and passes `AC-9`.

**Acceptance criteria:**

- **AC-9 — Headless VPS/container run behind TLS proxy or Cloudflare Tunnel:**
  Given a Linux host running `meerai daemon` under `systemd` or Docker with `MEERAI_VAULT_PASSPHRASE` and `MEERAI_HUB_VAULT_PASSPHRASE` set, when an operator connects over HTTPS through a reverse proxy or Cloudflare Tunnel with Cloudflare Access enabled, then Agent and Hub SSE streams, sessions, and file tools operate across SSH logout.
  Failure: Omitting vault passphrases on a headless host without a keychain fails closed on startup rather than creating an unencrypted store.

### Phase 4 — Full Native Flutter Desktop Application

- **Scope:** Native Flutter desktop views (Hub inbox, Agent/Hub screens) talking to `meerai daemon` over HTTP/SSE, native OS notifications for Hub approvals/escalations/failures. Optional native `flutter_webrtc` media/voice streams and desktop auto-update checks remain deferred.
- **Surfaces touched:** `meerai-desktop`, notification/event subscriber over `GET /api/events` and `/api/hub/events`.
- **Deferred:** Multi-user auth; mobile (`iOS`/`Android`) clients remain optional follow-ons reusing the same Dart client layer.
- **Done condition:** Core Hub inbox and Agent workflows run natively in the Flutter window and pass `AC-10`. No browser fallback exists; the daemon serves no web UI.

**Acceptance criteria:**

- **AC-10 — Native Hub approval notification and window deep-link:**
  Given the Flutter desktop app is running with its main window minimized or closed to the tray, when a Hub worker requires approval or escalates a question, then a native OS notification appears and clicking it opens the Flutter window directly to that Hub workspace inbox.
  Failure: If OS notification permission is denied, the tray badge still updates without crashing or dropping the approval event.

## 7. Impact Analysis

| Area | Impact |
| :--- | :--- |
| **Tenancy / authorization** | Remains single-operator. Adds origin-side enforcement for `ExposureMode`, `public_origins`, strong Basic/cookie auth, and Cloudflare Access JWT claims (`aud`, `iss`, `email`). |
| **Entitlements** | None. |
| **Offline / local-first** | `LocalOnly` and `LocalTunnel` run all data and models locally; `LocalOnly` works completely offline. Cloudflare Access JWT verification requires HTTPS JWKS fetch on cold cache; bounded in-memory key cache keeps active sessions working during brief upstream blips. |
| **Data lifecycle** | Adds host-level `<config_dir>/meerai/server.yml`. No changes to `meerai.db` session logs, Agent/Hub vault separation, or project `.meerai/` files. |
| **Contracts** | Extends `ServeConfig` and `auth.rs` in `meerai-daemon`; adds daemon status/health endpoint and optional session-cookie login route in `meerai-protocol` / `meerai-daemon`. `AgentEvent` and `SessionEvent` logs remain unchanged. |
| **Surfaces** | Adds `meerai daemon` CLI/lifecycle behavior, new `meerai-desktop` Flutter tray/app shell, `deploy/` headless templates, release CI installers, and updates to `docs/architecture.md` and `docs/threat-model.md`. `docs/browser-ui.md` is retained as the archived-SPA record. |
| **Localization** | None (UI and docs remain English-only, matching `meerai-desktop`). |
| **Failure states** | Explicit fail-closed states for weak remote auth, untrusted `Host`/`Origin` (`403`), invalid/expired Cloudflare JWT (`401`), unreachable JWKS with cold cache (`503`), `daemon.lock` collision, and missing headless vault passphrase. |
| **Observability** | Structured server startup summary (exposure mode, bind addr, public origins, auth mode — never secrets), rejection logs (`Host`/`Origin`/JWT reason), and tray `Status & Logs` viewer. |
| **Rollout** | Phase 1 defaults to `ExposureMode::LocalOnly`, preserving existing `meerai daemon` behavior. Remote/tunnel exposure is opt-in and gated by fail-closed startup checks. |
| **Support** | Operators see exact exposure mode, `daemon.lock` PID/port, vault lock state, and recent rejection/startup logs in `Status & Logs` or `meerai daemon status`. |

## 8. Non-goals

- Multi-user authentication, RBAC, or shared multi-tenant Hub hosting.
- Cloud-hosted Meerai SaaS control plane or built-in relay service.
- Duplicating LLM provider, model, workspace, or Hub team settings inside the tray config dialog.
- Weakening Agent vs Hub profile isolation ([agent-vs-hub.md](agent-vs-hub.md)) or project tighten-only rules.
- Embedding a web UI inside a Flutter OS WebView (`webview_windows` / `flutter_inappwebview`) or combining Tauri + Flutter.
- Bundling Flutter/Dart or GUI dependencies into `meerai-cli`, `meerai-tui`, or the Rust Cargo workspace.

## 9. Open questions

| # | Question | What settles it | Owner |
| :--- | :--- | :--- | :--- |
| 1 | Which local auto-login flow is preferred for `LocalOnly` tray launches (`Q7`: one-time launch token → `HttpOnly` cookie vs OS keychain Basic auth)? | Resolved: the desktop stores a high-entropy secret in the OS keychain (`meerai daemon secret`) and authenticates to loopback with Basic auth. Server bootstrap tokens remain for API compatibility with no Flutter caller. | Maintainers |
| 2 | Should Phase 3 supervise a user-installed `cloudflared` binary, render setup snippets only, or bundle `cloudflared`? | Resolved in Phase 3: opt-in, disabled-by-default desktop plugin supporting detection, guided setup snippets, and optional start/stop supervision for a user-installed `cloudflared` binary (never bundled) | Product owner |
| 3 | Will CI configure `APPLE_CERTIFICATE` and `WINDOWS_CERTIFICATE` for signed desktop installers ([threat-model.md](threat-model.md#L488-L492))? | Signing account provisioning for CI secret-gated release steps | Maintainers |
