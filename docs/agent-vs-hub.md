# Agent Mode vs. Hub Mode

Compares interactive Agent mode (`RuntimeProfile::Agent`) and autonomous Hub mode (`RuntimeProfile::Hub`): what they share, what stays strictly isolated, how `<workspace>/.meerai/` behaves in each, and the security and trust rules that govern both.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-03 |
| **Audience** | Contributors, operators, security reviewers, and browser/TUI users |
| **Scope** | `meerai-common/src/profile.rs`, `meerai-engine/src/{runtime,hub,host,host/opener,toolsets,custom_tools}.rs`, `meerai-mcp/src/{setup,workspace_config,auth}.rs`, `meerai-hub/src/{runner,workspace,workspace_catalog,blueprint,discovery,profile}.rs`, `meerai-web/src/server/hub.rs`, `meerai-web/app/` |
| **Related** | [hub.md](hub.md) · [browser-ui.md](browser-ui.md) · [studio.md](studio.md) · [threat-model.md](threat-model.md) · [harness-internals.md](harness-internals.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Meerai runs two isolated runtime profiles in the same workspace:

- **Agent mode (`RuntimeProfile::Agent`)** serves interactive single-session coding and research in `meerai tui`, headless `meerai` CLI runs, and Agent mode in the standalone Flutter desktop app (`meerai-desktop`).
- **Hub mode (`RuntimeProfile::Hub`)** serves multi-workspace, Secretary-led team orchestration in Hub mode of `meerai-desktop`, backed by `meerai-hub` and managed via `meerai auth --hub` / `meerai config --hub`. The legacy browser SPA and Hub Flow Board are archived under `archive/`.

In `meerai web`, both runtimes boot side by side via [`meerai-engine/src/runtime.rs`](../meerai-engine/src/runtime.rs) and [`meerai-engine/src/hub.rs`](../meerai-engine/src/hub.rs) behind a single `ServeAuth` gate, while keeping separate config directories, databases, credential vaults, session registries, and discovery rules.

## 2. Side-by-Side Comparison

| Dimension | Agent Mode (`RuntimeProfile::Agent`) | Hub Mode (`RuntimeProfile::Hub`) |
| --- | --- | --- |
| **User surfaces** | `meerai tui`, headless `meerai`, `meerai-desktop` (Agent mode) | `meerai-desktop` (Hub mode, Secretary chat); `meerai-tui` has zero `meerai-hub` dependency |
| **Process & locking** | TUI is multi-instance; web shares `web.lock` | Single-instance inside `meerai web` (`web.lock`) |
| **User config root** | `<config_dir>/meerai/` | `<config_dir>/meerai/hub/` |
| **User data & DB root** | `<data_dir>/meerai/meerai.db` (`MEERAI_DB_PATH`) | `<data_dir>/meerai/hub/meerai.db` (`MEERAI_HUB_DB_PATH`) |
| **Encrypted vault & env passphrase** | `vault_secrets` (`providers`) in Agent DB; `MEERAI_VAULT_PASSPHRASE` | `vault_secrets` (`providers`, `webhooks`, `mcp`) in Hub DB; `MEERAI_HUB_VAULT_PASSPHRASE` |
| **Provider / model env overrides** | `MEERAI_PROVIDER`, `MEERAI_MODEL` | `MEERAI_HUB_PROVIDER`, `MEERAI_HUB_MODEL` |
| **CLI targeting** | `meerai auth`, `meerai config` | `meerai auth --hub`, `meerai config --hub` |
| **Execution model** | Single interactive session per tab; ad-hoc subagent calls via `subagent-run` | Flat 2-level team per workspace: 1 persistent Orchestrator (Secretary) + on-demand ephemeral and scheduled workers with per-worker-type persistent memory (`worker_type:<id>`), durable tasks, schedules, webhooks, and inline approvals |
| **Approval modes** | User selects `plan`, `ask`, or `auto` per session | **Orchestrator**: locked to `auto` (with optional non-blocking **Delegate only** preset restricting direct edits without lowering worker ceilings). **Workers**: `plan`, `ask`, or `auto` clamped to ceiling and `tool_profile` |
| **MCP discovery & trust** | Global `<config_dir>/meerai/.mcp.json` + project `<workspace>/.mcp.json`; SHA-256 byte-bound trust prompt; project tightens only | Workspace-only `<workspace>/.meerai/mcp.json` + `<workspace>/.mcp.json`; auto-trusted on explicit workspace creation and Settings edits (pre-existing repos on `register_workspace` require explicit trust); credentials encrypted in SQLite `vault_secrets` (`kind = 'mcp'`) |
| **Subagent & skill discovery** | Built-ins + user `<config_dir>/meerai/{agents,skills}` + packs + project `.meerai` / `.agents` / `.claude` | Built-ins + workspace-only `.meerai` / `.agents` / `.claude` via `load_workspace_only_definitions`; UI manages `.meerai/agents/*.md` and disables via `.meerai/settings.yml` |
| **Tools & custom tools** | Built-in toolsets + trusted MCP | Built-in toolsets + sandboxed `.meerai/tools/*.yml` custom script tools (`PermissionAction::Shell` / `EffectClass::Execute`, disabled in `plan` & `readonly`) + `.meerai/settings.yml` `disabled_tools` + Hub role tools (`hub-*`) + workspace-only capability pickers |
| **External working dirs** | Outside-workspace reads/writes prompt for literal resource grant | Registered external dirs allow worker read/write without outside-workspace prompt; reserved for worker data & temp scripts, never scanned for discovery |
| **Hooks** | `<config_dir>/meerai/hooks.json` + explicitly trusted `<workspace>/.meerai/hooks.json` | `<config_dir>/meerai/hub/hooks.json` + explicitly trusted `<workspace>/.meerai/hooks.json` |
| **Instructions & memory** | Injects the base system prompt, `<workspace>/AGENTS.md`, `<workspace>/.meerai/instructions.md`, and session memory | Injects the same base + workspace instructions (scaffolds `.meerai/instructions.md` on workspace creation), plus per-agent instructions, `.meerai/prompts/orchestrator.md`, and the orchestrator runtime brief |

## 3. What Is Shared (Inherited from Meerai Root and Host)

These components and inputs come from shared Meerai crates, compiled built-ins, or the host process ([`meerai-engine/src/runtime.rs`](../meerai-engine/src/runtime.rs), [`meerai-agents/src/prompt.rs`](../meerai-agents/src/prompt.rs)):

1. **Compiled built-in catalogs:**
   - Built-in LLM provider and model catalog in [`meerai-common/models.yml`](../meerai-common/models.yml).
   - The base system prompt and every other model-facing prompt string in [`meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs).
   - Built-in toolsets (`code-*`, `retrieval-*`, `lsp-*`, `web-*`, `skill-load`, `subagent-run`, `question-ask`).
   - Built-in subagents (`explore`, `plan`, `build`, `review`, `research`, `general`).
   - Starter worker templates (`explorer`, `planner`, `implementer`, `reviewer`, `integrator` in [`meerai-hub/src/templates.rs`](../meerai-hub/src/templates.rs)).
2. **Core harness engine and security primitives:**
   - Single `SessionHost` turn loop, `PolicyEngine`, `HookEngine`, OS sandbox (`ExecutionWorld`), `RoutingCoordinator`, and event-sourced JSONL session logs.
3. **Browser host & appearance in `meerai web`:**
   - Single `web.lock`, HTTP/SSE server, and `ServeAuth` gate ([`meerai-web/src/server/hub.rs`](../meerai-web/src/server/hub.rs)). External webhooks bypass `ServeAuth` only on `/api/hub/hooks/{id}` and authenticate using their own trigger secret.
   - Browser UI color scheme (`Appearance`).
4. **Process environment fallbacks:**
   - Standard provider API key env vars (used as fallback when a profile's SQLite vault holds no key for that provider), connect-time `${VAR}` expansion for stdio/HTTP MCP configs, and `MEERAI_TRUST_PROJECT_HOOKS`.

## 4. What Is Strictly Isolated Between Profiles

Defined in [`meerai-common/src/profile.rs`](../meerai-common/src/profile.rs) and enforced by separate runtime instances in `meerai-engine`:

- **Separate config directories:** `<config_dir>/meerai` (Agent) vs. `<config_dir>/meerai/hub` (Hub). Hub custom provider definitions (`providers.yml`) and Hub user hooks (`hooks.json`) live only under `meerai/hub/`.
- **Separate SQLite databases and vaults:** `<data_dir>/meerai/meerai.db` vs. `<data_dir>/meerai/hub/meerai.db`. Provider API keys, OAuth tokens, Hub webhook secrets (`kind = 'webhook'`), Hub MCP credentials (`kind = 'mcp'`), and Hub workspace env secrets (`kind = 'env'`) in [`meerai-providers/src/secrets/vault.rs`](../meerai-providers/src/secrets/vault.rs) never leak between Agent and Hub. Hub **Connect providers** settings offer an explicit one-click **Copy keys from Agent vault** action (`POST /api/hub/providers/copy-from-agent`) that copies missing API key and OAuth entries on demand without overwriting existing Hub keys, while default provider and model settings live per workspace in Workspace settings (`POST /api/hub/workspaces/models`). Resetting one vault leaves the other intact.
- **No inheritance from Agent global config:** Hub never reads `<config_dir>/meerai/.mcp.json`, `<config_dir>/meerai/agents/`, `<config_dir>/meerai/skills/`, Agent's `providers.yml`, or installed Agent packs. Hub agents only see built-ins plus items discovered inside the target Hub workspace directory.
- **Separate session storage and registries:** Hub session transcripts live under `<data_dir>/meerai/hub/sessions/`, never mixed into the Agent sessions list.

## 5. Workspace Directory (`<workspace>/.meerai/`) and Root Files

### 5.1 Files inside `<workspace>/.meerai/` and workspace root

| Path | Agent Mode Behavior | Hub Mode Behavior |
| --- | --- | --- |
| `<workspace>/.meerai/config.jsonc` | Ignored | Primary store for Hub workspace defaults (`default_provider`, `default_model`, `default_effort`, `default_temperature`, `budget`) and scheduled cron definitions (`crons`); scaffolded with `$schema` (`https://meerai.packvision.xyz/schemas/workspace-config.schema.json`) on workspace init without overwriting existing files; pre-existing crons require SHA-256 trust |
| `<workspace>/.meerai/notifications.jsonc` | Ignored | Per-workspace Hub run notification log managed by Meerai Hub |
| `<workspace>/.meerai/mcp.json` | Ignored (standalone Agent/TUI uses only `.mcp.json` + global `.mcp.json`) | Primary store for workspace-managed MCP servers edited in Hub Workspace Settings; merged ahead of root `.mcp.json`; auto-trusted on workspace creation and UI edits |
| `<workspace>/.mcp.json` | Discovered alongside global `.mcp.json`; tighten-only; requires SHA-256 byte-bound trust prompt | Discovered alongside `.meerai/mcp.json` (`.meerai/mcp.json` wins on collisions); requires explicit **Trust workspace MCP** when pre-existing on a registered repo |
| `<workspace>/.meerai/settings.yml` | Tighten-only project settings (permissions, budgets, `disabled_tools`, `disabled_subagents`); drops `allow`, `providers`, `approval_mode` | Same tighten-only rules, plus Workspace Settings toggles (`Disable`/`Enable` tools & subagents) persist `disabled_tools` and `disabled_subagents` here |
| `<workspace>/.meerai/instructions.md` | Read (32 KiB cap) and injected into the system prompt | Same, plus newly created Hub workspaces write a starter `.meerai/instructions.md` if missing |
| `<workspace>/AGENTS.md` | Read (32 KiB cap) and injected into the system prompt | Same (`32 KiB` rule cap) |
| `<workspace>/.meerai/agents/*.md` | Loaded with `.agents/` and `.claude/` after user/pack definitions | Loaded workspace-only (before `.agents/` and `.claude/`); Hub Workspace Settings creates, edits, toggles (`enabled`), and deletes `.meerai/agents/<id>.md` |
| `<workspace>/.meerai/tools/*.yml` | Ignored (Hub-only) | Loaded and managed from Hub Workspace Settings via [`meerai-common/src/workspace_tools.rs`](../meerai-common/src/workspace_tools.rs); runs inside `ExecutionWorld` (`CustomWorkspaceToolset` in [`meerai-engine/src/custom_tools.rs`](../meerai-engine/src/custom_tools.rs)) as `PermissionAction::Shell` / `EffectClass::Execute` (disabled in `plan` & `readonly`) |
| `<workspace>/.meerai/skills/**` | Loaded with user/pack/fallback skills for `skill-load` | Loaded workspace-only (with `.agents/skills`, `.claude/skills`) for `skill-load` |
| `<workspace>/.meerai/hooks.json` | Loaded only when trusted by project path or `MEERAI_TRUST_PROJECT_HOOKS` | **Never auto-trusted**; requires explicit operator trust action in Hub Workspace Settings |
| `<workspace>/.meerai/hub.yml` | Ignored | Team blueprint (`orchestrator` + `workers`); **never auto-imported** on startup, requires explicit import in Hub Workspace Settings; operator export clamps `auto` worker mode to `ask` and writes no secrets or trust flags |
| `<workspace>/.meerai/board.json` | Ignored | UI-only spatial layout, sticky notes, and groups for Hub Flow Board (`base_sha256` optimistic lock); grants zero runtime capabilities or trust |
| `<workspace>/.meerai/bin/` & `<workspace>/.meerai/tmp/` | Ignored | Curated standalone binaries (`bun`, `uv`, `rg`, `just`) cached under `<data_dir>/meerai/hub/bin/` (isolated from Studio's `<data_dir>/meerai/studio/bin/`), managed via neutral `meerai-host::binaries` and Hub Workspace Settings -> **Safety & Integrations**. `.meerai/bin/` + `<hub_data_dir>/bin/` are prepended to agent and managed connector `PATH`. Writable agents create `.meerai/tmp/` and receive `TMPDIR`/`TEMP`/`TMP`/`UV_CACHE_DIR`/`BUN_INSTALL_CACHE_DIR`; `readonly`/`plan` agents do not create `.meerai/tmp/` or receive writable temp env vars. `binary` permission requests (`hub-request_binary`, `hub-request_permission(kind="binary")`) are operator-only (`escalated`) and never widen agent profiles; `hub-list_binaries` is read-only |

### 5.2 External Working Directories (Outside Workspace Root)

In Hub workspaces, operators can register additional directories outside `<workspace>/` during workspace creation or in Workspace Settings -> **External Working Directories** (with `Read` or `Edit` permission), and attach a subset to specific workers via **+ Pick External Dir**:

- **Intended purpose:** Let workers work on external paths, store task outputs/data, and create, reuse, or delete temporary scripts without triggering outside-workspace approval prompts.
- **Discovery exclusion rule:** Hub **never** scans external working directories for `.meerai/`, `.mcp.json`, agents, subagents, skills, hooks, custom tools, or `hub.yml`. Discovery runs strictly inside `<workspace>/`.

## 6. Rules and Invariants

### 6.1 Configuration and policy rules

1. **Project files tighten, never grant.** In both modes, `<workspace>/.meerai/settings.yml` drops `allow` rules, ignores `approval_mode`, `providers`, and `sessions`, and clamps budgets ([`meerai-common/src/settings/merge.rs`](../meerai-common/src/settings/merge.rs)).
2. **Project hooks stay untrusted by default.** Both Agent and Hub ignore `<workspace>/.meerai/hooks.json` until explicitly trusted.
3. **Agent definitions and custom tools never bypass policy.** Agent definitions add prompt text and tighten-only rules (`Effect != Allow`). Custom workspace tools (`custom-<id>`) run inside `ExecutionWorld` (the OS sandbox) and always require `PermissionAction::Shell` with `EffectClass::Execute` (or `External` for network-declared tools) — they are disabled in `plan` mode and `readonly` profiles so a checked-in YAML cannot self-declare `read` to bypass approvals. Neither agent definitions, skills, hooks, MCP servers, nor ACP backends form a security boundary.

### 6.2 MCP trust and secret storage split

Trust binds to the SHA-256 of the file bytes in both modes, so editing the file drops trust. The
difference is who grants it: Agent prompts once per project and stays untrusted in headless runs;
Hub auto-trusts on clean workspace creation and Workspace Settings edits, while pre-existing
`.mcp.json` files and `.meerai/config.jsonc` crons stay `NeedsTrust` until reviewed. Controls and
residual risk: [threat-model.md](threat-model.md) §2.10.

Secrets never enter JSON files or transcripts. Connect-time `${VAR}` / `{env:VAR}` /
`${VAR|default}` expansion runs in `meerai-mcp`; Hub MCP credentials (OAuth 2.1, Bearer, Env) are
encrypted in Hub `vault_secrets` (`kind = 'mcp'`) via `McpAuthResolver`
([`meerai-mcp/src/auth.rs`](../meerai-mcp/src/auth.rs)). Workspace env values live in
`vault_secrets` (`kind = 'env'`) and are injected as `$VAR` only into an explicitly granted
worker's subprocesses; `hub-env_get` returns raw values only for non-secret keys and parks the run
via `HubParkedReason::Env` until the operator or orchestrator fulfils it.

### 6.3 Hub governance rules

1. **Orchestrator mode is locked to `auto`.** Hub normalizes orchestrator `approval_mode` to `"auto"` across creation, registration, updates, blueprint import, startup reconciliation, `set_session_mode`, `amend_run`, and the browser UI (`Auto (fixed)`). An optional **Delegate only** execution preset (also configurable via `orchestrator.delegate_only` in `.meerai/hub.yml`) restricts the Orchestrator's `allowed_tools` to read-only inspection plus `hub-*` coordination tools (and omits `subagent-run`) while keeping its `tool_profile` at `full` so workers are not clamped, and skips the workspace write lock so the Orchestrator wakes immediately while writing departments run in parallel.
2. **Workers are strictly scoped and clamped.** Every worker's `approval_mode`, `tool_profile`, and capabilities (MCPs, subagents, tools, external dirs) clamp against the active orchestrator ceiling, Hub workspaces isolate worker sessions from mutating Hub routes (`403` in [`check_worker_session_guard`](../meerai-web/src/server/hub.rs)), and worker capability pickers expose only items discovered in the current workspace.
3. **One active orchestrator per workspace, flat 2-level tree.** Cross-worker communication routes through the orchestrator; cross-workspace messaging is deny-by-default unless explicitly enabled via `hub_workspace_links`.

## 7. Planned Third Profile: Studio Mode

**Status: Implemented.** A third strictly isolated profile — **Studio** (`RuntimeProfile::Studio`, `studio/meerai.db`, `MEERAI_STUDIO_*`, `/api/studio/*`, `studio_*`, `meerai-studio*`) — handles interactive creative and AI production ([studio.md](studio.md)).

- **Hub vs. Studio boundary:** Hub owns background autonomous operations (persistent orchestrators, schedules, webhooks, channel connectors, inbox approvals). Studio owns interactive production (games, video, audio, design, AI prompts/evals, visual diffs, and exports).
- **Strict isolation:** Neither profile inherits config, database rows, or vault secrets from the other. `meerai-hub` and `meerai-studio*` carry mutual `FORBID` crate-boundary rules in `scripts/check-crate-boundaries.py`. Put shared plumbing (`SessionHost`, `RoutingCoordinator`, `McpAuthService`, `MemoryScope`, `PolicyEngine`, `ExecutionWorld`, `LazyToolset`) only in neutral lower crates.
