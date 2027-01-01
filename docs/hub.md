# Agent Hub

Design, contract, and implementation specification for `meerai-hub`: a standalone local hub engine mounted by the daemon (`meerai-daemon`, formerly `meerai-web`) under `/api/hub/` that supervises a flat 2-level team per workspace (one active orchestrator/secretary plus subordinate ephemeral or scheduled workers) without a terminal attached.

| | |
| --- | --- |
| **Status** | Hub v2 implemented: persistent Assistant (Secretary) orchestrator, ephemeral and scheduled workers, `worker_type:<id>` memory, soft termination preserving history, delegation hardening (Phases 1–5), autonomous kernel (Phase A, schema v8+), and chat-first UI in `meerai-desktop` (`Workspace & Team` modal). Legacy browser SPA and Hub Flow Board (`meerai-web`, `meerai-web-core`, `board.rs`) retired in favor of headless `meerai-daemon` + `meerai-client-core` + `meerai-desktop`. |
| **Audience** | Maintainers of `meerai-hub`, `meerai-daemon`, `meerai-engine`, `meerai-agents`, `meerai-session`, `meerai-store`, `meerai-mcp`, `meerai-client-core`, `meerai-cli`, `meerai-desktop`, and security reviewers. |
| **Scope** | `meerai-hub` engine (no socket, no lock, `HubEngine::dispatch`), mounted at `/api/hub/` and `/mcp`; Agent vs. Hub profile isolation and `<workspace>/.meerai/` rules; store schema `v3`–`v26` (`v8` ops, `v10` env vault, `v11` network, `v12` MCP cache, `v13` ingress/depth, `v15` audit, `v16` signals/hold, `v17` connectors, `v19` ephemeral workers & typed memory, `v23` `auto_commit`); delegation hardening; UI attention model & Desktop v2 architecture; `"hub"` in `meerai-mcp` `RESERVED_SERVER_NAMES`. `meerai-tui` has zero hub code or deps. |
| **Related** | [architecture.md](architecture.md) · [harness-spec.md](harness-spec.md) · [harness-internals.md](harness-internals.md) · [hub-connectors.md](hub-connectors.md) · [studio.md](studio.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [design-tokens.md](design-tokens.md) · [tui-design.md](tui-design.md) · [threat-model.md](threat-model.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Overview

`meerai-hub` is a scheduler, dispatcher, and supervisor over the existing `SessionRegistry`, worker, session log, compaction engine, and `PolicyEngine`. It adds durable identity, task tracking, time, inbound/lifecycle events, and idle compaction orchestration — without adding a second turn loop, approval path, or cost model.

```mermaid
flowchart TB
  Op["Operator (meerai-desktop / Basic or Bearer auth)"] --> Server["meerai daemon / web (127.0.0.1)\n/api/hub/* · /mcp · web.lock"]
  Relay["Tunnel / Relay\n(Bearer or HMAC-SHA256)"] --> Hooks["POST /api/hub/hooks/{id}"]
  Server --> Engine["meerai-hub (HubEngine)\nscheduler · dispatcher · supervisor"]
  Hooks --> Engine
  subgraph WS["Workspace (flat 2-level org)"]
    Orch["Level 1: Orchestrator\n(auto · hub-* tools · hub-ops)"]
    W1["Level 2: Worker A\n(shared_lock / git_worktree)"]
    W2["Level 2: Worker B\n(support / content / readonly)"]
    Orch -- "hub-assign / hub-amend" --> W1
    Orch -- "hub-assign / hub-amend" --> W2
    W1 -. "chain wake-up\n(lossless lifecycle)" .-> Orch
    W2 -. "chain wake-up\n(lossless lifecycle)" .-> Orch
  end
  Engine --> WS
  WS --> Reg["SessionRegistry + SQLite (hub/meerai.db)"]
```

- **Done condition:** Daemon starts with no session, survives client disconnects and restarts, serves loopback-only `127.0.0.1` (with opt-in remote access hardened per [§6.4](#64-headless-daemon-remote-access-and-flutter-desktop-v2)), lets each workspace orchestrator manage/schedule/monitor/recover workers with lossless lifecycle wake-ups and stall detection, fires scheduled/keyed webhook runs unattended, compacts long threads non-destructively, holds approvals/questions durably, enforces spend/write/concurrency bounds, requires zero changes to `meerai-tui`, and passes `make verify`.
- **Non-goal alignment:** Loopback-only by default, single-operator, in-process `tokio` tasks over `SessionRegistry`, no compiled-in chat-bot SDKs (external channels connect via generic webhooks, MCP, and `hub_v1` connectors).
- **Studio boundary:** Hub (`meerai-hub`, `/api/hub/*`, `hub_*`) owns background autonomous ops. Interactive creative/AI production belongs to isolated **Studio** (`meerai-studio*`, `/api/studio/*`, `studio_*`, [studio.md](studio.md)). Mutual `FORBID` in `scripts/check-crate-boundaries.py`; shared plumbing lives only in neutral lower crates.

### 1.1 Autonomous Kernel Split

Hub separates a **thin domain-agnostic kernel** inside `meerai` from an **integrator-built workspace layer**:

| Layer | Owns | Examples |
| --- | --- | --- |
| **`meerai` Core Kernel** (`meerai-hub`, `meerai-store`, `meerai-engine`) | Primitives a worker cannot enforce on itself: identity, workspace isolation, policy, rolling spend caps, encrypted secrets, scheduling, webhook ingress/dedup, durable ops state, operator channels | `PolicyEngine`, OS sandbox, `vault_secrets`, `HubCostWindow`, `ScheduleSpec` timezones, `hub_escalated_questions`, `hub_ingress`, `hub_signals`, `hub_audit`, `HubConnectorRuntime` |
| **Integrator-Built Workspace Layer** (`<workspace>/.meerai/*`) | Department, product, and external SaaS capabilities built by `integrator` workers or the operator without editing `meerai` | Playwright/browser MCP, Stripe/Shopify/Meta/CRM/Linear/GitHub/media MCPs, `.meerai/tools/*.yml`, webhook relays, `.meerai/skills/*/SKILL.md`, `.meerai/agents/*.md`, `.meerai/hub.yml` |

Design rules:
1. **No platform/SaaS SDKs in `meerai`.** External tools connect via MCP (`.meerai/mcp.json`) or sandboxed scripts (`.meerai/tools/*.yml`).
2. **One reachability exception:** Because the daemon is loopback-only (`127.0.0.1`), outbound-only per-workspace **channel connectors** (long-polling) live in the kernel for notifications and approval/question decisions without opening an inbound port.

## 2. Agent Mode vs. Hub Mode

In daemon/web mode, Agent and Hub runtimes boot side by side via [`crates/meerai-engine/src/runtime.rs`](../crates/meerai-engine/src/runtime.rs) and [`crates/meerai-engine/src/hub.rs`](../crates/meerai-engine/src/hub.rs) behind a single `ServeAuth` gate, with separate config dirs, SQLite DBs, vaults, session registries, and discovery rules.

```mermaid
flowchart TB
  subgraph Profiles["Isolated Runtime Profiles"]
    A["Agent\nmeerai/ · meerai.db\nMEERAI_*"]
    H["Hub (meerai-hub)\nmeerai/hub/ · hub/meerai.db\nMEERAI_HUB_*"]
    S["Studio (meerai-studio*)\nmeerai/studio/ · studio/meerai.db\nMEERAI_STUDIO_*"]
  end
  H -. "FORBID" .- S
  A --> Core["Neutral Lower Crates\nSessionHost · PolicyEngine · HookEngine\nExecutionWorld · RoutingCoordinator · McpAuthService"]
  H --> Core
  S --> Core
```

### 2.1 Side-by-Side Comparison

| Dimension | Agent (`RuntimeProfile::Agent`) | Hub (`RuntimeProfile::Hub`) |
| --- | --- | --- |
| **Surfaces** | `meerai tui`, headless `meerai`, `meerai-desktop` (Agent mode) | `meerai-desktop` (Hub mode, Secretary chat); `meerai-tui` has zero `meerai-hub` dep |
| **Process & lock** | TUI multi-instance; daemon shares `web.lock` | Single-instance inside daemon (`web.lock`) |
| **Config root** | `<config_dir>/meerai/` | `<config_dir>/meerai/hub/` |
| **DB root** | `<data_dir>/meerai/meerai.db` (`MEERAI_DB_PATH`) | `<data_dir>/meerai/hub/meerai.db` (`MEERAI_HUB_DB_PATH`) |
| **Vault & passphrase** | `vault_secrets` (`providers`); `MEERAI_VAULT_PASSPHRASE` | `vault_secrets` (`providers`, `webhooks`, `mcp`, `env`); `MEERAI_HUB_VAULT_PASSPHRASE` |
| **Provider/model env** | `MEERAI_PROVIDER`, `MEERAI_MODEL` | `MEERAI_HUB_PROVIDER`, `MEERAI_HUB_MODEL` |
| **CLI targeting** | `meerai auth`, `meerai config` | `meerai auth --hub`, `meerai config --hub` |
| **Execution model** | Single session per tab; ad-hoc `subagent-run` | Flat 2-level team per workspace: 1 persistent Orchestrator + ephemeral/scheduled workers (`worker_type:<id>` memory), durable tasks, schedules, webhooks, inline approvals |
| **Approval modes** | User selects `plan`, `ask`, or `auto` per session | **Orchestrator**: locked to `auto` (optional **Delegate only** preset). **Workers**: `plan`, `ask`, or `auto` clamped to ceiling and `tool_profile` |
| **MCP discovery & trust** | Global `<config_dir>/meerai/.mcp.json` + project `<workspace>/.mcp.json`; SHA-256 trust prompt; tighten-only | Workspace-only `<workspace>/.meerai/mcp.json` + `<workspace>/.mcp.json`; auto-trusted on workspace create & Settings edits (pre-existing repos require explicit trust); creds in `vault_secrets` (`kind = 'mcp'`) |
| **Subagent & skill discovery** | Built-ins + `<config_dir>/meerai/{agents,skills}` + packs + `.meerai`/`.agents`/`.claude` | Built-ins + workspace-only `.meerai`/`.agents`/`.claude` (`load_workspace_only_definitions`); UI manages `.meerai/agents/*.md` and `.meerai/settings.yml` disables |
| **Tools & custom tools** | Built-in toolsets + trusted MCP | Built-in toolsets + sandboxed `.meerai/tools/*.yml` (`PermissionAction::Shell` / `EffectClass::Execute`, disabled in `plan`/`readonly`) + `disabled_tools` + `hub-*` + workspace-only pickers |
| **External working dirs** | Prompts for literal resource grant | Registered external dirs allow worker read/write without prompts; never scanned for discovery |
| **Hooks** | `<config_dir>/meerai/hooks.json` + trusted `<workspace>/.meerai/hooks.json` | `<config_dir>/meerai/hub/hooks.json` + trusted `<workspace>/.meerai/hooks.json` |
| **Instructions & memory** | Base prompt, `AGENTS.md`, `.meerai/instructions.md`, session memory | Same (scaffolds `.meerai/instructions.md` on init), plus per-agent instructions, `.meerai/prompts/orchestrator.md`, and runtime brief |

### 2.2 Shared vs. Isolated Boundaries

**Shared (from root crates and host):**
- **Built-in catalogs:** LLM catalog ([`crates/meerai-common/models.yml`](../crates/meerai-common/models.yml)), prompts ([`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs)), toolsets (`code-*`, `retrieval-*`, `lsp-*`, `web-*`, `skill-load`, `subagent-run`, `question-ask`), subagents (`explore`, `plan`, `build`, `review`, `research`, `general`), worker templates (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`, `support`, `content` in [`crates/meerai-hub/src/templates.rs`](../crates/meerai-hub/src/templates.rs)).
- **Core engine & security:** `SessionHost` turn loop, `PolicyEngine`, `HookEngine`, `ExecutionWorld` sandbox, `RoutingCoordinator`, JSONL session logs.
- **Host & auth:** Single `web.lock`, HTTP/SSE server, `ServeAuth` ([`crates/meerai-daemon/src/server/hub.rs`](../crates/meerai-daemon/src/server/hub.rs), formerly `meerai-web/src/server/hub.rs`); webhooks bypass `ServeAuth` only on `/api/hub/hooks/{id}`. Shared `Appearance`.
- **Env fallbacks:** Standard provider API key env vars (when vault lacks a key), connect-time `${VAR}` MCP expansion, `MEERAI_TRUST_PROJECT_HOOKS`.

**Strictly isolated ([`crates/meerai-common/src/profile.rs`](../crates/meerai-common/src/profile.rs)):**
- **Config & custom definitions:** `meerai/hub/` holds Hub `providers.yml` and `hooks.json`. Hub never reads Agent global `.mcp.json`, `agents/`, `skills/`, `providers.yml`, or packs.
- **Databases & vaults:** `meerai.db` vs. `hub/meerai.db` ([`crates/meerai-providers/src/secrets/vault.rs`](../crates/meerai-providers/src/secrets/vault.rs)). Hub **Connect providers** offers explicit **Copy keys from Agent vault** (`POST /api/hub/providers/copy-from-agent`) copying only missing API/OAuth entries; default models live per workspace (`POST /api/hub/workspaces/models`). Resetting one vault never affects the other.
- **Sessions:** Hub transcripts live under `<data_dir>/meerai/hub/sessions/`.

### 2.3 Runtime Mode and Studio Profile

- `meerai-hub` binds no socket, takes no lock, and ships no web assets.
- `meerai-engine` boots isolated `RuntimeProfile::Agent` (`meerai`) and `RuntimeProfile::Hub` (`meerai/hub`, `MEERAI_HUB_VAULT_PASSPHRASE`) runtimes.
- `meerai-daemon` (formerly `meerai-web`) enforces `web.lock` and mounts `/api/hub/*` behind `ServeAuth` (webhooks on `/api/hub/hooks/{id}` use trigger secrets only).
- `Alt+1`/`Alt+2` switches `Agent | Hub`. CLI: `meerai tui`, `meerai web` / `meerai daemon`, `meerai auth [--hub]`, `meerai config [--hub]`. No `meerai hub` command; zero hub code/deps in `meerai-tui`.
- **Third profile — Studio Mode:** **Studio** (`RuntimeProfile::Studio`, `studio/meerai.db`, `MEERAI_STUDIO_*`, `/api/studio/*`, `studio_*`, `meerai-studio*`) owns interactive creative and AI production ([studio.md](studio.md)). Neither Hub nor Studio inherits config, DB rows, or vault secrets from the other; `meerai-hub` and `meerai-studio*` carry mutual `FORBID` rules in `scripts/check-crate-boundaries.py`.

### 2.4 Workspace Layout and Discovery

```text
my-business/
  AGENTS.md                         # Standing rules (32 KiB cap)
  .mcp.json                         # Tighten-only MCP narrowing (SHA-256 trusted)
  .meerai/
    config.jsonc                    # Workspace defaults & crons (Hub-only)
    notifications.jsonc             # Per-workspace Hub run notification log
    mcp.json                        # Primary Hub-managed MCP config
    instructions.md                 # Extra instructions (loaded after AGENTS.md)
    settings.yml                    # Tighten-only ask/deny rules & caps
    hooks.json                      # Explicit-trust lifecycle hooks
    hub.yml                         # Optional team blueprint (explicit sync only)
    board.json                      # Legacy UI-only Flow Board layout (retired)
    tools/*.yml                     # Sandboxed custom tools (SHA-256 trusted)
    connectors/*.yml                # Channel connector manifests (secrets in vault)
    agents/<role>.md                # Role prompts + tighten-only permissions
    prompts/orchestrator.md         # Optional orchestrator prompt override
    prompts/workers/<id>.md         # Optional built-in worker prompt override
    skills/<name>/SKILL.md          # Read-only SOPs (8 KiB prompt index)
    bin/ & tmp/                     # Curated binary PATH & writable scratch
  knowledge/                        # FAQs, brand guide, code
```

| Path | Agent Mode | Hub Mode | Security Boundary |
| --- | --- | --- | --- |
| `AGENTS.md`, `.meerai/instructions.md` | Read (32 KiB cap) into system prompt | Same (incl. scoped `subdir/AGENTS.md`); starter `instructions.md` written on create | Read-only text; grants nothing |
| `.meerai/config.jsonc` | Ignored | Defaults (`default_provider`, `default_model`, `default_effort`, `default_temperature`, `budget`) and crons (`$schema`: `https://meerai.packvision.xyz/schemas/workspace-config.schema.json`) | Pre-existing crons stay `NeedsTrust` until SHA-256 trusted |
| `.meerai/notifications.jsonc` | Ignored | Per-workspace Hub run notification log (`v9` replaced `hub_notifications`) | Local operational log |
| `.meerai/mcp.json` | Ignored | Primary Hub-managed MCP config; wins over root `.mcp.json` | Auto-trusted on create/UI edits; creds in `vault_secrets` (`kind = 'mcp'`, [`crates/meerai-mcp/src/auth.rs`](../crates/meerai-mcp/src/auth.rs)) |
| `.mcp.json` | Loaded with global `.mcp.json`; SHA-256 trust prompt | Narrowed alongside `.meerai/mcp.json` | Tighten-only, SHA-256 trusted ([threat-model.md](threat-model.md) §2.10); `"hub"` reserved; `${VAR}` / `{env:VAR}` / `${VAR\|default}` connect-time only |
| `.meerai/settings.yml` | Tighten-only (`ask`/`deny`, step/token caps) | Same, plus UI persists `disabled_tools` and `disabled_subagents` | Drops `allow`, `approval_mode`, `providers`, `sessions` ([`crates/meerai-common/src/settings/merge.rs`](../crates/meerai-common/src/settings/merge.rs)) |
| `.meerai/agents/*.md` | Loaded with `.agents/`/`.claude/` after user/pack defs | Workspace-only (before `.agents/`/`.claude/`); UI manages CRUD | No `allow` rules; ignores `:` provider prefix in `model` |
| `.meerai/skills/<name>/SKILL.md` | Loaded with user/pack/fallback skills | Workspace-only (8 KiB prompt index); read via `skill-load` | Read-only; never executes scripts |
| `.meerai/hooks.json` | Trusted by path or `MEERAI_TRUST_PROJECT_HOOKS` | Loaded per workspace | **Never auto-trusted**; requires explicit operator trust |
| `.meerai/hub.yml` | Ignored | Orchestrator, workers, schedules, webhook placeholders | Never auto-imported; explicit SHA-256 **Import blueprint**; defaults `ask` (`plan` for `readonly`); clamped; no MCP/secrets/trust flags |
| `.meerai/tools/*.yml` | Ignored (Hub-only) | Managed via [`crates/meerai-common/src/workspace_tools.rs`](../crates/meerai-common/src/workspace_tools.rs); runs in `ExecutionWorld` ([`crates/meerai-engine/src/custom_tools.rs`](../crates/meerai-engine/src/custom_tools.rs)) as `custom-<id>` | `hub_trusted_tools` SHA-256; edits drop trust; `Shell`/`Execute` (or `External` for network); disabled in `plan`/`readonly`; no `code-shell` on `support`/`content` |
| `.meerai/connectors/*.yml` | Ignored | Channel manifests ([hub-connectors.md](hub-connectors.md)) | Secrets in `vault_secrets` (`kind = 'env'`); SHA-256 trusted; `PATH` includes `.meerai/bin/` + `<hub_data_dir>/bin/` |
| `.meerai/board.json` | Ignored | Legacy UI-only Flow Board layout (`base_sha256` optimistic lock) | Zero runtime authority |
| `.meerai/bin/` & `.meerai/tmp/` | Ignored | Curated binaries (`bun`, `uv`, `rg`, `just`) cached under `<data_dir>/meerai/hub/bin/` (`meerai-host::binaries`, isolated from Studio's `studio/bin/`); writable scratch (`TMPDIR`/`TEMP`/`TMP`/`UV_CACHE_DIR`/`BUN_INSTALL_CACHE_DIR`) in `.gitignore` | Writable agents get `.meerai/tmp/`; `readonly`/`plan` get `PATH` only. `hub-request_binary` / `hub-request_permission(kind="binary")` operator-only (`escalated`); `hub-list_binaries` read-only. Routes: `GET /api/hub/workspaces/binaries`, `POST /api/hub/workspaces/binaries/{install,remove}` (`403` for workers) |

**External Working Directories** (outside `<workspace>/`, registered as `Read` or `Edit`, attached per worker via **+ Pick External Dir**): let workers access external data and temp scripts without prompts. **Never scanned** for `.meerai/`, `.mcp.json`, agents, skills, hooks, custom tools, or `hub.yml`.

## 3. Baseline and Design Decisions

The 16 pre-hub gaps identified during initial design (missing lockfile/crate/reserved `"hub"`, no cron/webhook/agent/task model, blocking in-memory approvals/questions, per-request `RoutingCoordinator` limits, unused `usage_ledger.agent_id`, unbounded live transcript, `subagent-run` lifetime, `max_turn_secs`, static `plan_mode`, missing `SetBudget`, unconditional toolset registration, no idle compaction, silent pump exit / broadcast lag, `AcceptForSession` wiping global cap, no `external_thread_key` / least-privilege scoping) are closed by the phases in [§11](#11-phases-backlog-and-open-questions).

| ID | Decision | Key Rules / Parameters |
| --- | --- | --- |
| **Q1** | **Access & webhooks** | Single local operator on `127.0.0.1` with constant-time Basic auth (`Host`/`Origin`/`Content-Type` checks). Public webhooks arrive via operator tunnel/relay at `POST /api/hub/hooks/{id}`, authenticated by vault Bearer token or HMAC-SHA256. No TLS or multi-user identity in `meerai-hub` ([threat-model.md](threat-model.md) §2.13). |
| **Q2** | **Unattended approvals & questions** | **Park and page** (`parked_reason = approval \| question`); never auto-approve or auto-decline. Hub sessions set `HarnessConfig::max_turn_secs = 0` and enforce active-only `run_deadline_secs` via `AgentCommand::Cancel`. Parked runs release the `hub.max_concurrent_runs` slot and write lock. On restart, `running`/`parked` rows become `interrupted` (no silent mid-turn resume); resolving an interrupted item logs the decision and optionally enqueues a fresh `manual` continuation. |
| **Q3** | **Org shape** | **Flat 2-level org per canonical workspace:** at most 1 active `orchestrator` (Level 1) plus subordinate `worker`s (Level 2). Workers are top-level `SessionRegistry` sessions (not `SubagentBridge`), keeping grants isolated. No 3rd tier, no worker-to-worker spawn, no global meta-orchestrator. `MAX_LOOP_TURNS = 4` unchanged. |
| **Q4** | **Subordinate monitoring** | Event-driven **coalesced, metadata-only `chain` wake-ups** with `notify_manager` (`always` default for task templates; `on_exception` default for `support`/`content`; `never`). Stall watchdog tracks `last_event_at_ms` (`hub.stall_warn_secs` default `180 s`, `hub.progress_check_secs`). Depth capped at `hub.max_chain_depth` (default `10`); never self-chains. |
| **Q5** | **Subordinate `question-ask`** | **Manager-first with operator escalation.** `ApprovalRequested` always goes exclusively to the human Inbox. `QuestionAsked` parks (`parked_reason = question`) and wakes the workspace orchestrator (`hub-answer_question` or `hub-escalate_question` with `escalated: true`). Orchestrator questions or workspaces with no active orchestrator route directly to the operator Inbox. |
| **Q6** | **Workspace scope & links** | Canonical workspace paths (`fs::canonicalize`). Orchestrator controls only its own workspace (or descendants); cross-workspace reads/mutations return `403`. Cross-workspace messaging is **deny-all by default**; opt-in directed `hub_workspace_links` enable `hub-message_orchestrator` (capped at `hub.report_max_chars`, screened via `screen_untrusted_text`, bounded by `hub.max_chain_depth`, zero target authority). Workers never call it. Per-workspace host loading; untrusted hooks/MCP stay untrusted. |
| **Q7** | **Long-history compaction** | In-turn `high_watermark_pct = 75%` (`clear_old_tool_results = true`) + between-run idle compaction when usage ≥ `hub.idle_compact_watermark_pct` (default `60%`) or uncompacted turns ≥ `hub.compact_after_turns` (default `24`). Uses `AgentCommand::Compact` (cache-aware, non-destructive, `CompactionSummary` + `MemoryCapture`). Operational state survives compaction via injected `RuntimeContext` brief, `hub_agents.instructions`, pinned `project_memories`, and `SetTurnPinned`. Live RAM capped at `hub.live_window_entries`; older history paginates from SQLite. |
| **Q8** | **Crash recovery & `hub-continue`** | `SessionRegistry` emits synthetic `WorkerExited` on unexpected pump close and separates a lossless lifecycle channel from `ItemDelta`s. Startup records one pending `hub_restarted` signal per workspace with interrupted worker runs (injected into next orchestrator brief). `hub-continue` resumes `interrupted`/`cancelled`/`failed` runs on the same thread after `heal_dangling_tool_calls`. Read-only turns may auto-continue; `Write`/`Execute`/`External` turns require inspection (and optional `hub-rewind`) first. |
| **Q9** | **Concurrent write safety** | Default `shared_lock`: read-only, `support`, and Delegate-only Orchestrators run without a write lock; writers lock their effective writable directory set (disjoint dirs run in parallel, overlapping serialize). Opt-in `git_worktree` assigns a dedicated git worktree per write worker. |
| **Q10** | **External channels & profiles** | Outbound via MCP servers (`PermissionAction::Mcp`, `<server>/<tool>`). Inbound multi-customer conversations use keyed webhooks (`thread_key` → `(agent_id, external_thread_key)` session row, serialized per thread up to `agent.max_concurrency`). Untrusted payloads screened via `screen_untrusted_text`. Least-privilege `tool_profile` (`full \| content \| support \| readonly`), `allowed_tools_json`, tighten-only `permissions_yaml`. |
| **D4** | **Single Store** | One `meerai.db` per profile with forward migrations in `crates/meerai-store/src/schema.rs` (`v1` base, `v2` `sessions.provider`, `v3` hub tables, `v4` sampling + `hub_workspaces`/`hub_workspace_dirs`, `v5` drop `root_dir`, `v6` `capabilities_json` + `hub_permission_requests`, `v7` workspace default sampling, `v8` budgets/tz/escalated questions/webhook dedup, `v9` `.meerai/notifications.jsonc`, `v10` env vault, `v11` `network_policy_json`, `v12` `mcp_tool_cache`, `v13` `chain_depth` + `hub_ingress`, `v14` `dismissed_at_ms`, `v15` `hub_audit`, `v16` `hub_signals` + `dispatch_held`, `v17` connectors, `v19` ephemeral/scheduled workers & `project_memories.scope`, `v23` `auto_commit`). DB stays in app data dir; workspace config stays in derived `<workspace>/.meerai`. |
| **D5** | **Process shape** | Single-instance daemon (`$XDG_DATA_HOME/meerai/web.lock`), lightweight `tokio` tasks over `tokio::sync` and `SessionRegistry`, no actor framework. Removing a workspace requires deleting its agents first; the directory is never deleted. |
| **D6** | **Typed triggers** | Run origins: `manual \| schedule \| webhook \| chain` (`hub_triggers.kind` is `schedule \| webhook`). Triggers submit only prompt (+ optional `thread_key`), never model/mode/workspace/permissions/tools. |
| **D7** | **In-house scheduling** | Five-field cron and `every <n><s\|m\|h>` parsed in-house using `jiff` 0.2 (no new `cron` crate). |
| **D8** | **Threads are sessions** | `sessions` gains `agent_id` and `external_thread_key`; no `hub_threads` table. |
| **D9** | **Crate boundary** | `meerai-hub` is a pure-Rust engine crate with zero dependency on `meerai-tui`, `meerai-daemon`, `meerai-protocol`, `meerai-commands`, or archived `meerai-web`/`meerai-web-protocol`. |
| **D10** | **Workspace feeding & blueprint** | Automatic per-workspace discovery of `AGENTS.md`, `.meerai/{instructions.md,agents/*.md,skills/*/SKILL.md,settings.yml,hooks.json}`, `.mcp.json`. Optional `.meerai/hub.yml` applied only on explicit SHA-256-bound **Import blueprint**; imported agents default to `ask` (or `plan` for `readonly`), never `auto`; no MCP or secrets in `hub.yml`. |
| **V2-Q1** | **Web archival** | Retire embedded React SPA (`meerai-web/app`), `meerai-web-core`, `meerai-web-bindgen`, `build-web.py`, and `board.rs` out of the root Cargo workspace, boundary check, and CI. |
| **V2-Q2** | **Teardown timing** | `lifecycle = Scheduled` terminates immediately on terminal run state (`Done \| Failed \| Cancelled \| Interrupted`). `lifecycle = Ephemeral` uses idle TTL (`default_worker_idle_ttl_secs = 300`) or immediate `hub-worker_terminate`/`hub-stop`. Never terminate `Parked` workers. |
| **V2-Q3** | **Type memory** | Persistent `MemoryScope::WorkerType(type_id)` per worker type. Workers read/write explicitly via `memory-*` AND kernel runs budget-aware auto-distillation on termination (deterministic summary fallback if unavailable/budget-blocked). |
| **V2-Q4** | **Flutter/Rust split** | 100% of execution/state/policy/vault/sandbox/Hub lives in headless daemon over HTTP/SSE. Pure-Rust `comrak`, path links, highlighting, and `meerai-commands` live in `crates/meerai-client-core` (root workspace, no Wasm/FRB). External `meerai-desktop/rust/` (FRB v2, outside root workspace) exposes `meerai-protocol` + `meerai-client-core` to Dart. `GET /api/commands` serves future web clients. Supersedes prior "zero Rust FFI" clause in [desktop-and-remote-access.md](desktop-and-remote-access.md) Q4 for client types/markdown/commands only. |
| **V2-Q5** | **History preservation** | Soft-terminate (`state = 'terminated'`, `terminated_at_ms = now_millis()`), close live `SessionRegistry` sessions, remove clean `GitWorktree` dirs. Replace global `UNIQUE(name)` with partial `UNIQUE(workspace, name) WHERE state != 'terminated'`. Prune terminated rows only with expired runs under `run_retention_days`. |
| **V2-Q6** | **Read-only worker memory** | Keep `PolicyEngine::plan` unconditionally read-only. For `HubToolProfile::Readonly` workers (`explorer`, `planner`, `reviewer`), enforce structural isolation independently of `ApprovalMode::Plan`: omit write/shell/web/custom/MCP/ACP toolsets, `writable_roots = []`, `NetworkPolicy::Deny`, `approval_mode = "ask"`, default capability allowing `memory-*` scoped strictly to `MemoryScope::WorkerType(type_id)`. |
| **V2-Q7** | **Remote access** | Opt-in Bearer token (`Authorization: Bearer <token>`, OS keychain slot `api_token`, SHA-256 hashed in memory, constant-time compare, isolated `bearer_backoff`) + opt-in `cors_allowed_origins: Vec<PublicOrigin>` (`https://` only, default `[]` = fail-closed, no wildcard `*`). |
| **V2-Q8** | **Hub UI v2** | Replace 6-tab console + Flow Board with Secretary Chat: workspace/thread sidebar, centered chat with inline collapsible worker cards and inline approval/question/env cards, Attention drawer, and 4-tab Workspace Settings modal. |

## 4. Core Engine and Data Model

### 4.1 Data Model

Base schema in [`crates/meerai-store/src/migrations/v3.sql`](../crates/meerai-store/src/migrations/v3.sql), evolved through `v4`–`v26`:

```sql
CREATE TABLE hub_agents (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,           -- replaced by partial UNIQUE in v19
    workspace TEXT NOT NULL,             -- canonical workspace path
    agent_definition TEXT,
    instructions TEXT,
    provider TEXT,
    model TEXT,
    approval_mode TEXT NOT NULL,
    tool_profile TEXT NOT NULL DEFAULT 'full',            -- full | content | support | readonly
    allowed_tools_json TEXT,                              -- tighten-only JSON tool/MCP globs
    permissions_yaml TEXT,                                -- tighten-only PermissionRule list
    workspace_isolation TEXT NOT NULL DEFAULT 'shared_lock', -- shared_lock | git_worktree
    run_deadline_secs INTEGER NOT NULL,
    max_cost_usd REAL,
    max_concurrency INTEGER,
    role TEXT NOT NULL,                  -- orchestrator | worker
    managed_by TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    notify_manager TEXT NOT NULL DEFAULT 'always',        -- always | on_exception | never
    state TEXT NOT NULL,                 -- active | paused | terminated (v19)
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE UNIQUE INDEX hub_agents_one_active_orchestrator_per_workspace
    ON hub_agents(workspace) WHERE role = 'orchestrator' AND state = 'active';
CREATE INDEX hub_agents_by_workspace ON hub_agents(workspace, role, state);

CREATE TABLE hub_triggers (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE, -- nullable in v19
    kind TEXT NOT NULL,                  -- schedule | webhook
    spec TEXT NOT NULL,                  -- cron, interval, or trigger id; never a secret
    auth_mode TEXT NOT NULL DEFAULT 'bearer', -- bearer | hmac_sha256
    prompt TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    next_fire_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX hub_triggers_due ON hub_triggers(enabled, next_fire_ms);

CREATE TABLE hub_tasks (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    orchestrator_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    status TEXT NOT NULL,                -- open | in_progress | blocked | done | cancelled
    assigned_agent_id TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    active_run_id TEXT REFERENCES hub_runs(id) ON DELETE SET NULL,
    summary TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX hub_tasks_by_workspace ON hub_tasks(workspace, status, updated_at_ms DESC);

CREATE TABLE hub_runs (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    trigger_id TEXT,                     -- webhook hub_triggers(id) or .meerai/config.jsonc cron id (FK dropped v9)
    task_id TEXT REFERENCES hub_tasks(id) ON DELETE SET NULL,
    parent_run_id TEXT REFERENCES hub_runs(id) ON DELETE SET NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    prompt TEXT NOT NULL,
    origin TEXT NOT NULL,                -- manual | schedule | webhook | chain
    state TEXT NOT NULL,                 -- queued | running | parked | done | failed | cancelled | interrupted
    parked_reason TEXT,                  -- NULL | approval | question | env | permission
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER,
    last_event_at_ms INTEGER,
    est_cost_usd REAL,
    error TEXT
);
CREATE INDEX hub_runs_by_agent ON hub_runs(agent_id, started_at_ms DESC);
CREATE INDEX hub_runs_by_state ON hub_runs(state);

ALTER TABLE sessions ADD COLUMN agent_id TEXT REFERENCES hub_agents(id) ON DELETE SET NULL;
ALTER TABLE sessions ADD COLUMN external_thread_key TEXT;
CREATE INDEX sessions_by_agent ON sessions(agent_id, updated_at_ms DESC);
CREATE UNIQUE INDEX sessions_by_agent_thread_key
    ON sessions(agent_id, external_thread_key) WHERE external_thread_key IS NOT NULL;
CREATE INDEX usage_ledger_by_agent_time ON usage_ledger(agent_id, ts_ms);

CREATE TABLE hub_workspace_links (
    from_workspace TEXT NOT NULL,
    to_workspace TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (from_workspace, to_workspace),
    CHECK (from_workspace <> to_workspace)
);
```

Incremental migrations:
- **Durable ops state (`v8` / `v9`):** `v8` added `hub_escalated_questions` (persisting worker questions escalated via `hub-escalate_question` across restarts), `hub_notifications` (replaced in `v9` by `<workspace>/.meerai/notifications.jsonc`), `hub_webhook_dedup` (later superseded by `hub_ingress` in `v13` and dropped in `v16`), `hub_triggers.timezone`, and `cost_window` on `hub_agents`/`hub_workspaces`.
- **Env vault (`v10`):** `hub_env_entries` (`workspace`, `key`, `description`, `is_secret`, `is_set`) and `hub_env_requests` (`pending_user | pending_orchestrator | granted | denied | cancelled`). Values live encrypted in `vault_secrets` (`kind = 'env'`, `provider_id = "hub:env:<sha256(workspace)>:<KEY>"`). Granted `HubAgentCapabilities.env_vars` inject as `WorldCommand.injected_env` (`$VAR`) into `code-shell`, `sac-run_script`, and `.meerai/tools/*.yml`. Active non-readonly orchestrators inherit workspace env vars when their override list is empty; `hub-env_get` returns raw values only when `is_secret == false`.
- **Network sandbox (`v11`):** `hub_workspaces.network_policy_json` and `HubAgentCapabilities.network` (`deny`, `allowlist` via anchored host/host:port regexes in `AllowlistProxy`, or `allow_all`), clamped by orchestrator ceiling, always denied in `plan`/`readonly`, resolved live via `SharedNetworkPolicyResolver`. Blocked stderr/hints list hostnames and prompt agents to request whitelisting. Under `WorkspaceWrite`, Seatbelt/Bubblewrap default `UV_CACHE_DIR` and `BUN_INSTALL_CACHE_DIR` to writable temp subdirs unless overridden by `injected_env`.
- **MCP cache (`v12`), ingress (`v13`), audit (`v15`), signals/hold (`v16`), connectors (`v17`), auto-commit (`v23`):** `mcp_tool_cache`, `hub_runs.chain_depth`, `hub_ingress` (`kind`, `source_id`, `event_key`, `payload_hash`, `run_id`, `state`), `hub_runs.dismissed_at_ms`, `hub_audit`, `hub_signals`, `hub_workspaces.dispatch_held`, `hub_connector_*`, `hub_workspaces.auto_commit` (default `true`).
- **Hub v2 rebuild ([`crates/meerai-store/src/migrations/v19.sql`](../crates/meerai-store/src/migrations/v19.sql), following [`v9.sql`](../crates/meerai-store/src/migrations/v9.sql)):**
  - **`hub_agents`:** Adds `worker_type TEXT` (`NULL` for orchestrator), `lifecycle TEXT NOT NULL DEFAULT 'ephemeral'` (`orchestrator | ephemeral | scheduled`; existing orchestrators migrated to `'orchestrator'`), `idle_ttl_secs INTEGER` (`NULL`/`0` = immediate; `> 0` = idle TTL), `terminated_at_ms INTEGER`. Extends `HubAgentState` to `Active | Paused | Terminated`. Replaces global `UNIQUE(name)` with `CREATE UNIQUE INDEX hub_agents_active_name_per_workspace ON hub_agents(workspace, name) WHERE state != 'terminated';`. Preserves `hub_agents_one_active_orchestrator_per_workspace`.
  - **`hub_triggers`:** Nullable `agent_id TEXT` (`ON DELETE SET NULL`), adds `workspace TEXT` (backfilled from `hub_agents.workspace`) and `target_worker_type TEXT` (`"orchestrator"` or worker type id).
  - **`project_memories`:** Adds `scope TEXT NOT NULL DEFAULT 'workspace'` (`'workspace'` or `'worker_type:<type_id>'`) and index `project_memories_by_scope(project_root, scope, pinned DESC, updated_at_ms DESC)`. All `MemoryRepo` CRUD, `prompt_block`, compaction, and `project_memories_fts` joins filter by `(project_root, scope)`.
- **Webhook secrets:** `hub_triggers.spec` stores trigger id only. Secret lives in `vault_secrets` (`kind = 'webhook'`, `provider_id = "hub:webhook:<trigger_id>"`), checked with `subtle::ConstantTimeEq`. Hidden from `list_providers`/`auth list`; cleared and reported by `reset-vault`.

### 4.2 Daemon Lifecycle and Ephemeral Workers

1. **Startup:** Daemon acquires `web.lock`, opens the store, builds one `RoutingCoordinator` (no shared USD cap), initializes semaphore/write locks/dispatcher, and mounts `meerai_hub::HubEngine` at `/api/hub/`. No `meerai hub` command exists.
2. **Reconciler:** Marks `running`/`parked` `hub_runs` as `interrupted` (`"interrupted by hub restart"`); `heal_dangling_tool_calls` runs on next open. `queued` rows survive unless belonging to an orchestrator whose prior run on that session ended `interrupted`/`failed`/`cancelled` (then marked `interrupted`). Reconciles orphaned `Active` ephemeral/scheduled workers without live parked/queued runs. Records one pending `hub_restarted` signal per workspace with interrupted worker runs (injected into next orchestrator `RuntimeContext`; never auto-enqueues a wake-up).
3. **Scheduler & workspace JSONC:** Crons and workspace defaults live in `<workspace>/.meerai/config.jsonc` (`site/schemas/workspace-config.schema.json`; `next_fire_ms` in SQLite `hub_cron_runtime_state`); webhooks stay in `hub_triggers`; run notifications live in `<workspace>/.meerai/notifications.jsonc`. `hub_triggers.timezone` stores an IANA timezone validated with `jiff::tz::TimeZone::get` (default `UTC`); `ScheduleSpec::next_after_in_tz` computes DST-safe next cron fires. Pre-existing crons stay `NeedsTrust` until SHA-256 trusted. Tick loop prepares the thread (inside the worktree if `git_worktree`), advances `next_fire_ms`, and inserts `queued`. Disabled crons/paused agents advance `next_fire_ms` without queuing. Thread prep failure leaves the occurrence pending. `Supervisor` skips `chain` wake-ups on `Cancelled`, deduplicates `Parked` wake-ups per `HubParkedReason`, and rebuilds live worker `PolicyEngine` on next run if permissions changed.
4. **Dispatcher & supervisor:** Subscribes to `SessionRegistry`'s lossless lifecycle channel + stall watchdog:
   - Check `state == active`, rolling spend (agent + workspace caps), and `max_concurrency`.
   - Acquire `hub.max_concurrent_runs` permit + directory-scoped write lock (`shared_lock`) or worktree (`git_worktree`).
   - Open/create thread (`(agent_id, external_thread_key)`, rejecting `hub-ops` case-insensitively; manager `chain` wake-ups use internal `hub-ops`), `max_turn_secs = 0`, role/profile toolsets. Inject `RuntimeContext` brief for orchestrators.
   - Send one `SubmitPrompt` (never concurrent on same session), mark `running`, start active-only `run_deadline_secs` timer.
   - Lifecycle events: update `last_event_at_ms` (emit `stalled`/`progress_check` if silent); on `ApprovalRequested`/escalated `QuestionAsked` park, pause timer, release permit/lock, wake orchestrator if `notify_manager != never`; queue live inbox answers and re-acquire permit/lock before delivering; on `UsageUpdated` enforce rolling agent+workspace caps mid-run and track watermark; on `WorkerExited` mark `failed`, release permit/lock, wake orchestrator; on `TurnCompleted`/error finalize `hub_runs`, apply `notify_manager` coalesced `chain` wake-up, and run idle compaction check.
5. **Shutdown:** Ctrl-C or `POST /api/hub/stop` cancels active runs, awaits `SessionRegistry::shutdown_all`, and drains HTTP.

#### Ephemeral & Scheduled Worker Lifecycle (Hub v2)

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

- **Worker type vs. instance:** Built-in `DEFAULT_WORKER_TEMPLATES` (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`, `support`, `content`) or `<workspace>/.meerai/agents/<id>.md`. Instances are transient `hub_agents` rows named `<type>-<short_id>`. Workspace creation creates only the Orchestrator (no starter worker seeding).
- **Delegated (`hub-assign` / `hub-run_worker`):** Accepts `worker_type`, `prompt`, optional `task_id`, `capabilities`, `isolation`, `idle_ttl_secs` (default `300`). `hub-worker_terminate` stops idle workers early.
- **Scheduled (`.meerai/config.jsonc`):** `WorkspaceCronConfig.worker_type: Option<String>` (deprecated `agent` fallback logs warning) targets `"orchestrator"` or spawns a fresh `Scheduled` worker (`idle_ttl_secs = 0`).
- **`HubRunner::terminate_worker`:** (1) cancel queued runs; (2) distill summary to `worker_type:<type_id>` if substantive work occurred (model-assisted within budget, deterministic fallback); (3) close live `SessionRegistry` sessions; (4) remove clean `GitWorktree` dirs (preserve dirty worktrees and notify Orchestrator); (5) set `state = Terminated`, `terminated_at_ms`; (6) keep `hub_runs`, `sessions`, `hub_audit`, `usage_ledger`.
- **Typed memory (`MemoryScope`):** `MemoryScope::Workspace | MemoryScope::WorkerType(String)`. Orchestrator uses `Workspace` and may read `WorkerType` scopes. Workers bind `MemoryToolset` and pinned memories to their `WorkerType` while reading workspace rules (`AGENTS.md`, `.meerai/instructions.md`). `ORCHESTRATOR_INSTRUCTIONS` ([`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs)) covers ephemeral delegation and is verified with `make prompt-lint`.
- **Trusted custom tools for `support` & `content`:** `.meerai/tools/*.yml` is SHA-256 hashed (`hub_trusted_tools` in store config). UI create/toggle/delete auto-trusts; pre-existing files stay `needs_trust` until **Trust tools**. `full` workers access enabled custom tools; `support`/`content` (outside `plan`, when trusted) load only enabled tools explicitly granted (`allow` or `ask`, never `deny`) in `capabilities.tools`, never raw `code-shell`.

### 4.3 Channel Connectors

Full protocol and manifest contract: [hub-connectors.md](hub-connectors.md).

- **Config:** `<workspace>/.meerai/connectors/*.yml` (`push` or `poll`, `hub_v1` or `http`, optional local bridge server under `.meerai/connectors/<id>/`). No hardcoded platform templates.
- **Secrets:** Encrypted in Hub SQLite vault (`kind = 'env'`, `provider_id = "env:<workspace>:<KEY>"`); never in manifests, DTOs, logs, or errors.
- **Trust & API:** Stay `NeedsTrust` (`hub_trusted_connectors_v2` per-connector SHA-256) until `POST /api/hub/workspaces/connectors/trust` or global `POST /api/hub/workspaces/trust`. `save` merges config and validates secret keys without auto-trusting others; `test`/`action` require `TrustState::Trusted`; `delete` removes manifest, state, trust, and stops tasks/servers.
- **Loopback only:** Outbound `push`/`poll` (`HubConnectorRuntime`) and loopback-bound managed servers (`127.0.0.1`). Zero non-loopback inbound ports.
- **Single approval path:** `ApprovalRequested` → `HubRunner::decide_inbox_approval`; escalated `PermissionRequest` → `HubRunner::decide_permission_request_as_operator`; `QuestionAsked` → `HubRunner::answer_inbox_question`; failure/completion alerts and two-way replies (`OrchestratorRun`).
- **Authorization:** Inbound events enforce `sender_policy` (`allowlist` default), `screen_untrusted_text`, budgets, `connector:<id>:<thread_key>` isolation, and bound `external_chat` checks.

### 4.4 Inbox

Projected directly from `session_events` (no duplicate table):
- Pending approval: `ApprovalRequested` with no matching `ApprovalDecided`.
- Pending question: `QuestionAsked` with no matching `QuestionAnswered` (orchestrator/escalated always shown; unescalated worker questions shown only if no active orchestrator or "show all").
- Rows carry `workspace`, `session_id`, `agent_id`, `run_id`, `created_at_ms`, `stale` (older than `hub.approval_stale_secs`, sorted first), and `interrupted` (`true` if run is `interrupted`).
- Live items route to `SessionRegistry::decide_approval` / `answer_question`. Interrupted items append the decision (and any `Session` grant) and, on "approve & re-run", enqueue a fresh `manual` continuation run after `heal_dangling_tool_calls`.

### 4.5 Budget, Concurrency, and Durable Ingress

- **Two-layer concurrency:** Global `hub.max_concurrent_runs` semaphore (released while `parked`) + directory-scoped write locks (`shared_lock`), over one shared `RoutingCoordinator` for provider HTTP streams.
- **`AcceptForSession` isolation:** `RoutingCoordinator`'s shared USD cap stays `None` in hub mode so `enforce_spend_cap` calling `set_cap(None)` cannot clear agent caps.
- **Rolling caps (`HubCostWindow`):** `AgentHarness.agent_id` populates `usage_ledger.agent_id`. `UsageRepo::{cost_by_agent_since, cost_by_workspace_since}` enforce `lifetime | daily | monthly` (UTC calendar boundaries) on both `hub_agents` and `hub_workspaces` before dispatch (`enqueue_run`, `drain_dispatchable`, `ingest_webhook`, `run_manual`, `submit_session_prompt`, `maybe_auto_compact`) and mid-run on `UsageUpdated`. Breach of either cap cancels the turn immediately. Missing price data blocks autonomous calls when a dollar cap is set.
- **Timezone & durable ingress (`hub_ingress`):** Webhooks accept `idempotency_key`; checks run read-only before session creation, schedules hash `cron.prompt`, webhooks reject `hub-ops`, and acceptance + queued run commit atomically per `(trigger, event_key)` in `hub_ingress`. Retries return the original `(run_id, session_id)`; key reuse with a mismatched payload is refused. `hub_ingress` rows prune after 30 days. `hub_runs.chain_depth` persists across queue recovery.
- **Deletion cascade:** Deleting a session while its `hub_agents` row exists is refused (protects `usage_ledger`). Deleting an agent deletes its triggers, runs, sessions, and ledger rows in one transaction (soft-terminated workers preserve history per `V2-Q5`).

### 4.6 Compaction and Transcript Memory

1. **In-turn pressure compaction:** `high_watermark_pct = 75%` + `ProjectionPolicy::clear_old_tool_results = true`.
2. **Idle automatic compaction:** After `TurnCompleted`, if active/under budget/not compacting and watermark ≥ `hub.idle_compact_watermark_pct` (`60%`) or uncompacted turns ≥ `hub.compact_after_turns` (`24`), sends `AgentCommand::Compact { focus, from_turn_id: None }` (role-aware focus, cache-aware same-model summarizer, `MemoryCapture`).
3. **Manual compaction:** `POST /api/hub/sessions/{id}/compact`.
4. **Bounded live window:** `SessionRecord.entries` keeps newest `hub.live_window_entries`; older pages serve via `GET /api/hub/sessions/{id}/events?before_seq=...` (`replay_from_events`).
5. **Compaction-proof state:** Per-turn `RuntimeContext` brief (live `hub_agents`, `[WorkerTemplates]`, `hub_tasks`, `hub_runs`, `hub_triggers`), `hub_agents.instructions`, pinned `project_memories`, `AgentCommand::SetTurnPinned`.

## 5. Manager, Workers, and Delegation

One active `orchestrator` per canonical `workspace` (partial unique index); `managed_by` is audit-only; `hub.max_workers` caps roster per workspace.

- **Templates & framing:** Workspace creation creates only the orchestrator (prepends `DEFAULT_ORCHESTRATOR_INSTRUCTIONS`). Templates: `explorer`, `planner`, `reviewer` (`readonly`/`plan`, `notify_manager = always`), `implementer`, `integrator` (`full`/`ask`, `notify_manager = always`), `support`, `content` (`notify_manager = on_exception`). Operators can list via `GET /api/hub/worker-templates` / `GET /api/hub/worker-types`.
- **Blueprint & worker capabilities (`hub_agents.capabilities_json`):** 5 dimensions: `mcp_servers` (`deny | ask | allow`), `working_dirs` (`none | read | read_write`), `subagents` (`deny | ask | allow`), `tools` (`deny | ask | allow`), `network` (`HubNetworkPolicy`). Clamped via `clamp_worker_capabilities` on create, update, blueprint import, grant, and session build. Workers request grants via `hub-request_permission` (including `kind = "network"`, rejecting private/local/IP/bare `*`). Orchestrators use `hub-request_network`. Live network requests park on `HubParkedReason::Permission` and wake in place; approvals with no waiter coalesce into one notice per session.

### 5.1 Manager Toolset

Registered on `role = orchestrator` only (`hub-*`):

| Tool | Effect | Authority / Clamping |
| --- | --- | --- |
| `hub-agent_create` | Create worker (`name`, `workspace`, optional `template`, `definition`, `instructions`, `provider`, `model`, `approval_mode`, `tool_profile`, `allowed_tools`, `permissions_yaml`, `capabilities`, `workspace_isolation`, `notify_manager`, `max_cost_usd`, `cost_window`, `run_deadline_secs`) | Own canonical workspace (`403` otherwise); clamped to orchestrator ceilings and remaining budget; roster < `hub.max_workers` |
| `hub-agent_update` | Update worker fields or `state` (`active \| paused`); explicit `null` clears optionals and refreshes idle live sessions | Same workspace/ceiling clamping; cannot promote to `orchestrator` |
| `hub-agent_remove` | Delete worker (cancels active runs first) | `role = worker` in own workspace |
| `hub-trigger_set` | Create/edit/toggle `schedule` trigger (`cron`/`every`, optional `timezone`, `prompt`, `enabled`) | `schedule` only, own workspace; never touches `webhook` triggers or tokens |
| `hub-trigger_remove` | Delete worker's `schedule` trigger | `schedule` only, own workspace |
| `hub-task_upsert` / `hub-task_list` / `hub-task_remove` | Manage durable orders in `hub_tasks` (`open \| in_progress \| blocked \| done \| cancelled`) | Own workspace |
| `hub-assign` | Enqueue run (`prompt`, optional `task_id`, `worker_type`, `capabilities`, `isolation`, `idle_ttl_secs`) on existing/ephemeral worker (returns `agent_id`, `run_id` immediately) | Own workspace; clamps new worker; validates task workspace; records assignment + `active_run_id`; checks budget/concurrency |
| `hub-worker_terminate` | Terminate idle ephemeral worker early (triggers distillation + soft-terminate) | Own workspace, `role = worker`; never terminates `Parked` workers |
| `hub-observe` | Read roster, `hub_tasks`, active/recent `hub_runs`, pending inbox summary | Read-only, own workspace |
| `hub-follow` | Pull bounded tail (`hub.report_max_chars`, default `4000`) + `run_id`, `run_state`, `session_moved_on` (slices events to that run; rejects mismatched worker) | Read-only, own workspace; never pushes full transcript |
| `hub-amend` | Modify one live active worker run: `steer` (`Steer`), `approval_mode` (`SetPermissionMode`), `max_session_tokens`/`max_cost_usd` (`SetBudget`); rejects queued runs; marks session dirty so next run reloads roster defaults | Own workspace, `role = worker`; mode/budget clamped |
| `hub-continue` | Resume `interrupted`/`cancelled`/`failed` worker run on same thread after `heal_dangling_tool_calls`; preserves task link and updates `hub_tasks.active_run_id` | Own workspace; read-only auto-allowed; `Write`/`Execute`/`External` requires state-verification note |
| `hub-rewind` | Roll back partial edits via `AgentCommand::Rewind` on `CheckpointCreated` snapshots | Own workspace, `role = worker` |
| `hub-checkpoint_create` | Create shadow-git workspace snapshot (`label`, `reason`, `snapshot_id`, `tags`) via `meerai-host::checkpoints` | Own workspace; never mutates project `.git` `HEAD`/branches/index |
| `hub-checkpoint_list` | List recent shadow-git checkpoints (`limit`, reverse chronological) | Read-only, own workspace |
| `hub-checkpoint_diff` | Diff checkpoint vs checkpoint or `working_tree` (`include_patch` capped 24 KiB) | Read-only, own workspace |
| `hub-checkpoint_restore` | Restore workspace or relative `paths` after creating `auto-pre-restore` safety checkpoint | Own workspace; refuses while workers run unless `force = true`; blocks traversal/`.git` |
| `hub-answer_question` | Answer parked worker `question-ask` via `SessionRegistry::answer_question` | Questions only, own workspace; never answers `ApprovalRequested` |
| `hub-escalate_question` | Escalate parked worker `question-ask` to operator inbox (`hub_escalated_questions`) | Own workspace |
| `hub-list_permission_requests` | List workspace worker permission requests | Read-only, own workspace |
| `hub-decide_permission_request` | Decide request (`grant`, `deny`, `ask_user`) | Own workspace; `grant` refused `403` above orchestrator ceiling |
| `hub-request_network` | Request operator to whitelist outbound hostnames / `*.example.com` | Read-classified; rejects empty, `localhost`/`*.local`, IP literals, single-label, bare `*` |
| `hub-env_list` | List workspace env/secret metadata (`key`, `description`, `is_secret`, `is_set`) | Read-only, own workspace; never exposes secret values |
| `hub-env_get` | Access env var (returns non-secret value or confirms shell injection for secret) or park (`HubParkedReason::Env`) | Read-only, own workspace; honors `deny` overrides |
| `hub-env_set` | Prompt operator (`HubParkedReason::Env`) to store/update env/secret in `vault_secrets` (`kind = 'env'`) | Orchestrators and workers; secrets stay out of transcripts/outputs |
| `hub-decide_env_request` | Decide worker `hub-env_get` request (`grant`, `deny`, `ask_user`) | Own workspace; `grant` refused `403` outside ceiling |
| `hub-stop` | Cancel active/queued/starting worker run (`AgentCommand::Cancel`) | `role = worker`, own workspace |
| `hub-run_remove` | Delete terminal worker run from history | `role = worker`, own workspace; stop active first |
| `hub-message_orchestrator` | Send bounded message (`target_workspace`, `subject`, `message`) to another workspace's active orchestrator | Requires enabled `hub_workspace_links` row (`403` otherwise); capped at `hub.report_max_chars`; screened via `screen_untrusted_text`; shares `hub.max_chain_depth`; zero target access |
| `hub-suggest_tool` | Check runtime/MCP/coding tool availability and build setup suggestions (optional `notify_user`) | Read-only, own workspace |

### 5.2 Targeted Engine and Host Changes

1. **Dynamic `plan_mode` refresh (`turn.rs`):** Recompute from `harness.policy.mode() == ApprovalMode::Plan` on each step refresh (keeping MCP excluded in `plan`), log `InputSource::RuntimeContext` note on change.
2. **`AgentCommand::SetBudget` (`events.rs`, `worker.rs`, `tools.rs`):** `{ max_session_tokens: Option<u64>, max_cost_usd: Option<f64> }`, forwarded via `inbox_tx`, applied in `handle_live_command` with `RuntimeContext` notice.
3. **`AgentHarness.agent_id` (`mod.rs`):** Populates `usage_ledger.agent_id` instead of `None`.
4. **Lossless lifecycle channel & `WorkerExited` (`meerai-host/src/registry.rs`):** Synthetic `WorkerExited` on unexpected `event_rx` close; dedicated channel omitting `ItemDelta`.

### 5.3 Four-Layer Isolation

1. **Route gate:** `403` for worker/trigger callers on roster/trigger mutations ([`check_worker_session_guard`](../crates/meerai-daemon/src/server/hub.rs#L2337)), and for cross-workspace orchestrator access (only enabled `hub_workspace_links` allow `hub-message_orchestrator`).
2. **Orchestrator-only toolset:** `hub-*` registered only when `role == orchestrator`.
3. **Stripped worker session builder:** Omits `SubagentToolset` (`subagent-run`) and `AcpRunToolset` (`acp-run`) unless capability-granted under a permitting profile (`implementer` gets `acp-*` under `Full`); always omits `WorkspaceToolset` (`workspace-cd`).
4. **Least-privilege & screening:** `tool_profile` (`full | content | support | readonly`), `allowed_tools_json`, tighten-only `permissions_yaml`; webhook payloads pass `screen_untrusted_text`. In-turn `subagent-run` children inherit effective profile/allowlist/disabled tools/capabilities/MCP allowlist (narrow-only) and count toward worker run budget.
5. **Fixed orchestrator mode:** Normalized to `auto` across create, register, update, import, startup, `set_session_mode`, `amend_run`, and UI. Optional **Delegate only** (`orchestrator.delegate_only` in `.meerai/hub.yml`) restricts `allowed_tools` to read-only inspection + `hub-*` (omits `subagent-run`), keeps `tool_profile: full` so worker ceilings stay intact, and skips write locks.

`chain` wake-ups execute in the orchestrator's internal `hub-ops` thread (never a keyed customer thread).

### 5.4 Delegation Hardening

All 5 phases are implemented (reviewed 2026-12-07). First release target is **supervised business work** (internal/draft-only first, then one external action at a time). A workspace is **not** a hosted tenant boundary; hosted multi-tenant SaaS requires separate tenant identity, RBAC, storage/secret isolation, and per-tenant quotas.

| Phase / Area | Implemented behavior | Regression test |
| --- | --- | --- |
| **1 — Exact run control** | `starting` set closes the setup race window. Atomic `cancel_run` covers `starting`, `queue`, `active`, and orphaned active DB rows under one lock. `hub-amend` is run-scoped: rejects queued runs, requires the session's active run, does not alter roster defaults, and marks the session dirty so the next run reopens from roster defaults. [Amend](../crates/meerai-hub/src/runner.rs#L3944) · [Dispatch](../crates/meerai-hub/src/supervisor.rs#L909) · [Stop](../crates/meerai-hub/src/supervisor.rs#L2180) | `tests/hub/delegation.rs`: stop during startup, queued-amend rejection, cross-workspace amend, dirty policy reset. |
| **2 — Manager supervision** | Manager wake-ups and lifecycle notices route to dedicated internal thread `hub-ops` (rejected on webhook ingress), never by recency. `hub-follow` exposes `run_id`, reports `run_state` and `session_moved_on`, and slices events to that run. Question wake-ups include all questions and answer options. `run_delegated` validates task workspace and records assignment + `active_run_id` in the same call that queues the run; continuation keeps the task link and updates `hub_tasks.active_run_id`. Finished attempts leave tasks `in_progress` for review. [Internal thread](../crates/meerai-hub/src/threads.rs#L27) · [Wake-up](../crates/meerai-hub/src/supervisor.rs#L609) · [Follow](../crates/meerai-hub/src/runner.rs#L4136) · [Assign](../crates/meerai-hub/src/tools.rs#L638) · [Delegate](../crates/meerai-hub/src/runner.rs#L2968) · [Continue](../crates/meerai-hub/src/runner.rs#L4039) | `tests/hub/delegation.rs`: follow targeting, moved-on slicing, schema check, continuation task link, pilot `hub-ops` check, webhook `hub-ops` rejection. `phase5`: wake-up thread isolation. |
| **3 — Child permissions and budgets** | Children inherit the worker's effective tool profile, allowlist, disabled-tool set, capability grants, and MCP allowlist (narrow-only). Child spend accumulates monotonically alongside parent steps so `SessionRegistry` credits every child step to the worker run's budget. [Child factory](../crates/meerai-engine/src/host.rs#L1069) · [Child cost](../crates/meerai-agents/src/subagent.rs#L1189) | `custom_tools_hub.rs`: support worker child has no shell/writes. `subagent.rs` & `tests/hub/delegation.rs`: monotonic child step cost. |
| **4 — Durable ingress and recovery** | `hub_ingress` checks read-only before session creation, hashes `cron.prompt` on schedules, rejects `hub-ops` on webhooks, and commits receipt + queued run atomically per trigger and event key. Retries return the original run; key reuse with a different payload is refused. `hub_ingress` rows prune after 30 days. Queue recovery restores persisted `chain_depth`. [Ingress](../crates/meerai-store/src/hub.rs#L1812) · [Webhook](../crates/meerai-hub/src/runner.rs#L2654) · [Schedule](../crates/meerai-hub/src/scheduler.rs#L198) | `store.rs`: ingress atomicity and key reuse. `phase3`: replayed occurrence, recovered chain depth. `telegram_and_autonomy`: webhook key reuse refused. |
| **5 — Pilot harness** | Runs a SaaS support workflow (keyed customer chat isolated from `NotifyMode::Always` manager wake-ups on `hub-ops`) and a non-SaaS research workflow through one delegation path. | `tests/hub/delegation.rs`: pilot test (caught and fixed `run_delegated` omitting task assignment). |

Core delegation contracts:
- **Authority & isolation:** Operator sets authority; manager delegates within it; children only narrow worker authority (intersection of operator, workspace, worker profile/grants, global disables, preset, call-time restrictions). Apply the same filter at discovery and invocation. External ACP agents keep their own process/policy (not the Hub sandbox) and stay out of the external-action pilot unless explicitly approved.
- **Run control:** Serialize claim, stop intent, and submit. Queued runs allow prompt edits; live runs allow steer/stop/bounded run overrides (bound to active run identity at delivery); terminal runs require a new linked attempt. Neither **pause dispatch** nor **stop run** undoes external side effects. Operator-only **workspace hold** (`hub_workspaces.dispatch_held`) survives restart and stops queued/scheduled/webhook dispatch without silently dropping ingress.
- **Tasks vs. runs:** A task is an outcome plus acceptance criteria; a run is one attempt. Only the manager or operator closes a task after reviewing evidence. Preserve task history and open blockers across manager replacements. Keep keyed external threads separate from `hub-ops`; treat worker report text as data, not operator instructions.
- **Signals & approvals:** Persist lifecycle signals (`hub_signals`) by event ID before delivery (coalesce delivery, not records). Deduplicate questions by request ID; escalate unanswered/undelivered requests to the operator after a bounded delay. Tool approvals always route through the operator approval path.
- **Budgets & ingress limits:** Parent remaining token, cost, time, and concurrency budgets cap depth-1 children. Post-call cost caps are not prepaid guarantees (in-flight requests can incur cost before cancel). Hub prevents duplicate event acceptance per trigger/event key; it cannot guarantee exactly-once side effects at external services — reuse action-level idempotency keys across attempts or reconcile external state before retry. Never guess missing legacy lineage or classify legacy threads as internal by recency.
- **UI parity:** Manager UI reads authoritative state (pending, succeeded, failed, including after reconnect), never inferred from chat transcripts.

### 5.5 Business-Role Blueprints

| Role | `tool_profile` & Tools | Triggers | `notify_manager` | Guardrails |
| --- | --- | --- | --- | --- |
| **Customer support / FB chatbot** | `support`: FAQ read + `mcp__fb__*`/`mcp__support__*`; no shell/write/billing | Keyed webhook (`fb:<page>:<psid>`) | `on_exception` | Screened; `allow` read/reply, `ask` refunds/account, `deny` shell/files |
| **Marketing** | `content`: workspace assets + media/social MCP (`mcp__meta__*`, `mcp__cms__*`) | Schedule + `hub-assign` | `always` | Drafts `auto`; `publish_*`/`schedule_post` `ask` |
| **Sales / Promotions** | `content` + `mcp__promo__*`/`mcp__ads__*`/`mcp__crm__*` | Keyed webhook (`lead:<id>`) + schedule | `on_exception` / `always` | `max_cost_usd`; `ask` on ad spend, discounts, refunds |
| **Product manager** | `readonly` or `content` + `mcp__linear__*`/`mcp__jira__*` | Schedule + `hub-assign` | `always` | Writes scoped to `docs/`; issue mutations gated |
| **Developer** | `full` (`CodeTools`, `LspToolset`, `RepoMapToolset`), `shared_lock`/`git_worktree` | `hub-assign` + webhook (CI) | `always` | `ExecutionWorld`; `ask` for `SandboxEscape`/outside-ws |
| **Designer** | `content` + `mcp__figma__*` / asset MCP | `hub-assign` | `always` | Writes scoped to assets; publish gated `ask` |

## 6. API Routes, Attention Model, and Desktop v2

### 6.1 Surfaces and API Routes

`meerai-hub` holds zero HTTP/UI code; `meerai-daemon` mounts `/api/hub/*` behind `ServeAuth` (except `POST /api/hub/hooks/{id}`).

| Surface | Key Behavior | Endpoints |
| --- | --- | --- |
| **Workspaces rail** | Status dots, worker counts, `+ Workspace` 3-step wizard (writes starter `.meerai/instructions.md` if absent; config dir derived `<workspace>/.meerai`), collapse via `Alt+S` | `GET /api/hub/workspaces`, `POST /api/hub/workspaces/{create,trust,import-blueprint}` |
| **Model & sampling** | Agent row is truth; updates push to live threads and re-apply on queued runs. Reads `hub.providers` only. Sampling (`effort`, `temperature`) updates live via `SessionRegistry::set_sampling` | `POST /api/hub/agents/{id}/update`, `POST /api/hub/sessions/{id}/{model,sampling}` |
| **Chat** | 1-click Team roster chat, Markdown, load-earlier, `Rewind`, slash commands (`/compact`, `/cancel`, `/mode`, `/effort`, `/model`, `/rewind`, `/new`, `/delete`, `/skill <id>`, `/skills`, `/help`), `@skill/<id>` mentions (`skill_index` 8 KiB cap), `RemoveSessionDialog` (`summarize-delete` or `DELETE`), `HubSessionRecoveryModal` | `GET /api/hub/agents/{id}/threads`, `GET /api/hub/sessions/{id}/events`, `GET /api/hub/workspaces/skills`, `POST /api/hub/sessions/{id}/{apply-skill,prompt,compact,rewind,cancel,model,mode,summarize-delete}`, `DELETE /api/hub/sessions/{id}`, `POST /api/hub/agents/{id}/run` |
| **Team** | Roster, `+ New worker`, overflow menu (`Configure`, `Pause`/`Resume`, `Delete`), terminate idle ephemeral workers | `GET/POST /api/hub/agents` (`?include_terminated=true`, default `false`), `POST /api/hub/agents/{id}/{update,pause,resume,terminate,delete,run}`, `GET /api/hub/worker-types` |
| **Work** | `hub_tasks` board + runs grouped by `session_id`, cleanup, `Stop`, inline `Amend` (`running`), `Continue` (terminal), `Clear` | `GET/POST /api/hub/tasks`, `DELETE /api/hub/tasks/{id}`, `GET/POST /api/hub/runs`, `DELETE /api/hub/runs/{id}`, `POST /api/hub/runs/{id}/{stop,amend,continue,queued-prompt,steer-queued}`, `POST /api/hub/workspaces/cleanup` |
| **Triggers** | Crons (IANA `timezone`) and webhooks (`bearer \| hmac_sha256`, `idempotency_key`), copy URL, one-time secret reveal, toggle/edit/rotate/revoke/delete | `GET/POST /api/hub/triggers`, `POST /api/hub/triggers/{id}/{toggle,update,delete,rotate-token,revoke-token}` |
| **Ops / Attention** | Unified view (`/hub/attention`, `/hub/attention/{kind}`) over recovery cards, approvals, permission/env requests, questions, failed runs (`dismiss` preserves `Continue`/dedup), trust reviews, notifications | `GET /api/hub/inbox`, `POST /api/hub/inbox/{sid}/{approvals,questions}/{rid}`, `GET /api/hub/permission-requests`, `POST /api/hub/permission-requests/{id}/decide`, `GET /api/hub/env-requests`, `POST /api/hub/env-requests/{id}/{provide,decide}`, `POST /api/hub/runs/{id}/dismiss`, `GET /api/hub/notifications`, `POST /api/hub/notifications/{id}/ack` |
| **Workspace / Brain & Settings** | **Brain** (`/hub/workspace/brain`): pinned invariants preload (2 KiB cap, screened); unpinned load lazily via `memory-search`/`memory-get`. Also `Provider & models`, `Workspace Spend Budget`, `Network Sandbox`, `Environment & Secrets`, `Connectors`, trust reviews, blueprint preview/export/import, `Start`/`Stop`, cleanup, Danger Zone. Topbar `Settings`: `Connect providers` (isolated Hub vault) + `Appearance` | `GET/POST /api/hub/workspaces/memories` (`?scope=workspace\|worker_type:<id>`), `POST /api/hub/workspaces/memories/{id}/pin`, `DELETE /api/hub/workspaces/memories/{id}`, `POST /api/hub/workspaces/{start,stop,reset,cleanup,delete,models,budget,network,dirs,instructions,trust}`, `GET /api/hub/workspaces/env`, `POST /api/hub/workspaces/env/{set,delete}`, `POST /api/hub/workspaces/connectors/{save,test,delete,trust}`, `GET /api/hub/workspaces/blueprint`, `POST /api/hub/workspaces/blueprint/export`, `GET /api/hub/providers`, `POST /api/hub/providers/copy-from-agent` |
| **Shared / Commands** | Command catalog for desktop and future external web clients | `GET /api/commands`, `GET /api/health`, `GET /api/daemon/status` |
| **Retired Flow Board** | Legacy org canvas (`board.rs` / `GET/POST /api/hub/workspaces/board` / `POST /api/hub/workspaces/seed-workers`) | Removed in Hub v2 |

### 6.2 Checkpoints, Worktrees, Changes, and Desktop Actions

Shared via `meerai-host::{checkpoints,worktree,diff,text_proposal}` and `meerai-protocol::checkpoints`:
- **Checkpoints:**
  - `GET /api/hub/workspaces/checkpoints?workspace=<ws>&limit=<n>`
  - `GET /api/hub/workspaces/checkpoints/diff?workspace=<ws>&from=<id>&to=<id|working_tree>&patch=true|false`
  - `POST /api/hub/workspaces/checkpoints` · `POST /api/hub/workspaces/checkpoints/restore`
- **Worktrees:**
  - `GET /api/hub/workspaces/worktrees?workspace=<ws>` · `GET /api/hub/agents/:id/worktree/diff?patch=true|false`
  - `POST /api/hub/agents/:id/worktree/apply` (`409` on overlapping dirty edits; creates safety + applied checkpoints) · `POST /api/hub/agents/:id/worktree/discard`
- **Changes & auto-commit:**
  - `GET /api/hub/workspaces/changes?workspace=<ws>` · `GET /api/hub/workspaces/changes/diff?workspace=<ws>&path=<rel>&status=<st>`
  - `POST /api/hub/workspaces/changes/stage` · `POST /api/hub/workspaces/changes/commit` (`meerai_host::commit_workspace_changes`)
  - `POST /api/hub/workspaces/auto-commit` (SQLite `hub_workspaces.auto_commit`, default `true`; scoped commits only for completed writable runs and `apply_agent_worktree`)
- **Instructions:**
  - `POST /api/hub/workspaces/instructions/propose` · `POST /api/hub/workspaces/instructions/apply` (pre-edit checkpoint; `409` on stale `baseSha256`)
  - `studio_snapshots` stays Studio-only.
- **Right drawer (`DrawerTabBar` / `HubDrawerPanel`):** `Needs Review`, `Sessions`, `Behaviors`, `Memory`, persistent `Terminal` tabs.
- **Desktop Hub actions:**
  - `POST /api/hub/agents/{id}/threads` — creates durable session (`409` if paused/terminated).
  - `POST /api/hub/workspaces/orchestrator/ensure` — returns/resumes/creates active workspace orchestrator. `WorkspaceOverviewDto` includes workspace `name`.
  - `POST /api/hub/workers/spawn` — spawns ephemeral worker for `worker_type` (blocked `403` for worker callers).
  - `POST /api/hub/worker-types/prompt` — writes/resets prompt override for `"orchestrator"`, built-in templates (`.meerai/prompts/workers/<id>.md`), or custom roles (`.meerai/agents/<id>.md`) (blocked `403` for worker callers).
  - `GET /api/hub/sessions/{id}/events` includes `approval_mode`, `effort`, `temperature`.
  - `POST /api/hub/sessions/{id}/summarize-delete` accepts optional `scope` (`"workspace"` or `"worker_type:<id>"`).
  - Rail shows Assistant chats + **Workers** subsection (spawn menu, expandable sessions, stopped read-only history). Agent Inspector tabs: `Sessions | Behaviors | Memory`.

### 6.3 UI Attention Model and Accessibility

The 7-phase UI revamp originally shipped in the archived React web app (`meerai-web/app`, verified at `tsc --noEmit` exit 0, `oxlint` 0 errors, `vitest` 51 files / 263 tests). Its behavioral model carries forward as the reference UX contract for `meerai-desktop`:

- **Unified attention model:** One derived list (`buildAttention` / `countAttention` / `AttentionItem`) feeds header drawer, `Ops`, Chat right panel, and notifications dialog — replacing duplicate pending-request projections. Per-key sequence guards and explicit error callbacks (`useHubActionMap`, `use-attention-actions.ts`) replace silent mutations and `.catch(() => {})` calls (clipboard catches excepted).
- **URL & state conventions:** `/hub/attention` and `/hub/attention/$kind` deep-link filters with unknown-kind fallback. `WorkspaceBoard.collapsed_lanes` (`manager`, `workers`, `subagents`) preserved lane toggles, save state (`Saving…` / `Saved` / `Save failed`), `beforeunload` guard while dirty, flush on unmount, and conflict banner (`Reload` / `Overwrite`).
- **Accessibility:** Split header clusters (`Hub display`, `Hub views`, `Hub actions`), count-bearing attention trigger (`Needs attention: N pending`), roving-`tabIndex` ARIA tree (`Arrow*`/`Home`/`End`, `aria-expanded`, `role="group"`), 24 px icon actions, `aria-hidden` backdrops and count badges, label-associated inputs, and 30 s age ticks (`useNow`). Unlayered `[data-slot="button"].h-9` / `.rounded-4xl` rules preserved custom sizes stripped by `twMerge`.
- **Pinned accessible labels:** `Approve & resume`, `Accept`, `Acknowledge notification`, `Chat with builder`, `Switch chat to reviewer`, `Workflow outline`, `Show subagents for builder`, `Hide subagents for builder`, `Permissions and skills for builder`.

**WCAG contrast baseline (carried into [design-tokens.md](design-tokens.md)):**

| Pair | Dark | Light | Target |
| --- | --- | --- | --- |
| `--m-text` on `--m-surface` | 14.63 | 16.82 | 4.5 ok |
| `--m-muted` on `--m-surface-high` | 6.16 | 5.68 | 4.5 ok |
| `--m-faint` on `--m-surface-high` | 4.79 | 4.95 | 4.5 ok (thin margin) |
| `--m-warning` on `--m-surface` | 8.25 | 6.13 | 4.5 ok |
| `--m-border` on `--m-bg` | 3.21 | 3.17 | 3.0 ok (thin margin) |

Avoid deriving new Hub tokens with `color-mix` on thin-margin pairs without re-checking contrast.

### 6.4 Headless Daemon, Remote Access, and Flutter Desktop v2

```mermaid
flowchart LR
    Flutter["meerai-desktop (Flutter UI)"]
    Bridge["meerai-desktop/rust (FRB v2, outside root workspace)"]
    ClientCore["crates/meerai-client-core (comrak, highlight, commands)"]
    Protocol["crates/meerai-protocol (DTOs)"]
    Daemon["meerai daemon (meerai-daemon + meerai-hub + meerai-engine)"]
    ExtWeb["Future External Web App"]

    Flutter -->|"Dart FFI"| Bridge
    Bridge --> ClientCore
    Bridge --> Protocol
    Flutter -->|"HTTP/SSE (127.0.0.1 or https://)"| Daemon
    ExtWeb -->|"HTTPS + Bearer/JWT + CORS allowlist"| Daemon
    Daemon --> Protocol
```

- **Headless daemon:** Zero Node/pnpm/Wasm dependencies. Serves `/api/*` and `/mcp` only; `GET /` returns `404` (or minimal non-HTML JSON descriptor). `crates/meerai-client-core` holds pure-Rust `comrak` markdown, path links, syntax highlighting, and `meerai-commands`. External `meerai-desktop/rust/` (FRB v2, outside root Cargo workspace) bridges `meerai-protocol` + `meerai-client-core` to Dart.
- **Remote access (`server.yml`):**

| Setting | Default | Allowed | Behavior |
| --- | --- | --- | --- |
| `auth.bearer_token` | Disabled | Keychain slot `api_token` (`meerai daemon secret --slot api_token`) | SHA-256 in memory, constant-time compare, isolated `bearer_backoff`. Rejects empty/weak tokens. |
| `cors_allowed_origins` | `[]` | Validated `https://` `PublicOrigin` entries | Empty: no CORS headers, `OPTIONS` → `405`. Non-empty: preflight `OPTIONS` + single-origin `Access-Control-Allow-Origin`, `Access-Control-Allow-Headers: Authorization, Content-Type`, `Vary: Origin`. No `*`. |
| `Host` validation | Strict | Loopback (if allowed) + `public_origins` | Unchanged; CORS never relaxes `Host` checks. |

- **Standalone Flutter app (`meerai-desktop`):**
  - **Shell:** Opens visible `1200×780` window (min `860×600`, persisted in `desktop.yml`), attaches to `web.lock` daemon or starts `meerai daemon start` sidecar with inline boot/error state. Top bar: `Agent | Hub` switch, workspace/connection badge, Hub Attention pill, theme toggle, Settings (4-tab Daemon/Access/Plugins/Logs + isolated Agent/Hub Provider Vault sheets). Tray badge + OS notifications with deep links. Strict Agent/Hub isolation in Dart state, API namespaces (`/api/*` vs `/api/hub/*`), and vault UI.
  - **Hub Mode (Secretary Chat):** 240 px sidebar (workspaces, threads, `+ New Workspace`/`+ New Chat`, delete with confirm, Attention pill, Settings). Centered chat with inline collapsible ephemeral worker cards (`worker_type`, state, elapsed, cost, summary/files/transcript) and inline approval/question/env cards; bottom composer with attachments, slash commands (`/new`, `/compact`, `/rewind`, `/cancel`, `/model`), model/effort pill. Attention drawer + 4-tab Workspace Settings modal (`General & Model`, `Schedules`, `Memory` by scope, `Integrations & Trust`).
  - **Agent Mode (TUI-parity workbench):** Collapsible session rail, FRB `comrak` markdown/syntax highlighting, thinking/tool/subagent/diff cards, clickable paths, per-turn rewind/fork with confirmation, `/` command autocomplete (`meerai-client-core` / `GET /api/commands`), `@` mentions, `Mode (plan | ask | auto)` + `Model` + `Effort` strip, `Esc` interrupt/steer, inline approvals (`y`/`t`/`a`/`n`), and slide-over Diff/Context/Memory/MCP/Runs/Settings drawers.
  - **Packaging:** Outside root Cargo workspace (Dart `^3.14.0`, Flutter `>=3.47.0`, SwiftPM macOS). `.dmg`/`.msi`/`.AppImage` bundle headless `meerai` sidecar + signed FRB native lib.

## 7. Requirements

### 7.1 Core Engine Requirements

| # | Requirement | Class |
| --- | --- | --- |
| R1 | Starts with no session; stays alive with no client | NEED |
| R2 | Named agent with canonical workspace, role, tool profile, instructions, provider, model, mode, budget, state | NEED |
| R3 | Agent owns ≥1 `sessions` rows, optionally keyed by `external_thread_key` | NEED |
| R4 | Run origin is `manual`, `schedule`, `webhook`, or `chain` | NEED |
| R5 | Schedule submits stored `prompt` headless; never double-fires one due time | NEED |
| R6 | Webhook enqueues run (optional `thread_key`), screens untrusted input, ignores model/mode/workspace/permissions | NEED |
| R7 | Pending approvals/questions survive disconnects and restarts via session log | INSIST |
| R8 | Triggers never raise permissions, mode, workspace, or budget | INSIST |
| R9 | Webhook secret in AEAD vault (`kind = 'webhook'`), constant-time verified (`bearer`/`hmac_sha256`) | INSIST |
| R10 | Loopback (`127.0.0.1`) only by default | INSIST |
| R11 | Shared active-run semaphore + `RoutingCoordinator`; parked runs release slots and write locks | NEED |
| R12 | Per-agent spend keyed by `usage_ledger.agent_id` enforced pre-dispatch and mid-run; no shared `RoutingCoordinator` USD cap | INSIST |
| R13 | Run history stores origin, task, parent run, state, parked reason, `last_event_at_ms`, duration, cost, error | NEED |
| R14 | Restart reconciles half-runs to `interrupted` (no silent mid-turn resume) | INSIST |
| R15 | Bounded live transcript window; older history paginates on demand | NEED |
| R16 | Worker outlives delegation call with own thread(s) and `cmd_tx` | NEED |
| R17 | Non-implementer worker cannot create agents, mutate triggers, spawn ungranted `subagent-run`/`acp-run`, leave workspace, or message siblings | INSIST |
| R18 | Standalone Hub UI shows workspaces, orchestrator chat, task board, roster, cross-workspace inbox; zero `meerai-tui` changes | NEED |
| R19 | Flat 2-level org per workspace; ≤1 active orchestrator; no 3rd tier | NEED |
| R20 | Orchestrator observes, follows, amends, continues, rewinds, stops workspace workers without awaiting | NEED |
| R21 | Worker output enters orchestrator context bounded (`hub.report_max_chars`) via `hub-follow` only | INSIST |
| R22 | Orchestrator create/update/amend clamps workspace, profile, permissions, mode, budget to ceilings | INSIST |
| R23 | Lifecycle transitions and stalls wake only that workspace's orchestrator via coalesced metadata-only `chain` runs on `hub-ops` (respects `notify_manager`, `hub.max_chain_depth`) | NEED |
| R24 | Orchestrator manages workers and their schedules (never webhook tokens) and assigns tasks | NEED |
| R25 | Worker `question-ask` routes manager-first with escalation; `ApprovalRequested` goes only to operator inbox | INSIST |
| R26 | Hub sessions set `max_turn_secs = 0` (active-only deadline in hub); per-workspace loading keeps untrusted files untrusted | INSIST |
| R27 | Idle/turn-count auto-compaction (`idle_compact_watermark_pct`, `compact_after_turns`) + manual compact; cache-aware, non-destructive | NEED |
| R28 | Per-turn injected `RuntimeContext` brief + durable `hub_tasks` survive repeated compactions | NEED |
| R29 | `WorkerExited` on crash + lossless lifecycle channel separate from `ItemDelta`s + stall watchdog | INSIST |
| R30 | Same-thread `hub-continue`, `hub_restarted` signal, read-only vs write/external idempotency guards, `CheckpointCreated`/`Rewind` | NEED |
| R31 | Directory-scoped `shared_lock` writers (disjoint parallel; overlapping serial) or `git_worktree`; read-only/external run concurrently | INSIST |
| R32 | Least-privilege `tool_profile`/`allowed_tools`/tighten-only `permissions_yaml`, `notify_manager`, keyed `thread_key` webhooks with screening | INSIST |
| R33 | Single-instance engine, lockfile, **New workspace**, auto-discovery, explicit SHA-256-bound `.meerai/hub.yml` import | INSIST |
| R34 | Cross-workspace messaging deny-all unless `hub_workspace_links` enabled; bounded, screened, depth-capped, zero target access | INSIST |

### 7.2 Hub v2 and Desktop Requirements

| ID | Requirement | Class |
| --- | --- | --- |
| V2-R1 | Retire embedded web UIs, `meerai-web-core`, `meerai-web-bindgen`, `build-web.py`, `board.rs` | NEED |
| V2-R2 | Pure-Rust markdown, highlighting, and commands in `crates/meerai-client-core` | NEED |
| V2-R3 | Headless daemon with zero Node/pnpm/Wasm build dependency | NEED |
| V2-R4 | Add `GET /api/commands`; remove `seed_starter_workers` | NEED |
| V2-R5 | SQLite `v19` migration (`hub_agents`, `hub_triggers`, `project_memories.scope`, partial unique index) | INSIST |
| V2-R6 | On-demand `worker_type` spawning; TTL/immediate teardown; never kill `Parked` | INSIST |
| V2-R7 | Per-worker-type `MemoryScope` with explicit R/W (`V2-Q6`) + auto-distillation | INSIST |
| V2-R8 | Update `ORCHESTRATOR_INSTRUCTIONS`; keep `PolicyEngine::plan` unchanged | INSIST |
| V2-R9 | Opt-in Bearer `api_token` + `cors_allowed_origins` (`https://` only, fail-closed) | INSIST |
| V2-R10 | External `meerai-desktop/rust/` FRB v2 crate over `meerai-protocol` + `meerai-client-core` | NEED |
| V2-R11 | Resilient Dart HTTP/SSE client (multi-line `data:`, `Last-Event-ID`, local/remote URL, `Origin`/auth) | NEED |
| V2-R12 | Visible two-mode Flutter shell, daemon bootstrap, Settings/Vault, tray, OS notifications | NEED |
| V2-R13 | Flutter Hub Mode (Secretary chat, inline worker/action cards, Attention drawer, Settings modal) | NEED |
| V2-R14 | Flutter Agent Mode (TUI-parity workbench, FRB markdown/diffs, drawers) | NEED |
| V2-R15 | `.dmg`/`.msi`/`.AppImage` bundling headless sidecar + FRB lib; Rust/FRB/Flutter CI gates | NEED |
| V2-R16 | Preserve Agent/Hub isolation, tighten-only project rules, destructive confirmations, doc/threat-model parity | INSIST |

## 8. Acceptance Criteria

### 8.1 Core Engine (Phases 1–6)

| Phase | ID | Criterion (Pass / Failure Condition) |
| --- | --- | --- |
| 1 | AC-1.1 | Starts with no session/agent on `127.0.0.1`; `GET /api/hub/workspaces` → `200 []`; no `meerai-tui` change |
| 1 | AC-1.2 | "Run now" with no client transitions `queued → running → done` and creates thread session |
| 1 | AC-1.3 | Closing/reopening client keeps live run `running` and resumes transcript at same turn |
| 1 | AC-1.4 | Workspaces A and B list separately; selecting A shows only A's orchestrator and workers |
| 1 | AC-1.5 | Second daemon refused by `web.lock`; **New workspace** registers B; untrusted `hub.yml`/`.mcp.json` stay `needs trust` |
| 2 | AC-2.1 | Restart while `parked` (approval) → `interrupted`, inbox shows `interrupted: true`; approve & re-run logs decision and queues `manual` run |
| 2 | AC-2.2 | Spend ≥ `max_cost_usd` refuses new run; crossing mid-turn cancels on `UsageUpdated` |
| 2 | AC-2.3 | `max_concurrent_runs = 1` serializes active turns; parking first lets second run |
| 2 | AC-2.4 | `running` row with no live session becomes `interrupted`; dangling calls healed once on open |
| 2 | AC-2.5 | `run_deadline_secs = 30` parked for `120 s` resumes cleanly without `turn_deadline_exceeded` |
| 2 | AC-2.6 | Panicked worker or 4 workers × 10k `ItemDelta`s: zero lag loss on lifecycle channel; panic marks `failed`, releases lock, wakes orchestrator |
| 2 | AC-2.7 | Agent A `AcceptForSession` does not clear caps for Agent B (`RoutingCoordinator` cap stays `None`) |
| 3 | AC-3.1 | `every 1m` for 11 min headless creates exactly 10 runs with prompt, no duplicates |
| 3 | AC-3.2 | Trigger missed by `300 s` downtime fires once on startup and advances past now |
| 3 | AC-3.3 | Disabled trigger or paused agent creates no run and still advances `next_fire_ms` |
| 3 | AC-3.4 | First fire of `git_worktree` agent creates thread in its worktree, not shared workspace |
| 3 | AC-3.5 | Persisted `queued` schedule run survives restart without double-advancing trigger |
| 4 | AC-4.1 | Valid token `POST /api/hub/hooks/{id}` returns `202` with run id asynchronously |
| 4 | AC-4.2 | Invalid/revoked token returns `401`, logs without token, creates no run; absent from `auth list` |
| 4 | AC-4.3 | Payload `model`/`mode`/`workspace`/`permissions` ignored |
| 4 | AC-4.4 | `support` + `on_exception` routes `fb:user-1`/`fb:user-2` to isolated concurrent threads, blocks shell/write, suppresses routine wake-ups |
| 5 | AC-5.1a | 50k-entry session keeps RAM ≤ `live_window_entries`; older pages load via `before_seq` |
| 5 | AC-5.1b | Idle thread past `compact_after_turns` / `idle_compact_watermark_pct` auto-compacts non-destructively (skipped if paused/over budget) |
| 5 | AC-5.2 | Offline completion appears `done` with cost and optional notification on reconnect |
| 5 | AC-5.3 | `hub-assign` returns `agent_id` + `run_id` immediately without awaiting |
| 5 | AC-5.4 | `hub-amend` (`steer`, `plan` toggle, `SetBudget`) applies next step with visible notice; rejects `queued` runs; leaves roster row intact |
| 5 | AC-5.5 | 200k-char worker output pulled via `hub-follow` caps at `hub.report_max_chars` + thread ref |
| 5 | AC-5.6 | Orchestrator (`ask`, $4.50/$5.00) rejects cross-workspace (`403`) and clamps worker to `ask`, ≤ $0.50 |
| 5 | AC-5.7 | Settled workers in A emit one coalesced metadata-only `chain` wake-up to A only (respects `max_chain_depth`) |
| 5 | AC-5.8 | Worker `question-ask` parks and wakes orchestrator (`hub-answer_question`/`hub-escalate_question`); approvals go only to operator |
| 5 | AC-5.9 | Orchestrator creates/updates/schedules workers in own workspace only; cannot touch webhook tokens |
| 5 | AC-5.10 | After 3 compactions, `RuntimeContext` + `hub_tasks` retain all exact IDs, statuses, schedules |
| 5 | AC-5.11 | Silent worker triggers `stalled` wake-up; restart injects `hub_restarted`; `hub-continue` resumes read-only; write/external require inspection/`hub-rewind` |
| 6 | AC-6.1 | Worker session attempting roster/trigger mutation → `403` |
| 6 | AC-6.2 | Ungranted worker lacks `hub-*`, `subagent-run`, `acp-run`, `workspace-cd` |
| 6 | AC-6.3 | Second active orchestrator in A refused until first paused; A cannot touch B (`403`) |
| 6 | AC-6.4 | No direct worker-to-worker message path exists |
| 6 | AC-6.5 | Untrusted `.meerai/hooks.json` / `.mcp.json` never auto-run in unattended worker |
| 6 | AC-6.6 | Two `shared_lock` writers serialize while `readonly` runs concurrently; prompt-injected `support` blocked from shell/write/unapproved MCP |
| 6 | AC-6.7 | Unlinked `hub-message_orchestrator` → `403`; enabled `A -> B` delivers bounded screened `chain` with zero target access; stops at `max_chain_depth`; workers → `403`/unknown tool |

### 8.2 Hub v2 and Desktop

| ID | Criterion |
| --- | --- |
| AC-V2-1 | `cargo metadata --no-deps`, `scripts/check-crate-boundaries.py`, and `cargo build -p meerai-cli --features web` pass without Node, pnpm, or `wasm32-unknown-unknown` |
| AC-V2-2 | `GET /api/health` and `GET /api/commands` (matching `meerai-commands::COMMANDS`) return `200` JSON; `GET /` returns `404` with no HTML SPA |
| AC-V2-3 | New workspace has only `orchestrator`. Delegating `worker_type: "explorer"` spawns `explorer-*`, stays resumable until `idle_ttl_secs` (or terminate), then sets `state = terminated`, closes session, preserves `hub_runs`/`usage_ledger` |
| AC-V2-4 | Cron targeting `worker_type: "reviewer"` spawns `lifecycle = scheduled`, `idle_ttl_secs = 0`, never terminates while `parked`, terminates immediately on terminal state |
| AC-V2-5 | `explorer` memories persist in `WorkerType("explorer")` without leaking to `implementer` by default. `explorer` cannot edit files, run shell, or use network; `PolicyEngine::plan` stays read-only |
| AC-V2-6 | With `exposure: local_tunnel`, `cors_allowed_origins: ["https://remote.example.com"]`, and `api_token`: allowed origin + Bearer succeeds (`OPTIONS` + `POST`, exact `Access-Control-Allow-Origin`); unlisted origin → `403`; invalid token → `401` without locking out Basic/JWT; empty allowlist → zero CORS headers, `OPTIONS` → `405`. Never emits `*` or bypasses `Host` |
| AC-V2-7 | Fresh launch opens visible window, starts/attaches to daemon, renders `Agent \| Hub`, decodes FRB-generated types, reconnects SSE via `Last-Event-ID`, sends OS notification on unfocused Hub approval |
| AC-V2-8 | Messaging Secretary spawns `implementer` requesting approval → inline worker and approval cards appear; Approve resumes live; worker terminates after completion/TTL. Deleting workspace/thread requires explicit confirmation |
| AC-V2-9 | Agent mode supports `/` autocomplete, edit approval (`y`/`t`/`a`/`n`), diff staging, and confirmed turn rewind matching `meerai-tui` over shared protocol with strict Agent/Hub isolation |
| AC-V2-10 | Packaged installers run on clean target OS without Rust/Node/pnpm/Wasm; FRB lib and headless daemon load cleanly |

## 9. Impact, Operational Surfaces, and Pilot Gates

| Area | Summary |
| --- | --- |
| Tenancy / offline | Single-operator, loopback by default, no billing; local-first except provider/MCP calls and optional remote origins |
| Data lifecycle | Schema `v3`–`v26` forward-only migrations (backup recommended before upgrading across `v19`). Terminated rows prune with `run_retention_days` |
| Contracts & crate boundaries | `SessionEvent`/`AgentEvent` unchanged; `AgentCommand` adds `SetBudget`; `vault_secrets` adds `webhook`/`mcp`/`env`. Drops `/api/hub/workspaces/{board,seed-workers}`; adds `/api/commands`, `/api/hub/worker-types`, `/api/hub/agents/<id>/terminate`, scoped memory params, `worker_type` on crons/triggers. `meerai-tui` keeps zero Hub dependency |
| Failure states | Missing key → config error; budget → refuse/cancel (skip idle compact); panic → `WorkerExited`/`failed`; crash → `interrupted` + `hub_restarted`; disk full → log append error; daemon boot failure, SSE disconnect/resync, parked scheduled worker, dirty worktree preserved, distillation budget fallback, `401` token, `403` CORS, missing FRB lib |
| Observability | Audit logs `worker_spawned` / `worker_terminated` (`scheduled_complete`, `idle_ttl`, `stopped`, `startup_reconcile`); `GET /api/daemon/status` reports active ephemeral count, auth modes, and CORS origins (never secrets). Pilot metrics (exclude secrets, raw payloads, customer text): queue age, start/stop latency, undelivered manager events, unanswered questions, spend by run, rejected/duplicate ingress, unknown external outcomes |

### 9.1 D11 — Audit Log, Run Retention, and MCP Endpoint

- **Audit log (`hub_audit`, schema `v15`):** Append-only (`id`, `at_ms`, `workspace`, `actor_kind`: `operator | orchestrator | worker | scheduler | webhook | system`, `actor_id`, `action`, `target_kind`, `target_id`, `outcome`: `allowed | denied | failed`, `detail`, `source_ip`). Constants and `AuditEvent` in [`crates/meerai-hub/src/audit.rs`](../crates/meerai-hub/src/audit.rs); `HubRunner::record_audit` never fails callers. Webhook tokens log only as `rotated`/`revoked`; `detail` truncated to 2 000 chars. Query: `GET /api/hub/audit` (`workspace`, `action`, `actor_kind`, `outcome`, `since_ms`, `until_ms`, `limit`).
- **Run retention & search:** `HubRunQuery` (`state`, `origin`, `since_ms`, `until_ms`, `include_dismissed`, `limit`, `offset`) backs `GET /api/hub/runs`; `GET /api/hub/runs/summary` returns totals by state/origin/agent with cost. `prune_finished_runs_before` deletes only terminal rows (`done`, `failed`, `cancelled`, `interrupted`) + matching dedup rows every 6 h under `run_retention_days` (default `0` = disabled). Never touches `session_events`.
- **MCP endpoint (`POST /mcp`, [`crates/meerai-hub/src/mcp_server.rs`](../crates/meerai-hub/src/mcp_server.rs)):** Streamable HTTP JSON-RPC (`2026-07-28`: `server/discover`, `tools/list`, `tools/call`; legacy `2025-11-25`/`2025-06-18`: `initialize`, `ping`). `GET`/`DELETE` → `405` (`Allow: POST`). Tools: `hub_list_workspaces`, `hub_list_agents`, `hub_list_runs`, `hub_run_summary`, `hub_list_audit` (`readOnlyHint: true`), `hub_run_agent` (`readOnlyHint: false`, goes through `run_manual_with_attachments`). Validates `Accept`/`Content-Type: application/json` and `MCP-Protocol-Version`/`Mcp-Method`/`Mcp-Name` headers (`400`, `-32020` mismatch, `-32022` unsupported version); `202` for notifications. **Disabled by default** (`mcp_server_enabled: false` → `404`). Uses operator auth + `Host` checks; validates `Origin` if present (`403` on bad/duplicate), allows absent `Origin`. Every call writes an audit row.

### 9.2 External-Action Pilot Rollout Gates

| Stage | Scope | Gate to advance |
| --- | --- | --- |
| **Internal, draft-only** | Scheduled internal research brief with bounded child; manager reviews artifact. | Full trace across assignment, blocker, result, and restart; no external write tools. |
| **SaaS shadow pilot** | Support webhook queues draft reply per delivery; two isolated customer histories; mock action service. | No duplicate acceptance/action on retry; zero internal updates in customer threads; interruptions visible/recoverable. |
| **One live action** | Single reviewed action (e.g., send reply) under explicit operator approval. | Integration receipts, limits, workspace hold, and unknown-outcome reconciliation verified. Refunds/production mutations stay out of pilot. |

**Hold/rollback rule:** On cross-conversation routing, untracked external actions, unreliable stop, or unattributed spend, hold the workspace, disable the affected action, and reconcile the external record before resuming. Never substitute a model retry for reconciliation.

## 10. Non-Goals, Invariants, and Pitfalls

### 10.1 Non-Goals

| Non-goal | Reason |
| --- | --- |
| Multi-user/RBAC/SaaS hosting, TLS, per-user identity | Q1 — loopback + single credential; tunnel/relay for webhooks |
| Actor framework, supervisor tree, second event bus | D5 — `tokio` over `SessionRegistry` suffices |
| Built-in platform bot SDKs | Q10 — webhooks + MCP + connectors |
| Hub UI/deps in `meerai-tui` or GUI/Dart/FRB in root Cargo workspace | D9, V2-Q4 — strict boundary isolation |
| Embedded React WebView or Flow Board / 6-tab Hub in Flutter | V2-Q1, V2-Q8 — headless daemon + Secretary Chat |
| Moving kernel logic to Dart or building the external remote web app | V2-Q4 |
| Auto-approving tool calls or hub/orchestrator bypass | Q2, Q5 — no second auth path beside `PolicyEngine` |
| Orchestrator creating/reading webhook tokens | Operator-only vault management |
| Destructive compaction pruning or pruning `session_events` | Q7, D11 — session log is authoritative |
| Blind auto-replay of interrupted write/execute/external turns | Q8 — inspect/rewind first |
| Second turn loop, unbounded single turn, `hub_threads` table | Bounds stay (`run_deadline_secs`, `MAX_LOOP_TURNS`); D8 |
| Trigger changing model/mode/workspace/permissions | D6, R8 |
| New scheduler crate | D7 — `jiff` 0.2 in-house parser |
| Template gallery / marketplace / replacing `subagent-run` | Out of scope; `hub-assign` is async roster path |
| Silent post-crash resume, 3-level meta-orchestrator, direct worker-to-worker messaging | R14, Q3, §5.3 |
| Auto-trusting/importing `.meerai/hub.yml` or `.meerai/hooks.json` | D10, R33 |
| Pushed full worker reports or unlinked cross-workspace access | R21, R34 |
| MCP endpoint enabled by default, or secrets in `hub_audit` | D11 |

### 10.2 Invariants

1. **Supervisor, not runtime:** Sends `AgentCommand`, reads lifecycle events; never runs tools, opens files, or holds a model client.
2. **One writer per fact:** Inbox projected from log; threads are `sessions` rows; spend read from `usage_ledger.agent_id`.
3. **Trigger is prompt (+ `thread_key`) only:** Authority-widening fields dropped before `PolicyEngine`; external input screened.
4. **Transactional claim:** Schedule advance + claim run in one `BEGIN IMMEDIATE` transaction.
5. **No silent restart resume:** Reconcile to `interrupted`, heal idempotently, emit `hub_restarted`. Never call `Session::open` from reads.
6. **No second approval path:** `ApprovalRequested` answered only by operator via `SessionRegistry::decide_approval`; connectors call only `HubRunner` operator decision methods after identity verification.
7. **Manager-first questions:** Worker `QuestionAsked` parks and wakes orchestrator (answer or escalate to `SessionRegistry::answer_question`).
8. **Hub owns deadlines & turn slots:** `max_turn_secs = 0` on hub sessions; active-only `run_deadline_secs`; parked runs release slots and write locks.
9. **Durable concurrency & spend:** `RoutingCoordinator` USD cap stays `None`; semaphore + write locks + `usage_ledger.agent_id` checked pre-dispatch and mid-run.
10. **Loopback stays loopback:** No non-loopback bind, TLS, or proxy logic in `meerai-hub`; outbound long-polling connectors never expose the daemon off `127.0.0.1`.
11. **Crate & profile boundary:** `meerai-hub` mounted by `meerai-daemon`; zero hub code/deps in `meerai-tui` or `meerai-protocol`; Agent, Hub, and Studio profiles strictly isolated.
12. **Flat 2-level org & allowlisted links:** One active orchestrator per workspace; cross-workspace `403`; `hub-message_orchestrator` requires enabled `hub_workspace_links`; workers isolated from `hub-*`, ungranted `subagent-run`/`acp-run`, `workspace-cd`, siblings.
13. **Non-blocking, clamping delegation:** `hub-assign` returns immediately; worker settings clamp to orchestrator ceilings.
14. **Lossless lifecycle & bounded wake-ups:** `WorkerExited` on crash; separate lifecycle channel (no `ItemDelta`); `notify_manager` + `hub.max_chain_depth`; `hub-follow` caps at `hub.report_max_chars`.
15. **Live amend via `drain_inbox`:** `Steer`, `SetPermissionMode` (dynamic `plan_mode`), `SetBudget` apply at step boundary with transcript notice.
16. **Non-destructive compaction + external state:** Idle/manual `AgentCommand::Compact` shadows via `CompactionSummary`; `hub_tasks` + `RuntimeContext` hold live state; never rewrite `session_events`.
17. **Side-effect-safe recovery & write isolation:** Read-only may auto-continue; write/execute/external require inspection (`hub-rewind`). `shared_lock` default, `git_worktree` opt-in.
18. **Single daemon & workspace-scoped trust:** One lockfile-guarded engine; `.meerai/hub.yml` and `hooks.json` require explicit trust; workspace MCP auto-trusted on clean create/UI edits (pre-existing repos stay `NeedsTrust`), creds in `vault_secrets`; `.meerai/tools/*.yml` run in `ExecutionWorld` as `Shell`/`Execute` (disabled in `plan`/`readonly`, `support`/`content` get only trusted tools listed in `capabilities.tools`); external working dirs never scanned.
19. **Durable signals & dispatch hold:** `hub_signals` records wake-ups before delivery; `hub_workspaces.dispatch_held` holds queued/scheduled/webhook work across restarts; pausing holds queued runs; settled runs clear `hub_tasks.active_run_id`.
20. **Fixed orchestrator & read-only modes:** Orchestrators locked to `auto` (`ApprovalMode::Auto`); optional `delegate_only` keeps `tool_profile: full` while restricting `allowed_tools` to read-only + `hub-*`. `PolicyEngine::plan` stays unconditionally read-only.
21. **History & secrets hygiene:** Never hard-delete `hub_agents` referenced by `hub_runs`; no secrets in logs, DTOs, workspace files, `server.yml`, or Flutter storage; explicit confirmation on all destructive actions.

### 10.3 Hub v2 Pitfalls and Mitigations

| Pitfall | Mitigation |
| --- | --- |
| `ON DELETE CASCADE` wipes `hub_runs` | Soft-terminate; prune with expired runs under `run_retention_days`. |
| Global `UNIQUE(name)` blocks respawns | Partial unique index `WHERE state != 'terminated'` per workspace. |
| `MemoryToolset::with_read_only(true)` blocks readonly workers | Structural `V2-Q6` isolation under `approval_mode = "ask"`. |
| Scheduled worker killed while `parked` | Teardown only on terminal states (`Done`, `Failed`, `Cancelled`, `Interrupted`). |
| Dirty `GitWorktree` lost | Check git status first; keep dirty worktree and notify Orchestrator. |
| `check-crate-boundaries.py` fails after archive | Drop `meerai-web-core` and guard `meerai-client-core`. |
| Missing/unsigned FRB lib in installers | Bundle and sign `meerai-desktop/rust` lib alongside `meerai`. |

## 11. Phases, Backlog, and Open Questions

### 11.1 Shipped Phases

| Phase | Scope | Status |
| --- | --- | --- |
| 0 | Design spec (`docs/hub.md`, crate boundaries, non-goals) | **Done** |
| 1 | `meerai-hub` engine, schema `v3`, lockfile, `hub` feature, discovery, workspace UI, manual run | **Done** |
| 2 | Reconciler, `hub_runs`, lossless lifecycle + `WorkerExited`, inbox + interrupted re-run, `usage_ledger.agent_id`, semaphore + write lock, `max_turn_secs = 0`, bounded live window | **Done** |
| 3 | Cron/interval triggers, `BEGIN IMMEDIATE` claim-on-tick | **Done** |
| 4 | Webhook ingress, AEAD vault tokens (`kind = 'webhook'`), `thread_key`, screening | **Done** |
| 5 | `hub_tasks`, `RuntimeContext` brief, `hub-*` manager tools, `hub_workspace_links`, `.meerai/hub.yml` sync, `notify_manager`, `chain`, stall watchdog, `hub_restarted`, dynamic `plan_mode` + `SetBudget`, idle compaction | **Done** |
| 6 | Worker isolation (`403` guards, role-gated `hub-*`, reserved `"hub"`, profile/capability scoping, `git_worktree`, unique active orchestrator index, cross-workspace `403`, untrusted project enforcement) | **Done** |
| A | Autonomous kernel ([§1.1](#11-autonomous-kernel-split)): schema `v8`, rolling caps, timezone crons, blueprint capabilities, trusted custom tools, channel connectors ([hub-connectors.md](hub-connectors.md)) | **Done** |
| B | Schema `v16`: durable `hub_signals`, `hub_workspaces.dispatch_held`, clearing `hub_tasks.active_run_id`, `hub.progress_check_secs`, `hub.max_workers`, drop `hub_webhook_dedup` | **Done** |
| DH 1–5 | Delegation hardening ([§5.4](#54-delegation-hardening)): exact run control, `hub-ops`, child permissions/cost, `hub_ingress` (`v13`), pilot harness | **Done** |
| UI 1–7 | Attention model, shared primitives, collapsible lanes, `/hub/attention` routes ([§6.3](#63-ui-attention-model-and-accessibility)) in legacy web app | **Done** (archived) |
| V2 1–6 | Headless daemon, `meerai-client-core`, schema `v19` ephemeral workers & typed memory, remote access hardening, FRB v2, `meerai-desktop` Hub/Agent UI ([§6.4](#64-headless-daemon-remote-access-and-flutter-desktop-v2)) | **Implemented** |

### 11.2 Autonomous Backlog (Phase B / C)

| Phase | Item | Scope |
| --- | --- | --- |
| B | **Vault secret bindings for `.meerai/tools/*.yml`** | `auth` / `env_keys` backed by encrypted `vault_secrets` (matching `.mcp.json`) |
| B | **Webhook rate limits, priority queues & attachments** | Prevent customer webhooks from starving `hub.max_concurrent_runs`; staged attachments on `WebhookPayload` |
| B | **Generic workflow fields on `hub_tasks`** | `priority`, `depends_on`, `due_at_ms`, `artifacts_json` for PM → Dev → QA → Ops pipelines |
| B | **Generic outbound webhook event sink** | Signed JSON webhooks for `ApprovalRequested`, `PermissionRequested`, `QuestionEscalated`, `RunFailed`, `BudgetThreshold` |
| B | **Skill editor & catalog refresh in Hub UI** | View/create/edit `.meerai/skills/*/SKILL.md` in Workspace Settings |
| C | **Git branch/PR/merge + `dev`/`staging`/`prod` isolation** | Named branches, PR review handoff, worktree cleanup on `git_worktree`, env-scoped credentials/MCPs |
| C | **Run & thread retention pruning** | Scheduled cleanup of old `hub_runs` and archived customer `sessions` |
| C | **OS service unit generator (`launchd` / `systemd`)** | Generate/validate restart-on-boot units for daemon without embedding a daemonizer |
| C | **Company KPI summary & prompt/skill eval runner** | Response time, escalation rate, pass rate, cost per department; regression checks for skills/instructions |

### 11.3 Open Questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Is one default thread per non-webhook worker enough, or add rotation? | Usage after Phase 1 |
| 2 | Does a parked run hold its next scheduled fire or skip? | Phase 3 observation |
| 3 | Per-agent provider credentials vs. single vault key per provider? | User request for per-agent billing |
| 4 | Default run-history retention window? | Phase 5 volume |
| 5 | Per-trigger JSON extraction mapping for raw third-party webhooks? | Phase 4 review |
| 6 | Optimal `hub.compact_after_turns` (`24`) and `hub.idle_compact_watermark_pct` (`60%`) defaults? | Phase 5 measurement |

## 12. Verification Commands

```sh
cargo test -p meerai-store -p meerai-agents -p meerai-engine -p meerai-hub
cargo test -p meerai-common -p meerai-daemon -p meerai-cli
cargo test -p meerai-agents subagent
cargo build -p meerai-cli --features web
make prompt-lint
make desktop-test
make verify
```

Additional checks:
- **Boundary check:** `python3 scripts/check-crate-boundaries.py`
- **Flutter analysis:** `flutter analyze` in `meerai-desktop/`
- **Archived web UI baseline (historical):** `npx tsc --noEmit`, `npx oxlint`, and `npx vitest run --pool=threads` (use `--pool=threads` if `pnpm test` hits `kill EPERM`)
- **Delegation test requirements:** deterministic barriers for startup/delivery races, crash between acceptance and dispatch, reopened DB recovery, real Hub engine child restrictions, paused-manager inbox, two questions in one run, interrupted approval, and multi-surface acting on the same request.
