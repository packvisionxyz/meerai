# Hub v2 and Standalone Flutter Desktop Plan

Specifies the migration from the embedded web UIs to a standalone two-mode Flutter desktop application (`Agent` and `Hub`) over a headless Rust kernel daemon with on-demand ephemeral workers, per-worker-type memory, `flutter_rust_bridge` client sharing, and remote-ready API access.

| | |
| --- | --- |
| **Status** | Planned (Approved design) — current baseline verified against the tree on 2026-12-21 |
| **Audience** | Maintainers of `meerai-hub`, `meerai-store`, `meerai-engine`, `meerai-agents`, `meerai-web`, `meerai-web-protocol`, `meerai-cli`, `meerai-desktop`, and security reviewers |
| **Scope** | `archive/`, `crates/meerai-store`, `crates/meerai-agents`, `crates/meerai-core`, `crates/meerai-engine`, `crates/meerai-hub`, `crates/meerai-common`, `crates/meerai-web`, `crates/meerai-web-protocol`, `crates/meerai-client-core` (planned), `meerai-cli`, `meerai-desktop/` (including planned `meerai-desktop/rust/` FRB bridge), `Makefile`, `scripts/check-crate-boundaries.py`, `.github/workflows/` |
| **Related** | [architecture.md](architecture.md) · [agent-vs-hub.md](agent-vs-hub.md) · [hub.md](hub.md) · [hub-autonomy-skeleton.md](hub-autonomy-skeleton.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [design-tokens.md](design-tokens.md) · [tui-design.md](tui-design.md) · [threat-model.md](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

The current browser stack ships two heavy web surfaces (an Agent workbench with 16+ modals and a Hub 6-tab console plus a Flow Board canvas), binds SPA compilation into the headless daemon binary, and leaves Hub workers persistent forever with one flat workspace memory pool. Moving to a standalone Flutter app with a simplified Secretary chat requires decoupling the Rust daemon from web assets, introducing ephemeral worker lifecycles with per-worker-type memory, and preparing the daemon HTTP/SSE API for authenticated cross-origin remote web clients.

**Target outcome:** A single operator runs a standalone two-mode Flutter desktop application (`Agent` like TUI, `Hub` as a simple Secretary chat) over a headless Rust kernel daemon where Hub workers spawn only on demand, terminate automatically, and accumulate persistent memory per worker type, while keeping all logic in Rust and exposing an authenticated HTTP/SSE API ready for future external remote web clients.

**Done condition:** Web UIs are archived under `archive/`; `meerai daemon` builds and serves `/api/*` and `/mcp` with zero Node/pnpm/Wasm dependencies; Hub spawns and terminates ephemeral and scheduled workers with per-worker-type memory; `meerai-desktop` ships complete Agent and Hub modes sharing Rust protocol/markdown/command logic via `flutter_rust_bridge`; `make verify`, `make desktop-test`, and `AC-1` through `AC-10` pass; all owning docs and `threat-model.md` match the tree.

## 2. Implemented Baseline (Verified Evidence)

All facts below were verified against the repository tree on 2026-12-21.

### 2.1 Hub kernel and SQLite store

- **Persistent workers with no termination state:** Workers are stored in `hub_agents` ([`v3.sql`](../crates/meerai-store/src/v3.sql)) with `HubAgentState` supporting only `Active` and `Paused` ([`crates/meerai-store/src/hub.rs`](../crates/meerai-store/src/hub.rs)). There is no `Terminated` state, no `worker_type` column, no `lifecycle` column, and no idle reaper.
- **Eager and lazy persistent worker creation:** `seed_starter_workers` in [`crates/meerai-hub/src/runner.rs`](../crates/meerai-hub/src/runner.rs) inserts 5 persistent workers (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`) marked `seed_on_create: true` in [`crates/meerai-hub/src/templates.rs`](../crates/meerai-hub/src/templates.rs). The orchestrator tool `hub-assign` ([`crates/meerai-hub/src/tools.rs`](../crates/meerai-hub/src/tools.rs)) lazily creates a persistent `hub_agents` row when a named worker is absent and leaves it alive indefinitely.
- **Schema constraints that block ephemeral workers:** `hub_runs.agent_id`, `hub_triggers.agent_id`, and `hub_permission_requests.worker_id` all declare `ON DELETE CASCADE`, and `hub_agents.name` carries a global `UNIQUE` constraint across all workspaces ([`v3.sql`](../crates/meerai-store/src/v3.sql)). Hard-deleting a finished worker would destroy its run history, cost trail, and permission records.
- **Flat workspace-only memory:** `project_memories` and `project_memories_fts` key only by `project_root` ([`v1.sql`](../crates/meerai-store/src/v1.sql), [`crates/meerai-store/src/memory.rs`](../crates/meerai-store/src/memory.rs)). There is no per-worker or per-worker-type memory scope. Workers share the workspace pool ([`crates/meerai-engine/src/host/opener.rs`](../crates/meerai-engine/src/host/opener.rs), [`crates/meerai-engine/src/host.rs`](../crates/meerai-engine/src/host.rs)), while `MemoryToolset` marks `memory-save` and `memory-delete` as `EffectClass::Write` / `PermissionAction::Edit` and disables them when `read_only` is true ([`crates/meerai-agents/src/memory.rs`](../crates/meerai-agents/src/memory.rs)).
- **Cron schedules bound to persistent agents:** Schedules live in `.meerai/config.jsonc` under `crons: Vec<WorkspaceCronConfig>` ([`crates/meerai-hub/src/workspace_config.rs`](../crates/meerai-hub/src/workspace_config.rs)). `HubScheduler::tick_at` ([`crates/meerai-hub/src/scheduler.rs`](../crates/meerai-hub/src/scheduler.rs)) resolves `cron.agent` against persistent `Active` `hub_agents` rows, reuses the agent's single default long-lived thread (`external_thread_key IS NULL`, [`crates/meerai-hub/src/threads.rs`](../crates/meerai-hub/src/threads.rs)), and performs no post-run teardown.
- **UI-coupled backend modules in `meerai-hub`:**
  - [`crates/meerai-hub/src/board.rs`](../crates/meerai-hub/src/board.rs) persists `.meerai/board.json` for the Flow Board canvas only; zero kernel logic reads or writes it.
  - Connector panel DSL types in [`crates/meerai-hub/src/connector.rs`](../crates/meerai-hub/src/connector.rs) (`ConnectorPanelKind`, `ConnectorPanelRow`, `ConnectorUiSpec`) serve browser form rendering.
  - In-memory `latest_activity` in [`crates/meerai-hub/src/supervisor.rs`](../crates/meerai-hub/src/supervisor.rs) projects edge animations and status badges for the Flow Board.
  - All other core modules (`runner.rs`, `supervisor.rs`, `tools.rs`, `worker_tools.rs`, `permissions.rs`, `profile.rs`, `env.rs`, `waiters.rs`, `brain.rs`, `context.rs`, `checkpoints.rs`, `webhook.rs`, `audit.rs`, `mcp_server.rs`, `discovery.rs`, `blueprint.rs`, `workspace.rs`, `connector_runtime.rs`, `connector_server.rs`, `connector_packs.rs`) are domain-clean kernel logic.

### 2.2 Web server, protocol, and web SPA

- **Compile-time SPA embedding:** [`crates/meerai-web/build.rs`](../crates/meerai-web/build.rs) embeds `target/web` assets via `include_bytes!`. [`crates/meerai-web/src/server/statics.rs`](../crates/meerai-web/src/server/statics.rs) serves `/` and `/hub` as `index.html` and falls back to disk if not embedded. `make desktop-sidecar` and `.github/workflows/release-desktop.yml` build the full React + Wasm bundle only to satisfy `--features web`.
- **Strict same-origin HTTP/SSE API:** [`crates/meerai-web/src/server.rs`](../crates/meerai-web/src/server.rs) and [`crates/meerai-web/src/auth.rs`](../crates/meerai-web/src/auth.rs) enforce single-value `Host` and exact `Origin` matching on mutating requests, reject `OPTIONS` with `405 Method Not Allowed`, and emit zero CORS headers. Authentication supports Cloudflare Access JWTs, `meerai_session` `SameSite=Lax` cookies, and HTTP Basic auth.
- **Wasm helper crate:** [`crates/meerai-web-core/src/lib.rs`](../crates/meerai-web-core/src/lib.rs) exports `comrak` markdown AST rendering, basic syntax tokenization, and `meerai-commands` filtering/completion to Wasm for the React SPA. There is currently no `GET /api/commands` HTTP route.
- **Web SPA complexity:** `crates/meerai-web/app/` contains the Agent workbench (16+ modals), the Hub classic 6-tab console (`Chat`, `Team`, `Work`, `Triggers`, `Ops`, `Workspace` with 5 sub-sections), and the `@xyflow/react` Hub Flow Board (`/hub/board`).
- **Crate boundary script:** [`scripts/check-crate-boundaries.py`](../scripts/check-crate-boundaries.py) enforces direct production dependency allowlists for `meerai-commands`, `meerai-web-protocol`, and `meerai-web-core`.

### 2.3 Flutter desktop shell

- **Reusable tray launcher:** `meerai-desktop/` sits outside the Rust Cargo workspace (`pubspec.yaml`, Dart `^3.14.0`, Flutter `>=3.47.0`, SwiftPM on macOS) and already ships `DaemonController` ([`meerai-desktop/lib/daemon/daemon_controller.dart`](../meerai-desktop/lib/daemon/daemon_controller.dart)), `MeeraiBinaryLocator`, `CliKeychainSecretStore`, `ServerConfig`, `DesktopConfig`, `CloudflaredPlugin`, `TrayBridge`, `MeeraiTheme` ([`meerai-desktop/lib/theme/meerai_theme.dart`](../meerai-desktop/lib/theme/meerai_theme.dart)) matching [design-tokens.md](design-tokens.md), 13 reusable widgets, CI tests (`.github/workflows/ci.yml`), and macOS `.dmg` / Windows `.msi` / Linux `.AppImage` packaging (`.github/workflows/release-desktop.yml`).
- **Current gaps:** [`meerai-desktop/lib/main.dart`](../meerai-desktop/lib/main.dart) hides the window on launch (`windowManager.hide()`) and mounts only the 4-tab `SettingsWindow`. [`meerai-desktop/lib/daemon/daemon_client.dart`](../meerai-desktop/lib/daemon/daemon_client.dart) covers only 5 localhost endpoints, hardcodes `http://127.0.0.1:$port`, uses a minimal single-line SSE parser, and exposes no typed `meerai-web-protocol` models or Agent/Hub screens.

## 3. Recorded Decisions

**Q1 — Web UI archival**
- **Chosen:** Move `crates/meerai-web/app` -> `archive/web-app`, `crates/meerai-web-core` -> `archive/web-core`, `tools/meerai-web-bindgen` -> `archive/web-bindgen`, `scripts/build-web.py` -> `archive/scripts/build-web.py`, and `crates/meerai-hub/src/board.rs` -> `archive/hub-board/board.rs`, excluded from `Cargo.toml` workspace members, `scripts/check-crate-boundaries.py`, and CI, with an `archive/README.md` note.
- **Why:** Keeps the retired Agent web UI, Hub classic UI, Hub Flow Board, Wasm crate, and board persistence browsable in-repo without slowing builds or polluting active CI.
- **Rejected:** Git-tag-only deletion — loses immediate in-repo browsability when porting reference details to Flutter.
- **Revisit if:** The archived code is no longer needed as a migration reference after Phase 6 ships.

**Q2 — Ephemeral worker teardown timing**
- **Chosen:** Scheduled workers (`lifecycle = Scheduled`) terminate immediately upon reaching a terminal run state (`Done | Failed | Cancelled | Interrupted`). Delegated workers (`lifecycle = Ephemeral`) terminate after a configurable idle TTL (`default_worker_idle_ttl_secs = 300`) or immediately on explicit `hub-worker_terminate` / `hub-stop`. Parked workers stay alive until human approval, question, or env resolution completes and the run reaches a terminal state.
- **Why:** Prevents cold-spawning on immediate Orchestrator follow-up turns (`hub-amend`, `hub-continue`) while guaranteeing scheduled and idle workers do not accumulate indefinitely.
- **Rejected:** 0 s TTL for all delegated workers — adds unnecessary startup latency during back-and-forth delegation; indefinite persistence — leaks live sessions and contradicts the core requirement.
- **Revisit if:** Production telemetry shows 300 s leaves too many idle sessions open or expires active follow-ups too aggressively.

**Q3 — Per-worker-type memory population**
- **Chosen:** Each worker type owns a persistent `MemoryScope::WorkerType(type_id)` namespace in `project_memories`. Workers explicitly read and write their own type memory through `memory-*` tools (including read-only file workers, per Q6) AND the kernel runs lightweight auto-distillation into `MemoryScope::WorkerType(type_id)` on termination when substantive work occurred, respecting spend budgets and falling back to a deterministic summary when model summarization is unavailable or budget-blocked.
- **Why:** Keeps learnings isolated per specialty across ephemeral spawns without relying solely on workers remembering to call `memory-save` before teardown.
- **Rejected:** Workspace-only shared memory — mixes role-specific trivia into every worker and the Orchestrator; explicit-save-only — drops useful observations when a worker finishes abruptly or gets reaped.
- **Revisit if:** Auto-distillation noise or token cost outweighs its retrieval value for specific worker types.

**Q4 — Flutter and Rust sharing (`flutter_rust_bridge` FFI + HTTP/SSE daemon split)**
- **Chosen:** Keep 100% of execution, state, policy, vault, sandbox, and Hub orchestration inside the headless `meerai daemon` process accessed over HTTP/SSE. Extract pure-Rust `comrak` markdown AST rendering, path-link detection, syntax tokenization, and `meerai-commands` wrapping into a new root-workspace crate `crates/meerai-client-core` (zero Wasm, zero FRB). Create a thin external bridge crate `meerai-desktop/rust/` (outside the root `Cargo.toml` workspace) using `flutter_rust_bridge` v2 to expose `meerai-web-protocol` types, `meerai-client-core` markdown/highlighting/commands, and typed serde decoding to Dart. Also expose `GET /api/commands` on the Rust daemon for future external web apps.
- **Why:** Eliminates hand-maintained Dart DTO drift and reuses the exact Rust `comrak` and command table in Flutter while keeping the daemon decoupled for detach-on-quit, CLI compatibility, and future remote web clients. Supersedes the prior "zero Rust FFI" clause in [desktop-and-remote-access.md](desktop-and-remote-access.md) Q4 for client-side types/markdown/commands only; root Cargo workspace still carries zero Dart or FRB dependencies.
- **Rejected:** In-process monolithic FFI daemon — breaks detach-on-quit and remote client parity; hand-written Dart DTOs — duplicates protocol types and invites silent drift.
- **Revisit if:** FRB cross-platform native library packaging causes blocking build/signing failures on macOS, Linux, or Windows.

**Q5 — Preserving run history on worker termination**
- **Chosen:** Soft-terminate workers by setting `hub_agents.state = 'terminated'` and `terminated_at_ms = now_millis()`, closing live `SessionRegistry` sessions, and removing clean `GitWorktree` directories. Replace global `UNIQUE(name)` on `hub_agents` with a partial unique index `UNIQUE(workspace, name) WHERE state != 'terminated'`. Prune terminated worker rows only together with expired runs under `run_retention_days`.
- **Why:** Preserves `hub_runs`, `hub_permission_requests`, `sessions`, and `usage_ledger` history without rewriting or breaking existing `ON DELETE CASCADE` foreign keys.
- **Rejected:** Hard-deleting `hub_agents` rows on termination — cascades and wipes run history, cost accounting, and audit context.
- **Revisit if:** Terminated worker row counts grow large enough to require a separate archive table before `run_retention_days` pruning.

**Q6 — Read-only worker memory writes without weakening `PolicyEngine::plan`**
- **Chosen:** Keep `PolicyEngine::plan` completely unchanged as hard read-only. For `HubToolProfile::Readonly` workers (`explorer`, `planner`, `reviewer`), enforce structural isolation independently of `ApprovalMode::Plan`: omit all file-write, shell, web, custom, MCP, and ACP toolsets; set `writable_roots = []`; set `NetworkPolicy::Deny`; run with `approval_mode = "ask"` and default capability allowing `memory-*` strictly bound to `MemoryScope::WorkerType(type_id)`. Explicit user-selected `plan` mode still hard-denies all writes.
- **Why:** Satisfies Q3 (read-only workers accumulate learnings in their own type memory) without carving any exception into `PolicyEngine::plan` ([threat-model.md](threat-model.md) §2.1).
- **Rejected:** Exempting `memory-save` inside `PolicyEngine::plan` — breaks the invariant that `plan` is unconditionally read-only.
- **Revisit if:** A security review requires an explicit separate `PermissionAction::Memory` instead of scoping `memory-*` tool capabilities.

**Q7 — Remote access for future external web app**
- **Chosen:** Add opt-in Personal Access Token authentication (`Authorization: Bearer <token>`, stored in OS keychain slot `api_token`, SHA-256 hashed in memory, constant-time compare, isolated failure backoff) and opt-in `cors_allowed_origins: Vec<PublicOrigin>` (`https://` only, default empty = fail-closed, answering `OPTIONS` preflights strictly for configured origins) in `server.yml` and `meerai-web`.
- **Why:** Lets a separately hosted external web app (such as Antigravity) communicate safely with the operator's Rust kernel over `LocalTunnel` or `RemoteServer` without weakening default CSRF protections.
- **Rejected:** Wildcard CORS (`*`) — violates origin isolation; relying on `SameSite=Lax` cookies cross-origin — blocked by modern browsers.
- **Revisit if:** Multi-device token revocation or scoped per-token permissions (Agent-only vs Hub-only) are needed.

**Q8 — Simplified Hub UI (Secretary Chat)**
- **Chosen:** Replace the 6-tab Hub console (`Chat`, `Team`, `Work`, `Triggers`, `Ops`, `Workspace`) and Flow Board with a clean Secretary Chat layout: left workspace + thread sidebar, centered reading-width chat with inline collapsible ephemeral worker cards and inline approval/question/env cards, an Attention drawer, and a secondary Workspace Settings modal.
- **Why:** Matches the mental model of chatting with a single secretary (like Gemini, Codex, or Claude Desktop) while keeping all power controls accessible one click away.
- **Rejected:** Porting Team, Work, Triggers, Ops, and Flow Board tabs directly into Flutter — carries unnecessary UI complexity.
- **Revisit if:** Operators report needing a dedicated multi-worker timeline or Kanban task view outside the Secretary chat.

## 4. Planned Target Architecture & Contracts

Everything in this section is **Planned**.

### 4.1 SQLite schema v19 (`crates/meerai-store/src/v19.sql`)

Follow the table-rebuild pattern from [`crates/meerai-store/src/v9.sql`](../crates/meerai-store/src/v9.sql) inside a single transaction, preserving all existing rows and foreign keys:

- **`hub_agents` (rebuilt):**
  - Add `worker_type TEXT` (`NULL` for orchestrator; non-null type id for workers).
  - Add `lifecycle TEXT NOT NULL DEFAULT 'ephemeral'` (`orchestrator | ephemeral | scheduled`). Existing orchestrator rows migrate to `'orchestrator'`; existing worker rows migrate to `'ephemeral'`.
  - Add `idle_ttl_secs INTEGER` (`NULL` or `0` = terminate immediately after terminal run; `> 0` = auto-terminate after idle duration).
  - Add `terminated_at_ms INTEGER`.
  - Extend `HubAgentState` to `Active | Paused | Terminated`.
  - Replace global `UNIQUE(name)` with partial unique index:
    `CREATE UNIQUE INDEX hub_agents_active_name_per_workspace ON hub_agents(workspace, name) WHERE state != 'terminated';`
  - Preserve `hub_agents_one_active_orchestrator_per_workspace`.
- **`hub_triggers` (rebuilt for webhooks):**
  - Make `agent_id TEXT` nullable (`ON DELETE SET NULL`).
  - Add `workspace TEXT` (backfilled from the joined `hub_agents.workspace`).
  - Add `target_worker_type TEXT` (`"orchestrator"` or a worker type id; allows webhook triggers to survive worker termination and spawn fresh workers on demand).
- **`project_memories`:**
  - Add `scope TEXT NOT NULL DEFAULT 'workspace'` (`'workspace'` for Agent mode and Hub Orchestrator Brain; `'worker_type:<type_id>'` for each worker type).
  - Add index `CREATE INDEX project_memories_by_scope ON project_memories(project_root, scope, pinned DESC, updated_at_ms DESC);`.
  - Filter all `MemoryRepo` CRUD, `prompt_block`, compaction, and `project_memories_fts` joins by `(project_root, scope)`. Keep existing rows valid as `scope = 'workspace'`.

### 4.2 Ephemeral worker and memory kernel behavior

```mermaid
stateDiagram-v2
    [*] --> Active: Spawn (hub-assign / cron / webhook)
    Active --> Parked: Approval, Question, or Env wait
    Parked --> Active: Decision resolved
    Active --> TerminalRun: Done / Failed / Cancelled / Interrupted
    TerminalRun --> Distill: Scheduled (0s TTL)
    TerminalRun --> IdleWait: Ephemeral (idle_ttl_secs)
    IdleWait --> Active: Follow-up assign / amend / continue
    IdleWait --> Distill: TTL expired or explicit stop/terminate
    Distill --> Terminated: Save type memory summary, close session, clean worktree
    Terminated --> [*]: Pruned with expired runs (run_retention_days)
```

- **Worker Type vs Worker Instance:**
  - A **Worker Type** (`worker_type`) is a stateless template — either a built-in entry in `DEFAULT_WORKER_TEMPLATES` (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`, `support`, `content`) or a workspace definition under `<workspace>/.meerai/agents/<id>.md`.
  - A **Worker Instance** is a transient `hub_agents` row named `<type>-<short_id>` spawned when needed.
  - `create_workspace` creates **only** the workspace Orchestrator (Secretary). `seed_starter_workers` is removed.
- **Delegated worker (`hub-assign` / `hub-run_worker`):**
  - Orchestrator supplies `worker_type` and `prompt` (plus optional `task_id`, `capabilities`, `isolation`, `idle_ttl_secs`).
  - Kernel spawns a fresh `Active` worker (`lifecycle = Ephemeral`, default `idle_ttl_secs = 300`), opens a fresh session for the assignment, runs the task, and delivers transition signals to the Orchestrator.
  - New tool `hub-worker_terminate` lets the Orchestrator terminate an idle ephemeral worker early.
- **Scheduled worker (`.meerai/config.jsonc`):**
  - Extend `WorkspaceCronConfig` with `worker_type: Option<String>`. Keep legacy `agent` as a deprecated fallback with a warning log when `worker_type` is absent.
  - On tick: if target is `"orchestrator"`, dispatch to the workspace Orchestrator. Otherwise spawn a fresh worker (`lifecycle = Scheduled`, `idle_ttl_secs = 0`), execute the prompt, and terminate immediately on terminal run state.
  - Never terminate while `state == Parked`.
- **Termination routine (`HubRunner::terminate_worker`):**
  1. Cancel any queued runs for that worker.
  2. If the run produced substantive work (non-empty output or file edits), distill a concise summary into `project_memories` under `scope = 'worker_type:<type_id>'` (model-assisted within budget, deterministic fallback otherwise).
  3. Close live session(s) in `SessionRegistry` to free memory and Tokio tasks.
  4. Remove clean `GitWorktree` directories. If a worktree has uncommitted changes, keep it on disk and emit a notice to the Orchestrator instead of discarding work.
  5. Mark `hub_agents.state = Terminated` and `terminated_at_ms = now_millis()`.
  6. Keep `hub_runs`, `sessions`, `hub_audit`, and `usage_ledger` intact.
- **Startup reconciliation:** Mark any orphaned `Active` ephemeral/scheduled worker without a live parked/queued run as `Terminated` (or re-enter idle wait) on daemon restart so crashes never leak zombie rows.
- **Per-worker-type memory (`MemoryScope`):**
  - Narrow enum in `meerai-store`: `MemoryScope::Workspace | MemoryScope::WorkerType(String)`.
  - Orchestrator reads/writes `MemoryScope::Workspace` (Workspace Brain) and may inspect any `WorkerType` scope read-only.
  - Workers bind `MemoryToolset` and preloaded pinned memories to `MemoryScope::WorkerType(worker_type)` while still reading workspace rules (`AGENTS.md`, `.meerai/instructions.md`).
  - Per Q6, `HubToolProfile::Readonly` workers omit all non-read filesystem/shell/web/custom/MCP/ACP tools, set `writable_roots = []`, enforce `NetworkPolicy::Deny`, and allow `memory-*` strictly inside their own `WorkerType` scope without touching `PolicyEngine::plan`.
- **Prompt registry:** Update `ORCHESTRATOR_INSTRUCTIONS` in [`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs) to instruct the Secretary to dispatch by `worker_type` and treat workers as ephemeral. Verify with `make prompt-lint`.

### 4.3 Headless Rust daemon, `meerai-client-core`, and FRB boundary

```mermaid
flowchart LR
    Flutter["meerai-desktop (Flutter UI)"]
    Bridge["meerai-desktop/rust (FRB v2 bridge, outside root workspace)"]
    ClientCore["crates/meerai-client-core (comrak, highlight, commands)"]
    Protocol["crates/meerai-web-protocol (DTOs)"]
    Daemon["meerai daemon (crates/meerai-web + meerai-hub + meerai-engine)"]
    ExtWeb["Future External Web App (e.g. Antigravity)"]

    Flutter -->|"Dart FFI (types, markdown AST, commands)"| Bridge
    Bridge --> ClientCore
    Bridge --> Protocol
    Flutter -->|"HTTP/SSE (127.0.0.1 or https://)"| Daemon
    ExtWeb -->|"HTTPS + Bearer/JWT + CORS allowlist"| Daemon
    Daemon --> Protocol
```

- **Static SPA removal:** Strip `embedded_bundle.rs` asset generation from [`crates/meerai-web/build.rs`](../crates/meerai-web/build.rs) and static file serving from [`crates/meerai-web/src/server/statics.rs`](../crates/meerai-web/src/server/statics.rs). `meerai daemon` serves `/api/*` and `/mcp` only; `GET /` returns `404` (or a minimal JSON service descriptor without HTML).
- **API additions and removals:**
  - Add `GET /api/commands` backed by `meerai-commands::COMMANDS`.
  - Add `GET /api/hub/worker-types` returning built-in templates plus workspace `.meerai/agents/*.md` types with memory counts.
  - Add `?scope=workspace|worker_type:<id>` to Hub memory list/save/pin/compact/delete routes.
  - Add `POST /api/hub/agents/<id>/terminate` for explicit early termination.
  - Add `include_terminated=true` optional query param on `GET /api/hub/agents` (default `false`).
  - Remove `GET/POST /api/hub/workspaces/board` and `POST /api/hub/workspaces/seed-workers`.
- **Remote access matrix (`server.yml` + `meerai-web`):**

| Setting | Default | Allowed Values | Behavior |
| :--- | :--- | :--- | :--- |
| `auth.bearer_token` | Disabled | OS keychain slot `api_token` (`meerai daemon secret --slot api_token`) | SHA-256 hashed in memory, constant-time compare, isolated backoff bucket (`bearer_backoff`). Refuses empty or weak tokens. |
| `cors_allowed_origins` | `[]` (empty) | Validated `https://` `PublicOrigin` entries only | Empty emits zero CORS headers and returns `405` on `OPTIONS`. Non-empty answers `OPTIONS` preflight and emits single-origin `Access-Control-Allow-Origin` + `Access-Control-Allow-Headers: Authorization, Content-Type` + `Vary: Origin`. Wildcard `*` is forbidden. |
| `Host` validation | Strict | Loopback (if allowed) + `public_origins` | Unchanged; CORS allowlist never relaxes `Host` validation. |

### 4.4 Standalone two-mode Flutter app (`meerai-desktop`)

- **App shell:**
  - Opens directly into a visible main window (`1200×780`, minimum `860×600`) with persisted size/position in `desktop.yml`.
  - Automatically attaches to an existing `web.lock` daemon or starts `meerai daemon start` as a managed sidecar, showing an inline startup/error screen if boot fails.
  - Top bar: `Agent | Hub` segmented mode switch, workspace/connection badge (supports future remote `https://` server profile), Hub Attention count pill, Theme toggle, Settings button (existing 4-tab Daemon/Access/Plugins/Logs sheet plus isolated Agent and Hub Provider Vault sheets).
  - System tray stays available as a background companion: clicking focuses the native window; pending Hub attention items update the tray badge and emit native OS notifications with deep-link navigation.
  - Strict Agent vs Hub profile isolation is preserved in Dart state managers, API clients (`/api/*` vs `/api/hub/*`), and vault UI.
- **Hub Mode (Secretary Chat):**
  - **Left sidebar (240 px):** Registered workspaces (each = 1 Secretary, `+ New Workspace` folder picker), Secretary conversation threads (`+ New Chat`, delete with confirmation), bottom footer with Attention pill and Workspace Settings button.
  - **Center reading pane (centered max-width column, Gemini/Codex/Claude Desktop style):**
    - Streaming chat with the workspace Secretary (`Orchestrator`).
    - Inline collapsible **Worker Activity Cards** when ephemeral workers spawn (shows `worker_type`, state, elapsed time, cost; expands to summary, modified files, and worker transcript).
    - Inline **Action Cards** directly in the stream for tool approvals, escalated questions, permission ceiling requests, and env secret requests.
    - Clean bottom composer with multiline input, attachments, slash commands (`/new`, `/compact`, `/rewind`, `/cancel`, `/model`), and model/effort pill.
  - **Attention drawer:** Unified filtered list across workspaces mirroring inline cards.
  - **Workspace Settings modal (secondary, 4 tabs):** `General & Model` (instructions, default provider/model/effort, budget, start/stop/reset/delete with confirmation), `Schedules` (cron CRUD targeting `orchestrator` or any `worker_type`), `Memory` (view/edit/pin/compact/delete grouped by `Workspace Brain` and each `worker_type`), `Integrations & Trust` (MCP + OAuth, custom tools, connectors, env secrets, working dirs, explicit trust approvals).
- **Agent Mode (TUI-Style Workbench):**
  - Keyboard-driven layout matching [tui-design.md](tui-design.md): collapsible left session rail, streaming transcript (`comrak` AST markdown + syntax highlighting via FRB), collapsible thinking/tool/subagent cards, unified diff previews, clickable file paths, per-turn rewind/fork with confirmation.
  - Compact composer with `/` slash-command autocomplete (from `meerai-client-core` / `GET /api/commands`), `@` file mentions, attachments, `Mode (plan | ask | auto)` + `Model` + `Effort` strip, and `Esc` interrupt/steer.
  - Inline interactive Approval and Question cards mirroring TUI `y / t / a / n` actions.
  - Slide-over utility drawers (keyboard shortcuts + header icons): Git Diff + stage/unstage, Context & Token breakdown, Workspace Memory, MCP Auth, Active Runs, Providers/Settings.

## 5. Requirements

| ID | Requirement | Priority | Phase | Evidence / Gap |
| :--- | :--- | :--- | :--- | :--- |
| `R1` | Archive Agent web UI, Hub classic UI, Hub Flow Board, `meerai-web-core`, `meerai-web-bindgen`, `build-web.py`, and `board.rs` under `archive/` | NEED | 1 | Gap: active in `crates/` and `Cargo.toml` |
| `R2` | Extract pure-Rust `comrak` markdown, syntax highlighting, and command helpers into `crates/meerai-client-core` | NEED | 1 | Gap: lives in Wasm-focused `meerai-web-core` |
| `R3` | Remove compile-time SPA embedding from `meerai-web` so `meerai daemon` builds without Node/pnpm/Wasm | NEED | 1 | Gap: `crates/meerai-web/build.rs` embeds `target/web` |
| `R4` | Add `GET /api/commands` backed by `meerai-commands` and remove `seed_starter_workers` | NEED | 1 | Gap: commands exposed only via Wasm; seeding creates persistent workers |
| `R5` | Migrate SQLite to v19: `hub_agents` (`worker_type`, `lifecycle`, `idle_ttl_secs`, `terminated_at_ms`, `Terminated` state, partial unique name index), nullable `hub_triggers.agent_id` + `workspace` + `target_worker_type`, and `project_memories.scope` | INSIST | 2 | Gap: schema v18 has persistent workers and flat memory |
| `R6` | Spawn Hub workers only on demand by `worker_type`; auto-terminate delegated workers after idle TTL (default 300 s) and scheduled workers immediately after terminal run state without killing parked workers | INSIST | 2 | Gap: workers persist indefinitely |
| `R7` | Isolate persistent memory per `worker_type` (`MemoryScope::WorkerType`) with explicit `memory-*` read/write (including read-only file workers per Q6) and auto-distillation on termination, while preserving `MemoryScope::Workspace` | INSIST | 2 | Gap: `project_memories` keys only by `project_root` |
| `R8` | Update `ORCHESTRATOR_INSTRUCTIONS` for ephemeral `worker_type` delegation and keep `PolicyEngine::plan` unchanged | INSIST | 2 | Gap: prompt assumes persistent roster |
| `R9` | Add opt-in Bearer API token auth (`api_token` keychain slot, SHA-256 hashed, isolated backoff) and opt-in `cors_allowed_origins` (`https://` only, `OPTIONS` preflight) with fail-closed defaults | INSIST | 3 | Gap: `OPTIONS` returns `405`; no CORS or Bearer token |
| `R10` | Create external `meerai-desktop/rust/` `flutter_rust_bridge` v2 crate exposing `meerai-web-protocol` types and `meerai-client-core` markdown/highlighting/commands (zero FRB/Dart in root workspace) | NEED | 4 | Gap: no FRB bridge; hand-written Dart JSON only |
| `R11` | Build resilient HTTP/SSE client in `meerai-desktop` (multi-line `data:`, `Last-Event-ID`, configurable local/remote URL, `Origin` + auth headers) | NEED | 4 | Gap: `daemon_client.dart` covers 5 localhost routes |
| `R12` | Convert `meerai-desktop` into a visible two-mode shell (`Agent` \| `Hub`) with automatic daemon bootstrap, Settings/Vault modal, tray companion, and native OS notifications | NEED | 4 | Gap: `main.dart` hides window into 4-tab settings |
| `R13` | Implement Flutter **Hub Mode** (Secretary chat, inline ephemeral worker cards, inline approval/question/env cards, Attention drawer, Workspace Settings modal with `worker_type` schedules and scoped memory) | NEED | 5 | Gap: no Hub UI in Flutter |
| `R14` | Implement Flutter **Agent Mode** (TUI-parity coding workbench, markdown/diffs via FRB, slash commands, `@` mentions, approvals, utility drawers) | NEED | 6 | Gap: no Agent UI in Flutter |
| `R15` | Package `.dmg`, `.msi`, and `.AppImage` bundling headless `meerai` sidecar + FRB native library, with CI gating for Rust, FRB, and Flutter | NEED | 6 | Gap: packaging bundles Wasm-built CLI without FRB lib |
| `R16` | Preserve strict Agent/Hub profile isolation, tighten-only project rules, destructive-action confirmations, and update owning docs + `threat-model.md` | INSIST | All | Baseline exists; must hold through all phases |

## 6. Phased Plan & Acceptance Criteria

### Phase 1 — Archive Web UIs, Extract `meerai-client-core`, and Decouple Headless Daemon

- **Scope:** Move retired web files into `archive/` with `archive/README.md`; create `crates/meerai-client-core`; remove static SPA embedding from `meerai-web`; drop `board` and `seed-workers` routes; add `GET /api/commands`; update `Cargo.toml`, `scripts/check-crate-boundaries.py`, `Makefile`, and `.github/workflows/{ci,release,release-desktop}.yml`.
- **Surfaces touched:** `archive/`, `crates/meerai-client-core`, `crates/meerai-hub`, `crates/meerai-web`, `crates/meerai-web-protocol`, `meerai-cli`, `Cargo.toml`, `scripts/check-crate-boundaries.py`, `Makefile`, `.github/workflows/`.
- **Deferred:** Schema v19, ephemeral worker runtime, CORS/Bearer auth, FRB bridge, Flutter screens.
- **Done condition:** `make verify` passes and `cargo build -p meerai-cli --features web` succeeds with zero Node/pnpm/Wasm toolchain installed.

**Acceptance criteria:**

- **AC-1 — Archived web UI excluded from active builds:**
  Given the archived files exist under `archive/`, when `cargo metadata --no-deps`, `scripts/check-crate-boundaries.py`, and `cargo build -p meerai-cli --features web` run without Node, pnpm, or `wasm32-unknown-unknown`, then all succeed with zero errors and `archive/` is not part of the workspace.
  Failure: Any build or CI step fails looking for `meerai-web/app`, `meerai-web-core`, or `target/web`.
- **AC-2 — Headless API daemon serves JSON without embedded SPA:**
  Given `meerai daemon start`, when `GET /api/health` and `GET /api/commands` are requested with valid auth and `Host`, then both return `200` JSON (`GET /api/commands` matches `meerai-commands::COMMANDS`) and `GET /` returns `404` with no HTML SPA served.
  Failure: `GET /` serves legacy HTML or `/api/commands` is missing or inconsistent with `meerai-commands`.

### Phase 2 — Hub Kernel v2: Ephemeral Workers, Scheduled Spawn-Terminate, and Per-Worker-Type Memory

- **Scope:** Add `crates/meerai-store/src/v19.sql`, `MemoryScope`, `HubAgentState::Terminated`, `HubAgentLifecycle`, partial unique name index, nullable `hub_triggers.agent_id`, on-demand spawning in `hub-assign` and `HubScheduler`, idle TTL reaper, termination summary distillation, dirty-worktree guard, `GET /api/hub/worker-types`, scoped memory routes, `POST /api/hub/agents/<id>/terminate`, and `ORCHESTRATOR_INSTRUCTIONS` update.
- **Surfaces touched:** `crates/meerai-store`, `crates/meerai-agents`, `crates/meerai-core`, `crates/meerai-engine`, `crates/meerai-hub`, `crates/meerai-web-protocol`, `crates/meerai-web`.
- **Deferred:** Remote CORS/Bearer auth, Flutter UI.
- **Done condition:** `make verify` passes including new unit/integration tests covering `AC-3` through `AC-5`.

**Acceptance criteria:**

- **AC-3 — On-demand ephemeral worker spawn, idle TTL termination, and history preservation:**
  Given a newly created workspace, then only 1 `hub_agents` row (`orchestrator`) exists. When the Orchestrator assigns work to `worker_type: "explorer"`, then 1 ephemeral `explorer-*` worker spawns, executes, finishes its run, stays resumable until `idle_ttl_secs` expires (or explicit terminate), and then transitions to `state = terminated` with its `SessionRegistry` session closed while its `hub_runs` and `usage_ledger` rows remain readable.
  Failure: Starter workers are seeded automatically, the live session leaks after TTL, or `hub_runs` rows disappear on termination.
- **AC-4 — Scheduled worker spawns, parks safely if needed, and terminates immediately:**
  Given a trusted cron targeting `worker_type: "reviewer"`, when the cron fires, then a fresh `reviewer-*` worker spawns (`lifecycle = scheduled`, `idle_ttl_secs = 0`), executes, and transitions to `terminated` immediately on terminal state. If the run parks on approval/question, the worker remains alive until resolved and terminates immediately after completion.
  Failure: The worker terminates while `parked`, remains `active` after completion, or requires a pre-existing persistent worker row.
- **AC-5 — Per-worker-type memory isolation and read-only worker safety:**
  Given an `explorer` worker saves `"Auth lives in auth.rs"` (or auto-distills on termination), when a new `explorer` spawns later, then it receives that memory in its `WorkerType("explorer")` scope, while a spawned `implementer` does not receive it unless explicitly queried. `explorer` still cannot edit files, run shell commands, or access network, and `PolicyEngine::plan` remains hard read-only.
  Failure: Cross-type memory leaks by default, `explorer` gains non-memory write authority, or `PolicyEngine::plan` allows any write.

### Phase 3 — Remote-Access Hardening for Future External Web Clients

- **Scope:** Add `cors_allowed_origins` and Bearer `api_token` auth slot (`meerai daemon secret --slot api_token`) with SHA-256 in-memory hashing, constant-time compare, isolated failure backoff, strict `OPTIONS` preflight handling, and update [threat-model.md](threat-model.md) and [desktop-and-remote-access.md](desktop-and-remote-access.md).
- **Surfaces touched:** `crates/meerai-common`, `crates/meerai-web`, `meerai-cli`, `docs/threat-model.md`, `docs/desktop-and-remote-access.md`.
- **Deferred:** External web client implementation itself.
- **Done condition:** `cargo test -p meerai-web -p meerai-common -p meerai-cli` passes covering `AC-6`.

**Acceptance criteria:**

- **AC-6 — Fail-closed CORS and Bearer token authentication:**
  Given `exposure: local_tunnel`, `cors_allowed_origins: ["https://remote.example.com"]`, and a configured `api_token`, when a cross-origin request arrives from `https://remote.example.com` with `Authorization: Bearer <token>`, then `OPTIONS` preflight and `POST` succeed with exact `Access-Control-Allow-Origin: https://remote.example.com`. Requests from unlisted origins return `403`, invalid tokens return `401` without locking out Basic/JWT auth, and empty `cors_allowed_origins` emits zero CORS headers and returns `405` on `OPTIONS`.
  Failure: Wildcard `*` is emitted, `Host` validation is bypassed, or weak/default tokens are accepted outside `LocalOnly`.

### Phase 4 — Flutter App Foundation and `flutter_rust_bridge` Bridge

- **Scope:** Scaffold `meerai-desktop/rust/` (outside root Cargo workspace) using `flutter_rust_bridge` v2 over `meerai-web-protocol` and `meerai-client-core`; add Dart resilient HTTP/SSE client supporting local daemon and remote `https://` target; convert `meerai-desktop` into a visible two-mode shell (`Agent` | `Hub`) with daemon auto-bootstrap, Settings/Vault modal, tray companion, and native OS notifications; add Rust/FRB/Flutter CI gating.
- **Surfaces touched:** `meerai-desktop/rust/`, `meerai-desktop/lib/{main,daemon,shell,ui}/`, `meerai-desktop/pubspec.yaml`, `.github/workflows/ci.yml`.
- **Deferred:** Full Hub Secretary chat views and full Agent workbench views.
- **Done condition:** `make desktop-test` and FRB codegen/check pass covering `AC-7`.

**Acceptance criteria:**

- **AC-7 — Visible two-mode launch, daemon bootstrap, and FRB parity:**
  Given a fresh launch of `meerai-desktop`, then the main window opens immediately, starts or attaches to `meerai daemon`, renders the `Agent | Hub` mode switcher, decodes daemon JSON into FRB-generated Dart types without schema errors, reconnects SSE with `Last-Event-ID` after drop, and fires a native OS notification when a Hub approval event arrives while unfocused.
  Failure: The app boots hidden, fails to connect to an external `web.lock` daemon, or silently drops SSE events.

### Phase 5 — Flutter Hub Mode (Simple Secretary Chat)

- **Scope:** Implement Hub Secretary Chat: workspace rail, thread list, centered conversation timeline, inline collapsible ephemeral worker cards, inline approval/question/env action cards, Attention drawer, and 4-tab Workspace Settings modal (`General & Model`, `Schedules`, `Memory` by scope, `Integrations & Trust`), with confirmation dialogs on all destructive actions.
- **Surfaces touched:** `meerai-desktop/lib/features/hub/`, `meerai-desktop/test/`.
- **Deferred:** Agent workbench UI and release installer bundling.
- **Done condition:** `make desktop-test` passes widget and controller tests covering `AC-8`.

**Acceptance criteria:**

- **AC-8 — Secretary chat drives ephemeral workers and inline approvals end-to-end:**
  Given a Hub workspace in `meerai-desktop`, when the operator messages the Secretary and it spawns an `implementer` worker that requests a tool approval, then an inline worker card and inline approval card appear inside the Secretary chat; clicking Approve resumes the worker, updating the card live, and the worker terminates after completing (or idle TTL). Deleting a workspace or thread prompts for explicit confirmation before mutating.
  Failure: Approvals are reachable only outside the chat flow, worker transcripts cannot be inspected from the card, or destructive actions execute without confirmation.

### Phase 6 — Flutter Agent Mode (TUI-Style Workbench) and Release Packaging

- **Scope:** Implement keyboard-first Agent Mode (session rail, FRB `comrak` markdown + syntax highlighting, tool/diff/subagent cards, inline approvals/questions, slash-command autocomplete, `@` mentions, model/effort/mode strip, slide-over Diff/Context/Memory/MCP/Runs drawers); update `.dmg`, `.msi`, `.AppImage` scripts to bundle the FRB native library alongside the headless `meerai` sidecar; update owning docs ([architecture.md](architecture.md), [agent-vs-hub.md](agent-vs-hub.md), [hub.md](hub.md), [desktop-and-remote-access.md](desktop-and-remote-access.md), [threat-model.md](threat-model.md), `README.md`).
- **Surfaces touched:** `meerai-desktop/lib/features/agent/`, `meerai-desktop/packaging/`, `.github/workflows/release-desktop.yml`, `docs/`, `README.md`.
- **Deferred:** External remote web app UI (separate repo/initiative).
- **Done condition:** `make verify`, `make desktop-test`, and desktop release builds pass covering `AC-9` and `AC-10`.

**Acceptance criteria:**

- **AC-9 — TUI-parity Agent workflow in Flutter:**
  Given Agent mode in `meerai-desktop`, when an operator opens a workspace, sends a prompt, uses `/` autocomplete, approves a file edit (`y`/`t`/`a`/`n` semantics), inspects and stages a diff in the Diff drawer, and rewinds a turn after confirmation, then behavior matches `meerai-tui` over the shared host protocol with Agent and Hub profiles isolated.
  Failure: Agent mode reads Hub vault/sessions or misses destructive-action confirmation.
- **AC-10 — Standalone packaged installers run with zero external toolchain:**
  Given a built `.dmg`, `.msi`, or `.AppImage`, when installed and launched on a clean target OS without Rust, Node, pnpm, or Wasm installed, then the bundled FRB native library loads and the bundled headless `meerai` daemon starts cleanly.
  Failure: Missing dynamic library, failed codesign/load path, or startup dependency on web assets.

## 7. Impact Analysis

| Area | Impact |
| :--- | :--- |
| **Tenancy / authorization** | Remains single-operator. Adds opt-in Bearer `api_token` and `cors_allowed_origins` for future external web clients; fail-closed by default. |
| **Entitlements** | None. |
| **Offline / local-first** | Local daemon + Flutter app run fully offline except calls to configured LLM providers and optional remote origins. |
| **Data lifecycle** | Additive SQLite v19 migration (`DEFAULT 'workspace'` on `project_memories`, `hub_agents` table rebuild keeping all rows/FKs, nullable `hub_triggers.agent_id`). Terminated workers retain run history until `run_retention_days` prunes both runs and orphaned terminated rows. |
| **Contracts** | Removes `/api/hub/workspaces/board` and `/api/hub/workspaces/seed-workers`; adds `/api/commands`, `/api/hub/worker-types`, `/api/hub/agents/<id>/terminate`, scoped memory params, and `worker_type` on crons/triggers. `SessionEvent` and `AgentEvent` remain backward-compatible. |
| **Surfaces** | Archives web SPA, `meerai-web-core`, `meerai-web-bindgen`, `build-web.py`, `board.rs`. Updates `meerai-store`, `meerai-agents`, `crates/meerai-core`, `meerai-engine`, `meerai-hub`, `meerai-common`, `meerai-web`, `meerai-web-protocol`, `meerai-cli`, new `meerai-client-core`, `meerai-desktop/` + `meerai-desktop/rust/`, `Makefile`, CI/release workflows, and docs. `meerai-tui` remains untouched with zero Hub dependency. |
| **Localization** | None (English only). |
| **Failure states** | Explicit states for daemon boot failure, SSE disconnect/resync, parked scheduled worker, dirty worktree preserved on termination, auto-distillation budget fallback, invalid Bearer token (`401`), disallowed CORS origin (`403`), and missing FRB native library. |
| **Observability** | Audit log records `worker_spawned` and `worker_terminated` (reason: `scheduled_complete`, `idle_ttl`, `stopped`, `startup_reconcile`); `GET /api/daemon/status` reports active ephemeral worker count, enabled auth modes, and CORS origins (never secrets). |
| **Rollout** | Sequential phases: archive web UI -> v19 kernel -> remote hardening -> FRB + shell -> Hub mode -> Agent mode + installers. Rollback before Phase 2 uses the `archive/` snapshot and standard git revert; Phase 2 DB backup recommended before running v19 migration on existing Hub databases. |
| **Support** | `Status & Logs` tab and `meerai daemon status` display active sessions, ephemeral worker counts, auth modes, CORS origins, and recent logs. |

## 8. Non-Goals and Invariants

### Non-goals

- Multi-user authentication, RBAC, or multi-tenant SaaS hosting.
- Embedding a React WebView inside Flutter.
- Adding Dart, Flutter, or `flutter_rust_bridge` dependencies to the root Cargo workspace.
- Rebuilding the Hub Flow Board canvas or 6-tab enterprise console in Flutter.
- Moving orchestration, policy, memory, vault, or scheduling logic into Dart.
- Building the future external remote web app (e.g., Antigravity) inside this initiative.

### Invariants

- **History is authoritative:** Never hard-delete `hub_agents` rows while `hub_runs` reference them; never rewrite `session_events`.
- **`PolicyEngine::plan` stays unconditionally read-only:** Worker-type memory writes for read-only file workers use structural tool/root/network isolation under `approval_mode = "ask"` (Q6).
- **Agent and Hub profiles stay isolated:** Separate config dirs, SQLite databases, credential vaults, session registries, and API route namespaces.
- **`meerai-tui` keeps zero Hub dependency:** Verified by `scripts/check-crate-boundaries.py`.
- **No secret exposure:** API keys, OAuth tokens, webhook tokens, and `api_token` values never enter logs, DTOs, `server.yml`, or Flutter persistent storage.
- **Explicit confirmation for destructive actions:** Deleting workspaces, deleting threads, resetting workspaces, resetting vaults, and rewinding turns confirm explicitly in Flutter matching TUI semantics.

## 9. Pitfalls and Verification Checklist

| Pitfall | Mitigation |
| :--- | :--- |
| `ON DELETE CASCADE` deletes `hub_runs` when deleting a worker | Soft-terminate (`state = 'terminated'`); prune only together with expired runs under `run_retention_days`. |
| Global `UNIQUE(name)` on `hub_agents` breaks repeated ephemeral spawns | Rebuild table in `v19.sql` with partial unique index `WHERE state != 'terminated'` scoped to `workspace`. |
| `MemoryToolset::with_read_only(true)` blocks `explorer`/`planner`/`reviewer` memory writes | Decouple `MemoryToolset` write gate from filesystem read-only mode via Q6 structural isolation. |
| Scheduled worker terminated while `parked` awaiting approval | Trigger teardown strictly on terminal run states (`Done`, `Failed`, `Cancelled`, `Interrupted`), never `Parked`. |
| Dirty `GitWorktree` lost on worker termination | Check git status before worktree cleanup; keep dirty worktrees and notify the Orchestrator. |
| `check-crate-boundaries.py` fails after archiving `meerai-web-core` | Update `scripts/check-crate-boundaries.py` in the same Phase 1 change to drop `meerai-web-core` and add `meerai-client-core`. |
| FRB native library missing or unsigned in packaged desktop installers | Update macOS/Linux/Windows packaging scripts to bundle and sign the compiled `meerai-desktop/rust` library alongside `meerai`. |

**Verification commands per phase:**

- Phase 1: `make verify` and `cargo build -p meerai-cli --features web` (without Node/pnpm/Wasm).
- Phase 2: `make verify` plus `cargo test -p meerai-store -p meerai-agents -p meerai-engine -p meerai-hub` and `make prompt-lint`.
- Phase 3: `cargo test -p meerai-common -p meerai-web -p meerai-cli`.
- Phase 4–5: `make desktop-test` plus FRB codegen/cargo check in `meerai-desktop/rust/`.
- Phase 6: `make verify`, `make desktop-test`, and platform installer build verification.
