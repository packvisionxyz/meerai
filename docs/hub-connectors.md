# Hub Connectors

Platform-agnostic connector primitive and `hub_v1` bridge-server protocol in `meerai-hub`, enabling workspaces to run external channels without compiling platform SDKs into `meerai`.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-18 |
| **Audience** | Maintainers of `meerai-hub`, `meerai-store`, `meerai-web-protocol`, `meerai-web`, workspace orchestrators, security review |
| **Scope** | `.meerai/connectors/*.yml`, `hub_v1` protocol, generic `http` adapter, local server supervision, official packs, `meerai-hub/src/connector*.rs`, `hub_connector_*` tables, `hub-connector_*` & `hub-wait` tools, declarative panel |
| **Related** | [hub.md](hub.md) · [threat-model.md](threat-model.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [architecture.md](architecture.md) |

## 1. Overview & Boundaries

- **Kernel owns:** manifest validation, per-connector SHA-256 trust, AEAD secret vault/requests, optional local server supervision on loopback, outbound `push`/`poll` transport, `hub_v1`/`http` adapters, inbound security/dedup/budgeting, two-way reply routing, single-path operator decisions, audit logging, official pack install (`connector_packs.rs`), and declarative panel rendering.
- **Workspace owns:** `<workspace>/.meerai/connectors/<id>.yml` and optional bridge code under `<workspace>/.meerai/connectors/<id>/` (created by `integrator`, installed from `packs/connectors/<id>/`, or edited by operator).

```mermaid
flowchart LR
  Ext["External Channel\n(Discord/Telegram/etc.)"]
  Bridge["Bridge Server\n(hub_v1 local or remote)"]
  Kernel["Hub Connector Runtime\n(push / poll, allowlist,\nscreen_untrusted_text, dedup)"]
  Runner["HubRunner\n(inbox decisions,\nOrchestratorRun)"]
  Ext <--> Bridge
  Bridge <-- "GET /events · POST /messages,/resolved" --> Kernel
  Kernel --> Runner
```

Core boundaries (keeping [hub.md](hub.md) invariants):
- **Zero platform adapters in kernel:** `connector_runtime.rs` ships no channel-specific protocol code. Official packs are versioned `hub_v1` bundles validated and trusted identically to custom connectors.
- **Inbound webhooks stay on Hub triggers:** Connectors do not expose inbound webhook ports on `meerai web`; use `POST /api/hub/hooks/{trigger_id}`.
- **Managed local servers are not a sandbox:** Local bridge processes run as external host processes outside `ExecutionWorld` (same trust class as MCP stdio servers, [threat-model.md](threat-model.md) §2.10).

## 2. Implementation Summary

### 2.1 Manifest Loader & Trust (`crates/meerai-hub/src/connector.rs`)

- Loads/validates/saves/deletes `<workspace>/.meerai/connectors/<id>.yml` (or `.yaml`, max `64 KiB`). Symlinks inside `.meerai/connectors/` or `.meerai/connectors/<id>/` are rejected.
- `id`: `[a-z0-9_-]{1,32}` (`validate_custom_tool_id`). Optional `pack: { id, version }`. `transport`: `push | poll`. `protocol`: `hub_v1 | http`.
- **Target (mutually exclusive):** `base_url` (`https://` or loopback `http://127.0.0.1` / `localhost` / `[::1]`, no userinfo/query/fragment) OR `server` (`command`, `args`, workspace-relative `cwd`, `health_path`, `startup_timeout_secs` clamped `2..=120`, `restart_policy: never | on_failure`, `env`).
- **Limits:** Up to 16 `secrets` (`[A-Z_][A-Z0-9_]*`, unique, stored in AEAD vault under `env:<workspace>:<KEY>`) and 32 `config` entries (`[a-z_][a-z0-9_]*`, unique).
- **Per-connector SHA-256 trust:** `connector_sha256` hashes `<id>.yml` and all regular non-symlink files in `.meerai/connectors/<id>/` excluding `.venv`, `venv`, `__pycache__`, `node_modules`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.uv-cache`, `.git`, `.DS_Store` (max 512 files, `16 MiB`). Stored under `hub_trusted_connectors_v2` keyed by `<canonical_workspace>\0<connector_id>`. Saving config, rotating secrets, or deleting one connector never auto-trusts another.

### 2.2 `hub_v1` Protocol

- **Auth:** Managed servers get a per-launch 256-bit `MEERAI_CONNECTOR_TOKEN` (`Authorization: Bearer <token>`). Remote servers use manifest `auth` or request `headers`.
- **`GET <health_path>`** (default `/health`): Expects `200 OK` (`{"ok": true, "protocol": "hub_v1", "ready": true}`).
- **`POST /messages`:** Pushes `approval`, `question`, `permission`, `failed_run`, `completion`, `reply`, `message` with `protocol`, `event`, `workspace`, `workspace_name`, `connector_id`, `item_id`, `thread_key`, `chat_id`, `title`, `text`, `detail`, `actions` (`{id, label, decision, callback}`), optional `question`, and optional `questions` (`[{header, prompt, options, multi_select}]`). Multi-question/option `question` events leave `actions` empty for native choice UIs. Optional response `{"chat_id", "message_id"}` binds `external_chat` and `external_message_id`.
- **`POST /resolved`:** Notifies servers when an item resolves elsewhere (`item_id`, `external_message_id`, `chat_id`, `status`); ignores `404`/`405`.
- **`GET /events?cursor=<c>&wait_secs=<n>&limit=<m>` (`poll` only):** Long-polls `{"next_cursor", "events": [...]}` where events carry `event_key`, `kind` (`message | action`), `chat_id`, `thread_key`, `sender_id`, `sender_name`, `text`, `action_data`, `answer_text`, optional `answers`. `next_cursor` persists only after all events process.
- **`GET /ui` (optional):** Server-driven state (`fields`, `statuses`, `options`, `stats`), bounded/sanitized and redacted with `redact_text`. Ignores `404`/`405`.
- **`POST /actions` (optional):** Handles manifest-declared `custom` actions; receives `{protocol, workspace, connector_id, action_id, config}` (no vault secrets) and returns `{ok, detail?, error?, ui?}`.

### 2.3 Generic `http` Adapter (`crates/meerai-hub/src/connector_runtime.rs`)

- **Headers/query:** `auth`, `poll.headers`, `outbound.headers`, `poll.query` expand `{secret:KEY}`, `{config:KEY}`, `{cursor}`. Header values strip `\r`, `\n`, `\0`; path/query values are percent-encoded.
- **Body templates:** Escape `{text}`, `{title}`, `{workspace}`, `{detail}`, `{chat_id}`, `{thread_key}`, `{config:KEY}`, `{secret:KEY}`, `{cursor}`. `{actions}` always renders valid JSON (`[]`, default array, or `actions_template`).
- **Cursor:** `poll.cursor` supports `source: item_field | response_path`, `path`, `advance: replace | increment`, `initial`.
- **Responses:** Accepts any `2xx` (including `204` / empty / plain text); optional `message_id_path` and `chat_id_path`.

### 2.4 Managed Local Server Supervision (`crates/meerai-hub/src/connector_server.rs`)

- Max `4` per workspace; runs only when `Trusted`, `enabled: true`, and all declared secrets exist in vault.
- Spawned via `argv` (never `sh -c`) inside workspace-contained `cwd`.
- Env starts from `scrub_command_env` (`is_sensitive_env_with` in `crates/meerai-core/src/redact.rs`), adds `MEERAI_CONNECTOR_HOST=127.0.0.1`, `MEERAI_CONNECTOR_PORT`, `MEERAI_CONNECTOR_TOKEN`, `MEERAI_CONNECTOR_ID`, `MEERAI_WORKSPACE`, `MEERAI_CONFIG_JSON`, `PYTHONDONTWRITEBYTECODE=1`, `UV_PROJECT_ENVIRONMENT` (internal per-connector venv unless overridden), expanded `server.env`, and only `manifest.secrets`.
- Health poll allows up to `120 s` (initial `uv` install). `on_failure` uses `1..=16 s` exponential backoff; parks in `crash_loop` after 5 crashes in `120 s`.
- Bounded log buffer redacted with `redact_text` (`crates/meerai-agents/src/redact.rs`).
- Stops with `SIGTERM` (`3 s` grace, then kill) on disable, untrust, edit, delete, or shutdown.

### 2.5 Inbound Security & Two-Way Replies (`crates/meerai-hub/src/connector_runtime.rs`)

1. **Trust & secret gate:** Untrusted/disabled connectors never run, resolve secrets, or emit `hub_env_requests`.
2. **Sender/chat auth:** `inbound.sender_policy` defaults to `allowlist` (fails closed unless `allowed_senders`/`allowed_chats` matches; `open` must be explicit). Denials audit `connector.inbound` `denied`.
3. **Action callbacks:** `<prefix>:<short_id>:<action_id>` verifies workspace, connector id, `Pending` status, bound `external_chat`, and sender before calling `HubRunner::decide_inbox_approval`, `decide_permission_request_as_operator`, or `answer_inbox_question` (supports `decision`, `answer_text`, and `ap:<short_id>:answers`). Without a callback, `answer_text` with a valid `thread_key` resolves the latest pending Question/Approval in that thread (`DeclineWithReason` for approvals).
4. **Message dispatch:** Validates `thread_key` (rejects control chars and `hub-ops`), namespaces sessions as `connector:<id>:<thread_key>`, checks `check_agent_and_workspace_budget`, screens via `screen_untrusted_text`, wraps in `<untrusted_connector_message>`, deduplicates atomically via `hub_ingress`, and dispatches to `target_agent` (default: active orchestrator). Missing/inactive targets audit errors and set sticky `last_error`.
5. **Two-way replies:** When `reply_mode == final` (or `reply` in `outbound.notify`), records `HubConnectorItemKind::OrchestratorRun`; on `HubRunState::Done`, extracts final assistant text and sends `reply` to originating `chat_id` and `thread_key`. Orchestrators delegating to writers can call `hub-assign(wait: true)` or `hub-wait` to park on `HubParkedReason::Worker` and release the write lock.

### 2.6 Tools, Packs, Store & UI

- **Tools (`crates/meerai-hub/src/tools.rs`):** `hub-connector_schema` (Read), `hub-connector_list` (Read), `hub-connector_create` (Write, resets trust), `hub-connector_install_pack` (Write, resets trust), `hub-connector_update` (Write, resets trust & stops running tasks/servers), `hub-connector_test` (External), `hub-connector_send` (External, checks explicit `chat_id` against configured `chat_id`/`allowed_chats`), `hub-connector_remove` (Write), `hub-wait` (Control). All orchestrator calls audit `HubAuditActorKind::Orchestrator`.
- **Official packs (`crates/meerai-hub/src/connector_packs.rs`, `packs/connectors/`):** Bundled `hub_v1` packs (e.g. `telegram`). Updates preserve `enabled` and `inbound.target_agent` and reset trust to `NeedsTrust`.
- **Store (`crates/meerai-store/src/migrations/v17.sql`, `hub_connector.rs`):** `hub_connector_state` (cursor, merged config, `connected`, `last_error`, `last_poll_at_ms`, `updated_at_ms`) and `hub_connector_items` (`short_id` mapping for `approval`, `question`, `permission_request`, `orchestrator_run`).
- **API & UI (`crates/meerai-web/src/server/hub.rs`, `workspace-connectors-section.tsx`):** `install-pack`, `save`, `test`, `delete`, `trust`, `action` routes; pack catalog; inline **Review & Trust** card; auto fallback panel when `ui.panel` is empty; 14 row kinds; redacted `recent_logs`; `ui.*` binding; optional `confirm`; built-in/custom actions (`test`, `restart_server`, `reset_cursor`, `custom`).

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| Rich attachments in `hub_v1` | File/image attachment URLs or staged paths on `POST /messages` and `GET /events` | First multi-modal channel integration |
| Additional official packs | Slack, Discord, or Linear packs following `packs/connectors/telegram/` | Usage across workspaces |

## 4. Reference

### 4.1 Manifest Fields

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Unique connector id (`[a-z0-9_-]{1,32}`) |
| `title`, `description` | string | Display name and one-line purpose |
| `pack` | object \| null | Official pack metadata (`{ id, version }`) |
| `enabled` | bool | Start connector when trusted |
| `transport` | `push` \| `poll` | Outbound-only or outbound + inbound polling |
| `protocol` | `hub_v1` \| `http` | Bridge-server JSON protocol or generic HTTP mapping |
| `base_url` | string (opt) | Remote `https://` or loopback `http://` URL (mutually exclusive with `server`) |
| `server` | object (opt) | Local managed server (`command`, `args`, `cwd`, `env`, `health_path`, `startup_timeout_secs`, `restart_policy`) |
| `auth` | object (opt) | Shared header auth (`header`, `value` with `{secret:KEY}`) |
| `secrets` | list | Vault secret keys (`[A-Z_][A-Z0-9_]*`, max 16) |
| `config` | list | Non-secret config keys (`[a-z_][a-z0-9_]*`, max 32) with defaults |
| `poll` | object (opt) | Schedule, `long_poll_secs`, `timeout_secs`, `limit`, request mapping, `cursor` |
| `inbound` | object | `sender_policy`, `allowed_senders`, `allowed_chats`, `target_agent`, `reply_mode`, HTTP extraction paths |
| `outbound` | object | `notify` kinds, `path`, `resolved_path`, `method`, `headers`, `query`, `body`, `chat_id`, `actions`, `actions_template`, `message_id_path`, `chat_id_path` |
| `ui` | object | Declarative panel rows |

### 4.2 Panel Row Kinds

| Kind | Fields | Renders |
| --- | --- | --- |
| `status` | `label`, `source` | `StatusBadge` (`runtime.connected` or `ui.<key>`) |
| `info` | `label`, `source` | Read-only monospace (`runtime.*`, `config.<key>`, `ui.<key>`) |
| `secret` | `key`, `label`, `description` | Masked `Input` |
| `config` | `key`, `label`, `placeholder`, `description` | Single-line `Input` |
| `textarea` | `key`, `label`, `placeholder`, `description` | Multi-line `Textarea` |
| `select` | `key`, `label`, `options`, `options_source`, `description` | Dropdown merging static and `ui.<key>` options |
| `toggle` | `label`, `source` or `key`, `description` | `Switch` bound to `config.enabled` or boolean `<key>` |
| `action` | `label`, `endpoint`, `action_id`, `confirm` | `Button` (`test`, `restart_server`, `reset_cursor`, `custom`) + optional `ConfirmDialog` |
| `notice` | `label`, `text` or `source`, `tone` | Toned plain-text callout |
| `link` | `label`, `url` or `source`, `text` | Scheme-checked (`http://`/`https://`) link button |
| `copy` | `label`, `text` or `source` | Monospace value with copy button |
| `stats` | `label`, `source` | `StatStrip` bound to `ui.<key>` (default `ui.stats`) |
| `logs` | `label` | Collapsible redacted `recent_logs` viewer |
| `section` | `label`, `description` | Divider and heading |

Empty `ui.panel` auto-generates: `status`, `enabled`, server info (if managed), `secrets`/`config` inputs, `Test connection`, `Restart server` + `logs` (if managed), and `Reset cursor` (with `confirm`, if `poll`).

### 4.3 Outbound Events & Callback Format

- **Notify kinds:** `approval`, `question`, `permission`, `failed_run`, `completion`, `reply`, `message`.
- **Decisions:** `accept`, `accept_session`, `decline`, `grant`, `deny`.
- **Callback token:** `<prefix>:<short_id>:<action_id>` (`ap` for `approval`/`question`, `pm` for `permission_request`). Multi-question/option forms submit `ap:<short_id>:answers` with `answers: [{"header", "selected": [...]}]`.
- **Telegram questionnaire UI:** Official Telegram pack renders step-by-step single-choice, multi-choice (`Next`/`Submit`), `Back`, and `Other (reply)` cards when `questions` is present and `actions` is empty.

### 4.4 Pack Extension Contract (`EXT_API_VERSION = 1`)

Official `hub_v1` packs load workspace-owned extensions from `<workspace>/.meerai/connectors/<id>/` without modifying pack files. Pack updates preserve extensions, do not falsely trigger updates when extensions differ, and any extension edit resets `connector_sha256` trust.

- **`extensions.yml`** (optional, no symlinks, `version: 1`):
  - `suppress_events`: outbound event names to drop.
  - `commands` (max 100, `[a-z0-9_]{1,32}`, cannot override `whoami`): `mode: orchestrator` (default; `prompt_template` with `{args}`/`{text}` or `prompt_prefix`, optional `thread_key` max 64 chars, no control chars, not `hub-ops`) or `mode: local` (non-empty `reply`, zero LLM cost).
  - `outbound_routes`: `{ match: { event?, text_contains?, title_contains?, thread_key? }, chat_id?, message_thread_id?, suppress?, title_prefix? }` (first match wins).
- **`extensions/*.py`** (sorted, skips `_*.py` and symlinks; optional `extensions/requirements.txt` passed to `uv run --with-requirements`):
  - Must define `EXT_API_VERSION = 1`. Sync or `async` hooks:
    - `register_commands(ctx)` → `[{"command", "description"}]` or `[(command, description)]`.
    - `on_inbound(ctx, event)` → `None` | `{"action": "pass"}` | `{"action": "drop"}` | `{"action": "reply", "text", "title", "markdown"}` | `{"action": "rewrite", "event": {"text", "answer_text", "thread_key"}}` (top-level keys accepted).
    - `on_outbound(ctx, payload)` → `None` | `{"action": "drop"}` / `{"suppress": True}` | replacement dict.
    - `on_action(ctx, action_id, payload)` → `None` | result dict.
- **`ExtensionContext` (`ctx`):**
  - Attributes: `api_version` (`1`), `connector_id`, `workspace`, `default_chat_id`, `config` (read-only `MappingProxyType`, keys containing `token`/`secret` stripped).
  - Methods: `log(message)`, `is_allowed(chat_id, sender_id="")`, `await send_message(text, *, chat_id=None, title="", markdown=True, message_thread_id=None)`, `await send_typing(chat_id)`.
- **Constraints:** No general vault access (only `manifest.secrets` env vars). Runs inside the connector host process (outside `ExecutionWorld`, outbound HTTP allowed). No built-in scheduler—pair Hub schedule triggers with `hub-connector_send`.

```yaml
# .meerai/connectors/<id>/extensions.yml
version: 1
commands:
  - command: alerts
    description: Summarize open incidents
    mode: orchestrator
    prompt_template: "Summarize active alerts. Focus: {args}"
    thread_key: ops-alerts
  - command: runbook
    description: Show quick runbook link
    mode: local
    reply: "Runbook: docs/runbook.md ({args})"
outbound_routes:
  - match: { event: message, title_contains: "[CRITICAL]" }
    title_prefix: "URGENT "
```

```python
# .meerai/connectors/<id>/extensions/ops_sample.py
EXT_API_VERSION = 1

def register_commands(ctx):
    return [{"command": "extping", "description": "Check extension status"}]

async def on_inbound(ctx, event):
    text = str(event.get("text") or "").strip()
    if text == "/extping":
        return {"action": "reply", "text": f"ok from {ctx.connector_id}"}
    if text.startswith("/note "):
        return {"action": "rewrite", "text": f"[Note] {text[6:].strip()}", "thread_key": "ops-notes"}
    return {"action": "pass"}

def on_outbound(ctx, payload):
    if payload.get("event") == "message" and "[SILENT]" in str(payload.get("text") or ""):
        return {"action": "drop"}
    return None
```

## 5. Invariants

- Manifests never store secrets; orchestrators never read secrets.
- Zero channel-specific protocol adapters in `connector_runtime.rs`.
- Explicit per-connector SHA-256 trust is required before network requests, vault lookups, secret prompts, or local server spawns.
- Inbound actions call only `HubRunner` decision methods after verifying workspace, connector id, pending status, bound chat, and sender auth.
- `meerai web` stays loopback-only (`127.0.0.1`); inbound webhooks stay on Hub webhook triggers.
- Managed local servers run outside `ExecutionWorld` (never a sandbox).
- Inbound messages are untrusted: screened, budget-checked, sender-authorized, and isolated in `connector:<id>:<thread_key>`.
- UI panels are declarative data: `GET /ui` is bounded/sanitized/redacted; `link` requires `http://`/`https://`; `custom` actions require manifest declaration.

## 6. Open Questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Add `POST /files` or attachment URL array to `hub_v1`? | First multi-modal channel integration |
| 2 | Make the cap of `4` managed servers per workspace configurable? | Multi-channel resource measurement |
