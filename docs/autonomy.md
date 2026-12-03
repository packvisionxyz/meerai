# Autonomy Supervisor

This document specifies `meerai-autonomy`, a development-only Rust library and external supervisor
binary that lets `meerai` in **Hub mode** autonomously edit, verify, rebuild, restart,
health-check, and roll back its own development binary without bundling autonomy code into
distributed `meerai` releases.

| | |
| --- | --- |
| **Status** | Implemented (`meerai-autonomy` crate); verified against the tree on 2026-12-03 |
| **Audience** | Maintainers and contributors designing or operating autonomous self-improvement loops |
| **Scope** | `meerai-autonomy` crate (`lib` + dev `bin`), Hub-only staged upgrade and rollback protocol, loopback HTTP MCP control seam, isolation guardrails, and remaining follow-ups |
| **Related** | [architecture.md](architecture.md) · [hub.md](hub.md) · [agent-vs-hub.md](agent-vs-hub.md) · [browser-ui.md](browser-ui.md) · [threat-model.md](threat-model.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Overview

An autonomous coding agent running inside `meerai web` cannot safely recompile and restart its own
process in place. Self-termination mid-turn breaks turn completion, `web.lock` and the loopback
HTTP socket block overlapping restarts, and a change that compiles cleanly but panics on boot
leaves no live process behind to recover.

`meerai-autonomy` solves this by moving build verification, binary staging, process supervision,
health probing, and automatic rollback into a separate Rust crate outside the `meerai` binary.
Because the Cargo workspace includes every `meerai-*` directory automatically while release builds
compile only `meerai-cli`, `meerai-autonomy` is checked and tested by `make verify` yet excluded
from every distributed `meerai` binary.

`meerai-autonomy` targets **Hub mode inside `meerai web` only** (never standalone Agent mode or
`meerai tui`). Hub mode provides the primitives required for unattended self-coding:

- An `auto`-locked workspace Orchestrator with saved instructions and a persistent default thread
  that preserves conversation history across restarts.
- Worker delegation (`hub-*` coordination tools) with clamped capabilities and per-agent cost
  ceilings (`max_cost_usd`).
- Workspace-only `<workspace>/.meerai/mcp.json` discovery paired with `HubPermissionLevel::Allow`
  grants so the Orchestrator can call supervisor MCP tools without interactive approval stalls.
- Loopback HTTP/SSE endpoints to inspect runs, pause/resume agents, trigger turns, and create
  review tasks.

## 2. Implemented

### 2.1 Workspace membership and distribution exclusion

The root manifest ([../Cargo.toml](../Cargo.toml)) sets `members = ["meerai-*"]`, so
[../meerai-autonomy/Cargo.toml](../meerai-autonomy/Cargo.toml) joins `cargo fmt`, `cargo clippy
--workspace --all-targets`, and `cargo test --workspace` (`make verify` in
[../Makefile](../Makefile)). Distribution targets (`make install`, `make package`, and
[../.github/workflows/release.yml](../.github/workflows/release.yml)) build only `meerai-cli`
([../meerai-cli/Cargo.toml](../meerai-cli/Cargo.toml)) with `--features web`, which has zero
dependency on `meerai-autonomy`.

### 2.2 Crate layout and build isolation

`meerai-autonomy/` is implemented as both a library and a binary crate with zero new third-party
dependencies (reusing existing workspace crates `async-trait`, `base64`, `bytes`, `getrandom`,
`globset`, `http`, `http-body-util`, `hyper`, `hyper-util`, `jiff`, `reqwest`, `serde`,
`serde_json`, `sha2`, `subtle`, `thiserror`, `tokio`, and `url`) and zero `unwrap`, `expect`, or
`panic!` in production code:

- [../meerai-autonomy/src/lib.rs](../meerai-autonomy/src/lib.rs): Module exports for `config`,
  `error`, `git_guard`, `hub_client`, `mcp_server`, `process`, `staging`, `state`, `supervisor`,
  and `verify`.
- [../meerai-autonomy/src/main.rs](../meerai-autonomy/src/main.rs): Thin development CLI
  (`meerai-autonomy`) providing `run`, `check-paths`, and `status` subcommands.

### 2.3 Server lock, graceful shutdown, and Hub runtime APIs

- **Locking and shutdown:** `WebLock` ([../meerai-web/src/lock.rs](../meerai-web/src/lock.rs))
  enforces a single `meerai web` instance per Agent data directory (`$XDG_DATA_HOME/meerai/web.lock`)
  and removes the lock file in `Drop`. `meerai web` ([../meerai-cli/src/web_cmd.rs](../meerai-cli/src/web_cmd.rs))
  catches `SIGINT` (`ctrl_c()`), calls `SessionRegistry::shutdown_all`, shuts down `HubEngine`
  (`HubRunner::shutdown`), and drains HTTP/SSE connections via `RunningServer::shutdown`
  ([../meerai-web/src/server.rs](../meerai-web/src/server.rs)) before releasing `web.lock`.
- **Auth and request checks:** [../meerai-web/src/server.rs](../meerai-web/src/server.rs) gates all
  non-webhook `/api/hub/*` routes behind `ServeAuth::Basic` and `Host` validation, and state-changing
  `POST` routes require `Origin: http://127.0.0.1:<port>` and `Content-Type: application/json`
  ([../meerai-web/src/auth.rs](../meerai-web/src/auth.rs)).
- **Profile isolation and startup behavior:** [../meerai-core/src/env.rs](../meerai-core/src/env.rs)
  and [../meerai-common/src/profile.rs](../meerai-common/src/profile.rs) isolate config, data,
  SQLite stores, vaults, and `web.lock` through `XDG_CONFIG_HOME` and `XDG_DATA_HOME`. On startup,
  `HubRunner` ([../meerai-hub/src/runner.rs](../meerai-hub/src/runner.rs)) reconciles interrupted
  runs, resumes queued runs, and starts the schedule timer; it does not unconditionally trigger an
  idle Orchestrator on startup. On initial boot, `meerai-autonomy` stays idle by default (`--initial-wake` opts in when desired and still skips when the Orchestrator's latest run ended as `interrupted`, `failed`, or `cancelled`), so the Hub UI opens the resume/recovery dialog when a previous Orchestrator session exists and lets the operator choose whether to resume/continue, inspect, compact, or start a new session.
- **Session crash recovery:** `Session::heal_dangling_tool_calls`
  ([../meerai-session/src/session/rewind.rs](../meerai-session/src/session/rewind.rs)) repairs
  interrupted tool calls idempotently on reopen.

### 2.4 State machine and staged restart protocol

Implemented in [../meerai-autonomy/src/supervisor.rs](../meerai-autonomy/src/supervisor.rs),
[../meerai-autonomy/src/git_guard.rs](../meerai-autonomy/src/git_guard.rs),
[../meerai-autonomy/src/verify.rs](../meerai-autonomy/src/verify.rs),
[../meerai-autonomy/src/staging.rs](../meerai-autonomy/src/staging.rs),
[../meerai-autonomy/src/process.rs](../meerai-autonomy/src/process.rs), and
[../meerai-autonomy/src/hub_client.rs](../meerai-autonomy/src/hub_client.rs):

1. **Isolated Hub workspace and launch environment:** `AutonomyConfig` validates loopback MCP bind
   and non-empty Orchestrator ID. `IsolatedEnv` launches `meerai web --port <PORT>` without
   `--continue`, setting `XDG_CONFIG_HOME` / `XDG_DATA_HOME` under `$AUTONOMY_HOME/xdg/`,
   `MEERAI_SERVE_USER`, `MEERAI_SERVE_SECRET`, `MEERAI_AUTONOMY_BEARER_TOKEN`, optional
   `MEERAI_VAULT_PASSPHRASE` / `MEERAI_HUB_VAULT_PASSPHRASE`, and removing `MEERAI_DB_PATH`,
   `MEERAI_HUB_DB_PATH`, and `MEERAI_SESSION_DIR`.
2. **Pre-stage protected-path check and async verification:** `git_guard::validate_worktree`
   allows running directly on the current branch (including `main` / `master` without creating a
   separate branch or worktree). At startup, `AutonomySupervisor` pins the baseline to startup
   `HEAD` (or `--base-ref` when set to a different ref) and aborts if any commit since that
   baseline (`<base_ref>...HEAD`), staged change, working-tree change, or untracked path matches
   protected patterns (`meerai-autonomy/**`, `.meerai/**`, `.mcp.json`, `scripts/build-web.py`,
   `Makefile`), allowing normal checkpoint commits on the current branch while still catching
   protected-path edits.
   `verify::run_verification_pipeline` runs asynchronously in the checkout:
   - `python3 scripts/build-web.py --dev`
   - `cargo check -p meerai-web-client --target wasm32-unknown-unknown`
   - `cargo check -p meerai-cli --no-default-features`
   - `cargo check -p meerai-tui --no-default-features`
   - `make verify`
   - `cargo build -p meerai-cli --features web`
3. **Staging:** `staging::stage_next` copies `target/debug/meerai` atomically (with `0o755` on Unix)
   to `$AUTONOMY_HOME/bin/meerai.next`, computes its SHA-256, and writes
   `$AUTONOMY_HOME/state/upgrade.json` atomically.
4. **Non-blocking restart schedule, drain, and stop:** `request_restart` sets `RestartPending`,
   notifies the supervisor loop, and returns immediately. `perform_staged_restart` pauses the
   Orchestrator (`POST /api/hub/agents/{id}/pause`), polls `GET /api/hub/runs` until zero runs are
   `running` or `queued`, and sends `SIGINT` (with `SIGTERM` / `kill` fallback) via
   `ManagedWebChild::stop_gracefully`.
5. **Swap and boot:** `staging::swap_for_upgrade` moves `meerai.current` to `meerai.prev` and
   `meerai.next` to `meerai.current`, then spawns `meerai web --port <PORT>` while appending
   stdout/stderr to `$AUTONOMY_HOME/state/boot.log`.
6. **Authenticated health probe and Orchestrator wake-up or rollback:** `wait_for_health` polls
   `GET /api/hub/health` with `Authorization: Basic` and `Host`:
   - **Healthy:** Resets `consecutive_rollbacks`, updates `active_sha` / `previous_sha`, records
     `BootOutcome::Healthy`, checks daily spend against `max_daily_spend_usd`, and wakes the
     Orchestrator (`POST /api/hub/agents/{id}/resume` + `POST /api/hub/agents/{id}/run` with
     `new_thread: false`).
   - **Crash or timeout:** Stops the failing child, captures the `boot.log` tail, runs
     `staging::rollback_to_prev`, restarts `meerai.current`, increments `consecutive_rollbacks`,
     persists `BootOutcome::RolledBack`, and either wakes the Orchestrator with the boot log tail or
     trips the circuit breaker.

### 2.5 Loopback HTTP MCP control seam

Implemented in [../meerai-autonomy/src/mcp_server.rs](../meerai-autonomy/src/mcp_server.rs) over
`hyper`:

- Binds loopback only and enforces constant-time `Authorization: Bearer <token>` validation.
- Serves JSON-RPC 2.0 Streamable HTTP at `/mcp` (`initialize`, `notifications/initialized`, `ping`,
  `tools/list`, `tools/call`), verified against `meerai_mcp::client::connect_with` (`rmcp` 3.12).
- Exposes `start_verify_and_stage`, `upgrade_status`, and `request_restart` so `<workspace>/.meerai/mcp.json`
  can connect with `"Authorization": "Bearer ${MEERAI_AUTONOMY_BEARER_TOKEN}"` (which `code-shell`
  also scrubs from agent shell processes because it matches `_BEARER_TOKEN`).

### 2.6 Guardrails and circuit breakers

- **Supervisor immutability:** Enforced outside `.meerai/settings.yml` via external execution and
  `git_guard::validate_worktree` before any build/test command runs.
- **Circuit breaker & spend cap:** Exceeding `max_consecutive_rollbacks` (default `3`) or
  `max_daily_spend_usd` (summed from `GET /api/hub/runs` since UTC midnight) sets phase to
  `Halted`, persists `circuit_breaker_reason` in `upgrade.json`, writes
  `$AUTONOMY_HOME/state/circuit-breaker.md`, pauses the Orchestrator, and creates a blocked Hub
  review task via `POST /api/hub/tasks`.

### 2.7 Process supervision prototype (`scripts/dev.py`)

[../scripts/dev.py](../scripts/dev.py) remains available for fast manual `watchexec` UI iteration.

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| `meerai-autonomy init` helper | Optional one-shot subcommand to register the current repository, scaffold `.meerai/mcp.json`, create the Orchestrator, and grant `HubPermissionLevel::Allow`. | Manual workflow feedback |
| Windows graceful stop | Replace Unix `SIGINT` stop path with Windows console-group / `CTRL_BREAK_EVENT` support if needed. | Windows host demand |

## 4. Reference

### Quickstart

1. Save a provider credential in the isolated autonomy Hub vault (once):

   ```sh
   make autonomy-auth ARGS="login openai"
   ```

2. Build and start the supervisor and isolated Hub server on the current branch:

   ```sh
   make autonomy
   ```

   By default, `AUTONOMY_WORKTREE` points to `$(CURDIR)` and `AUTONOMY_BASE_REF` is empty (so the
   supervisor runs directly on the current repository checkout and current branch without creating
   a new branch or worktree, and tells the Orchestrator to commit checkpoints when needed for later
   human review). Override defaults with Make variables if needed (`AUTONOMY_HOME`,
   `AUTONOMY_WORKTREE`, `AUTONOMY_BASE_REF`, `AUTONOMY_PORT=28960`, `AUTONOMY_MCP_PORT=28961`,
   `AUTONOMY_ORCHESTRATOR=<id>`, `AUTONOMY_ARGS="..."`).

3. On first boot, open the printed Hub URL (`http://127.0.0.1:28960/hub` with the printed Basic Auth
   credentials), register `$(AUTONOMY_WORKTREE)` (default `$(CURDIR)`),
   add the `autonomy` HTTP MCP server in Workspace Settings (`http://127.0.0.1:28961/mcp` with
   header `Authorization: Bearer ${MEERAI_AUTONOMY_BEARER_TOKEN}`), and grant the Orchestrator
   `Allow` access to it. When `--orchestrator` is omitted, `meerai-autonomy` auto-discovers the
   workspace Orchestrator from `GET /api/hub/agents` and persists its ID in `upgrade.json`.

4. Inspect manifest state or protected-path status anytime:

   ```sh
   make autonomy-status
   make autonomy-check
   ```

### Runtime artifacts (`$AUTONOMY_HOME`)

| Artifact | Purpose |
| --- | --- |
| `$AUTONOMY_HOME/bin/meerai.current` | Active development binary launched by `meerai-autonomy`; `--initial-bin` seeds it when missing and auto-refreshes it when the supplied binary is newer and differs by SHA-256 (while preserving a newer self-upgraded `meerai.current`) |
| `$AUTONOMY_HOME/bin/meerai.next` | Newly built and verified binary staged for the next swap |
| `$AUTONOMY_HOME/bin/meerai.prev` | Last-known-good binary retained for automatic rollback |
| `$AUTONOMY_HOME/state/upgrade.json` | Staging manifest recording target git SHA, rollback count, daily spend, and resume metadata |
| `$AUTONOMY_HOME/state/boot.log` | Captured stdout/stderr from child launches, attached to rollback prompts |
| `$AUTONOMY_HOME/state/circuit-breaker.md` | Diagnostic report written when consecutive rollbacks or spend ceilings halt autonomy |

### MCP tool surface (`/mcp`)

| Tool | Effect | Description |
| --- | --- | --- |
| `start_verify_and_stage` | Mutating (async worktree build) | Checks protected paths, starts the Wasm + CI check + `make verify` + `meerai-cli --features web` gate asynchronously, and returns a job ID immediately. |
| `upgrade_status` | Read-only | Returns active/previous SHA, verification job state/log tail, staged SHA, consecutive rollback count, daily spend, and latest boot outcome. |
| `request_restart` | Control (non-blocking) | Marks `RestartPending` and returns immediately; once the turn completes and Hub runs drain, `meerai-autonomy` swaps binaries and restarts `meerai web`. |

### Supervisor HTTP calls to `meerai web`

All calls include `Authorization: Basic ...` (matching `MEERAI_SERVE_USER`/`MEERAI_SERVE_SECRET`)
and `Host: 127.0.0.1:<port>`. State-changing `POST` calls also include `Origin: http://127.0.0.1:<port>`
and `Content-Type: application/json`.

| Endpoint | Purpose |
| --- | --- |
| `GET /api/hub/health` | Startup readiness probe after launching or rolling back `meerai web` |
| `GET /api/hub/runs` | Drain check (`running` / `queued` runs == 0) and UTC daily run cost rollup |
| `POST /api/hub/agents/{id}/pause` | Freeze Orchestrator triggers before drain or when the circuit breaker trips |
| `POST /api/hub/agents/{id}/resume` | Re-enable Orchestrator after a healthy boot or rollback recovery |
| `POST /api/hub/agents/{id}/run` | Wake the Orchestrator (`new_thread: false`) with verified SHA or rollback `boot.log` tail |
| `POST /api/hub/tasks` | Record a blocked human review task when the circuit breaker halts the loop |

## 5. Invariants

- **Hub-mode only:** `meerai-autonomy` supervises Hub mode inside `meerai web`; it does not drive
  standalone Agent mode or `meerai tui`.
- **Zero distribution footprint:** `meerai-cli` must never depend on `meerai-autonomy`. Autonomy
  supervision is a development-only harness around `meerai`, not a shipped product surface.
- **External process ownership:** `meerai-autonomy` must remain a separate OS process outside the
  binary it rebuilds; in-process `exec` self-replacement cannot recover from startup panics.
- **Verify before stage, stage before stop:** A failed protected-path check, Wasm check, reduced-feature
  check, clippy check, test, or `meerai-cli --features web` compile must never stop or overwrite
  `meerai.current`.
- **Single-writer state isolation:** Autonomous runs must isolate `XDG_CONFIG_HOME` and
  `XDG_DATA_HOME` (and clear `MEERAI_DB_PATH`, `MEERAI_HUB_DB_PATH`, `MEERAI_SESSION_DIR`) so
  they never share a SQLite store, vault, or `web.lock` with an interactive operator instance.
- **Supervisor immutability during runs:** Protected paths (`meerai-autonomy/**`, `.meerai/**`,
  `.mcp.json`, `scripts/build-web.py`, `Makefile`) must be enforced by external pre-built
  execution plus the pre-stage git gate, never by `.meerai/settings.yml` rules alone.

## 6. Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Should `scripts/dev.py` remain for fast manual `watchexec` iteration or delegate to `meerai-autonomy`? | Compare edit-to-reload latency for interactive UI work vs. full `make verify` autonomy cycles. |
| 2 | Should initial isolated Hub setup (worktree registration, `.meerai/mcp.json`, Orchestrator creation, and `HubPermissionLevel::Allow` grant) be automated as `meerai-autonomy init`? | Prototype one-shot provisioning against the isolated Hub SQLite store and `meerai-hub` APIs. |
| 3 | Beyond Unix `SIGINT` in v1, what process-stop signal or IPC is needed if `meerai-autonomy` is later ported to Windows? | Check Windows `CTRL_BREAK_EVENT` / console-group behavior with `tokio::signal::ctrl_c`. |
