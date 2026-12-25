# Hub Connectors

This document specifies the platform-agnostic connector primitive and bridge-server protocol in `meerai-hub`, so a workspace orchestrator and its workers can create and operate any external channel on demand without hardcoded platform templates.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-18 |
| **Audience** | Maintainers of `meerai-hub`, `meerai-store`, `meerai-web-protocol`, `meerai-web`, workspace orchestrators, and security review |
| **Scope** | `.meerai/connectors/*.yml` manifests, `hub_v1` connector server protocol, generic `http` adapter, optional Hub-managed local server supervision, official connector packs, `meerai-hub/src/connector*.rs`, `hub_connector_*` tables, `hub-connector_*` and `hub-wait` tools, per-connector trust, and the declarative connector panel |
| **Related** | [hub.md](hub.md) · [hub-autonomy-skeleton.md](hub-autonomy-skeleton.md) · [agent-vs-hub.md](agent-vs-hub.md) · [threat-model.md](threat-model.md) · [browser-ui.md](browser-ui.md) · [architecture.md](architecture.md) |

## 1. Overview

A connector links one workspace to an external communication channel or notification endpoint without compiling channel-specific SDKs into `meerai`. The workspace authors a connector manifest—or installs an official `hub_v1` connector pack—and runs a local bridge server when a channel requires WebSockets or a platform SDK (such as Discord, Messenger, Slack, WhatsApp, Telegram, or Matrix), while the Hub kernel owns transport, secret storage, optional local server supervision, inbound security, and UI rendering.

- **Kernel owns:** manifest validation, per-connector content-bound trust, AEAD secret vault and secret requests, optional local server process supervision on loopback, outbound `push` and `poll` HTTP transport, `hub_v1` and `http` wire adapters, inbound authorization/screening/budgeting/deduplication, two-way reply routing, single-path operator decisions, audit logging, official pack installation (`connector_packs.rs`), and the declarative panel renderer.
- **Workspace owns:** `<workspace>/.meerai/connectors/<id>.yml` and optional bridge-server code or scripts under `<workspace>/.meerai/connectors/<id>/`, created by the workspace `integrator` worker, installed from an official pack (`packs/connectors/<id>/`), or edited by the operator on request.

The kernel keeps four invariants from [hub.md](hub.md): no second approval path, no secret value read by an orchestrator, no authority widening at the Hub boundary, and loopback-only Hub operation (`127.0.0.1`).

**Explicit boundaries:**

- **No platform adapters in kernel protocol logic:** Kernel runtime code (`connector_runtime.rs`) ships zero channel-specific protocol adapters. Official integrations ship as standalone versioned `hub_v1` packs installed into `.meerai/connectors/<id>/` under the exact same manifest validation and SHA-256 trust rules as custom connectors.
- **Inbound webhooks stay on Hub webhook triggers:** Connectors do not expose inbound HTTP webhook endpoints on `meerai web`; inbound external webhooks continue to use existing Hub webhook triggers (`POST /api/hub/hooks/{trigger_id}`).
- **Managed local servers are not a sandbox:** When Hub supervises a local bridge-server process declared by a trusted connector, that process runs as an external host process with its own OS policy outside `ExecutionWorld` (the same trust class as MCP stdio servers in [threat-model.md](threat-model.md) §2.10).

## 2. Implemented

The generic connector subsystem is implemented across `meerai-hub`, `meerai-store`, `meerai-web-protocol`, and `meerai-web`. It supports zero-template self-creation by orchestrators, dual wire protocols (`hub_v1` and `http`), optional Hub-managed local bridge servers, two-way reply routing, per-connector SHA-256 trust, and an inline Review & Trust panel.

### 2.1 Manifest loader and per-connector trust

`crates/meerai-hub/src/connector.rs` loads, validates, normalizes, saves, and deletes manifests at `<workspace>/.meerai/connectors/<id>.yml` (or `.yaml`, max `64 KiB` per file). Symlinks in `.meerai/connectors/` or inside `.meerai/connectors/<id>/` are rejected.

- **Identity, pack metadata, and modes:** `id` uses `validate_custom_tool_id` (`[a-z0-9_-]`, max 32 chars). Optional `pack` (`{ id, version }`) tracks bundled official packs for update detection. `transport` is `push` or `poll`. `protocol` is `hub_v1` or `http`.
- **Target mutual exclusion:** A manifest declares exactly one of `base_url` (`https://` or loopback `http://127.0.0.1` / `localhost` / `[::1]` without userinfo, query, or fragment) or `server` (`command`, `args`, workspace-relative `cwd`, `health_path`, `startup_timeout_secs` clamped `2..=120`, `restart_policy: never | on_failure`, `env`).
- **Secrets and config:** Up to 16 `secrets` (`[A-Z_][A-Z0-9_]*`, unique keys) and 32 `config` entries (`[a-z_][a-z0-9_]*`, unique keys). Secret values live only in the Hub AEAD vault (`env:<workspace>:<KEY>`).
- **Per-connector SHA-256 trust:** `connector_sha256` hashes `<id>.yml` plus all regular non-symlink files inside `.meerai/connectors/<id>/` excluding volatile runtime/dependency directories and caches (`.venv`, `venv`, `__pycache__`, `node_modules`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.uv-cache`, `.git`, `.DS_Store`), capped at 512 files and `16 MiB`, stored per `(workspace, connector_id)` under `hub_trusted_connectors_v2`. Saving config, rotating secrets, or deleting one connector never auto-trusts another connector.

### 2.2 Standard Connector Server Protocol (`hub_v1`)

Any bridge server—started locally by Hub via `server:` or running externally behind `base_url:`—speaks `hub_v1` over HTTP:

- **Authentication:** Managed local servers receive a per-launch random 256-bit token in `MEERAI_CONNECTOR_TOKEN` and receive `Authorization: Bearer <token>` on every Hub request. Remote `hub_v1` servers use manifest `auth` or request `headers`.
- **`GET <health_path>` (default `/health`):** Startup readiness and `test` probe; expects `200 OK` (`{"ok": true, "protocol": "hub_v1", "ready": true}`).
- **`POST /messages`:** Hub pushes structured outbound events (`approval`, `question`, `permission`, `failed_run`, `completion`, `reply`, `message`) containing `protocol`, `event`, `workspace`, `workspace_name`, `connector_id`, `item_id`, `thread_key`, `chat_id`, `title`, `text`, `detail`, `actions` (`{id, label, decision, callback}`), optional `question` (first question for compatibility), and optional `questions` (full array of `{header, prompt, options, multi_select}`). When a `question` item has multiple questions or option lists, Hub leaves `actions` empty so bridges can render native choice UIs. Optional JSON response `{"chat_id": "...", "message_id": "..."}` binds `external_chat` and `external_message_id` in `hub_connector_items`.
- **`POST /resolved`:** Hub notifies `hub_v1` servers when an approval, question, or permission request resolves in the Hub UI or another channel (`item_id`, `external_message_id`, `chat_id`, `status`), ignoring `404`/`405`.
- **`GET /events?cursor=<cursor>&wait_secs=<n>&limit=<m>` (`poll` only):** Long-polls for `{"next_cursor": "...", "events": [...]}` where each event carries `event_key`, `kind` (`message` | `action`), `chat_id`, `thread_key`, `sender_id`, `sender_name`, `text`, `action_data`, `answer_text`, and optional `answers` (`[{"header": "...", "selected": ["..."]}]` for `ap:<short_id>:answers`). `next_cursor` persists only after all events in the batch are processed.
- **`GET /ui` (optional):** Returns server-driven declarative UI state (`fields`, `statuses`, `options`, `stats`) sanitized, bounded, and redacted with `redact_text` by the kernel before exposing to the browser. `404`/`405` responses are ignored cleanly.
- **`POST /actions` (optional):** Invoked only when an operator triggers a manifest-declared `custom` panel action (`endpoint: custom`, `action_id`); receives `{protocol, workspace, connector_id, action_id, config}` (no vault secrets in request body) and may return `{ok, detail?, error?, ui?}`.

### 2.3 Generic HTTP mapping (`http` protocol)

When `protocol: http` is used directly against a REST API without a bridge server (`crates/meerai-hub/src/connector_runtime.rs`):

- **Headers and query params:** `auth`, `poll.headers`, `outbound.headers`, and `poll.query` expand `{secret:KEY}`, `{config:KEY}`, and `{cursor}`. Header values strip `\r`, `\n`, and `\0`; path/query values are percent-encoded.
- **Context-aware body templates:** JSON bodies escape `{text}`, `{title}`, `{workspace}`, `{detail}`, `{chat_id}`, `{thread_key}`, `{config:KEY}`, `{secret:KEY}`, and `{cursor}`. `{actions}` always renders valid JSON (`[]` when empty, default action-object array, or per-action `actions_template`).
- **Cursor strategies:** `poll.cursor` supports `source: item_field | response_path`, `path`, `advance: replace | increment`, and `initial`.
- **Responses:** Outbound requests accept any `2xx` including `204 No Content`, empty bodies, and plain text; optional `message_id_path` and `chat_id_path` capture delivery metadata.

### 2.4 Hub-managed local server supervision

`crates/meerai-hub/src/connector_server.rs` supervises local `server:` processes (max `4` per workspace) only when the connector is both `Trusted` and `enabled: true` and all declared secrets exist in the vault:

- Executed directly via `argv` (never `sh -c`) inside a workspace-contained `cwd`.
- Child environment starts from `scrub_command_env` (`is_sensitive_env_with` in `crates/meerai-core/src/redact.rs`), then injects `MEERAI_CONNECTOR_HOST=127.0.0.1`, `MEERAI_CONNECTOR_PORT`, `MEERAI_CONNECTOR_TOKEN`, `MEERAI_CONNECTOR_ID`, `MEERAI_WORKSPACE`, `MEERAI_CONFIG_JSON`, `PYTHONDONTWRITEBYTECODE=1`, `UV_PROJECT_ENVIRONMENT` (pointing at Hub's internal per-connector venv dir under Hub state unless overridden in `server.env`), expanded `server.env`, and only the secrets listed in `manifest.secrets`.
- Polls `<health_path>` until ready (allowing up to `120 s` for initial `uv` package installation); under `restart_policy: on_failure`, restarts with exponential backoff (`1..=16 s`) and parks in `crash_loop` after 5 crashes inside `120 s`.
- Captures a bounded stdout/stderr log buffer redacted with `redact_text` (`crates/meerai-agents/src/redact.rs`).
- Stops cleanly (`SIGTERM` with `3 s` grace, then kill) on disable, untrust, manifest edit, delete, or Hub shutdown.

### 2.5 Inbound security, two-way replies, and UI sync

`crates/meerai-hub/src/connector_runtime.rs` enforces a fixed pipeline on every inbound event:

- **Trust and secret gating:** Untrusted or disabled connectors never run, never resolve secrets, and never emit `hub_env_requests`.
- **Sender and chat authorization:** `inbound.sender_policy` defaults to `allowlist` (failing closed unless `allowed_senders` or `allowed_chats` matches; `open` must be explicitly configured). Denials write `connector.inbound` `denied` audit rows.
- **Action verification:** Callbacks (`<prefix>:<short_id>:<action_id>`) check workspace, connector id, `Pending` status, bound `external_chat`, and sender authorization before calling `HubRunner::decide_inbox_approval`, `decide_permission_request_as_operator`, or `answer_inbox_question` (supporting button `decision`, free-text `answer_text`, and structured multi-question `answers` via `ap:<short_id>:answers` validated against pending question headers). When no callback payload matches, inbound text replies containing `answer_text` alongside a valid `thread_key` (`connector:<id>:<thread_key>`) also resolve the latest pending Question or Approval item in that thread (`DeclineWithReason` for approvals).
- **Message dispatch:** Validates `thread_key` (rejecting control characters and reserved `hub-ops`), namespaces sessions as `connector:<id>:<thread_key>`, checks `check_agent_and_workspace_budget`, screens payloads with `screen_untrusted_text`, wraps in `<untrusted_connector_message>`, deduplicates atomically via `hub_ingress`, and dispatches to `target_agent` (resolving by agent name or id, defaulting to the active orchestrator). Missing or inactive targets audit `connector.inbound` errors and record a sticky dispatch `last_error` in connector status rather than dropping messages silently.
- **Two-way replies and worker waiting:** When `reply_mode == final` (or `reply` is in `outbound.notify`), `dispatch_inbound` records a `HubConnectorItemKind::OrchestratorRun` row; on `HubRunState::Done`, the runtime extracts the final assistant text and sends a `reply` event back to the originating `chat_id` and `thread_key`. Orchestrators delegating to write-capable workers during a connector turn can call `hub-assign(wait: true)` or `hub-wait` to park the run (`HubParkedReason::Worker`) and release the workspace write lock until the worker finishes.

### 2.6 Orchestrator tools, packs, store, and declarative UI

- **Tools (`crates/meerai-hub/src/tools.rs`):** `hub-connector_schema` (Read), `hub-connector_list` (Read), `hub-connector_create` (Write, requires generic `manifest`, resets trust to `NeedsTrust`), `hub-connector_install_pack` (Write, installs or updates an official pack such as `telegram` and resets trust to `NeedsTrust`), `hub-connector_update` (Write, merges `config`, toggles `enabled`, or replaces `manifest` while resetting trust and stopping running tasks/servers), `hub-connector_test` (External), `hub-connector_send` (External, sends an on-demand `message` event through a trusted, enabled connector and checks explicit `chat_id` overrides against configured `chat_id` / `allowed_chats`), `hub-connector_remove` (Write), and `hub-wait` (Control). All orchestrator connector tool calls record `HubAuditActorKind::Orchestrator` in `hub_audit` with `actor_id = orch.id`.
- **Official connector packs (`crates/meerai-hub/src/connector_packs.rs`, `packs/connectors/`):** Embedded `hub_v1` connector bundles (`telegram`) install `<id>.yml` and `<id>/` into the workspace, preserving `enabled` and `inbound.target_agent` on updates while resetting trust to `NeedsTrust`.
- **Workspace pack extensions:** Official `hub_v1` packs can be extended without modifying pack-owned files by placing `.meerai/connectors/<id>/extensions.yml` (declarative commands, suppressions, outbound routes) and `.meerai/connectors/<id>/extensions/*.py` (Python hooks checking `EXT_API_VERSION = 1` with optional `extensions/requirements.txt` passed to `uv run --with-requirements`). Pack updates leave extension files intact, do not falsely trigger updates when extensions differ, and reset `connector_sha256` trust whenever extension files change.
- **Store (`crates/meerai-store/src/migrations/v17.sql`, `crates/meerai-store/src/hub_connector.rs`):** `hub_connector_state` and `hub_connector_items`, with config-merge (`merge_connector_config`), delivery tracking, and run-reply queries.
- **API and UI (`crates/meerai-web/src/server/hub.rs`, `workspace-connectors-section.tsx`):** `install-pack`, `save`, `test`, `delete`, `trust`, and `action` endpoints; merged config saves; secret-key validation against `manifest.secrets`; official pack catalog with Install/Update actions; inline per-connector **Review & Trust** card; automatic fallback panel when `ui.panel` is empty; 14 declarative component kinds (`status`, `info`, `secret`, `config`, `textarea`, `select`, `toggle`, `action`, `notice`, `link`, `copy`, `stats`, `logs`, `section`); redacted `recent_logs` exposure; `hub_v1` dynamic UI (`ui.*`) binding; optional `confirm` dialogs; and built-in/custom `action` dispatch (`test`, `restart_server`, `reset_cursor`, `custom`).

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| Rich attachments in `hub_v1` | Support outbound/inbound file and image attachment URLs or staged paths on `POST /messages` and `GET /events` | First multi-modal channel integration |
| Additional official connector packs | Slack, Discord, or Linear `hub_v1` packs following the `packs/connectors/telegram/` layout | Usage across workspaces |

## 4. Reference

### 4.1 Manifest fields

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Connector id (`[a-z0-9_-]{1,32}`), unique per workspace |
| `title` | string | Display name |
| `description` | string | One-line purpose |
| `pack` | object \| null | Optional official pack metadata (`{ id, version }`) |
| `enabled` | bool | Whether the runtime starts the connector |
| `transport` | `push` \| `poll` | Outbound-only or outbound + inbound polling |
| `protocol` | `hub_v1` \| `http` | Standard bridge-server JSON protocol or generic HTTP mapping |
| `base_url` | string (optional) | Remote `https://` or loopback `http://` URL (mutually exclusive with `server`) |
| `server` | object (optional) | Local managed server (`command`, `args`, `cwd`, `env`, `health_path`, `startup_timeout_secs`, `restart_policy`) |
| `auth` | object (optional) | Shared header auth (`header`, `value` with `{secret:KEY}`) |
| `secrets` | list | Secret keys (`[A-Z_][A-Z0-9_]*`) resolved from the Hub vault |
| `config` | list | Non-secret config keys (`[a-z_][a-z0-9_]*`) with defaults |
| `poll` | object (optional) | Poll schedule, `long_poll_secs`, `timeout_secs`, `limit`, request mapping, and `cursor` strategy |
| `inbound` | object | `sender_policy`, `allowed_senders`, `allowed_chats`, `target_agent`, `reply_mode`, and HTTP extraction paths |
| `outbound` | object | `notify` kinds, `path`, `resolved_path`, `method`, `headers`, `query`, `body`, `chat_id`, `actions`, `actions_template`, `message_id_path`, `chat_id_path` |
| `ui` | object | Declarative panel rows |

### 4.2 Panel row kinds

| Kind | Fields | Renders |
| --- | --- | --- |
| `status` | `label`, `source` | `StatusBadge` (`runtime.connected` or `ui.<key>`) |
| `info` | `label`, `source` | Read-only monospace text (`runtime.*`, `config.<key>`, `ui.<key>`) |
| `secret` | `key`, `label`, `description` | Masked `Input` |
| `config` | `key`, `label`, `placeholder`, `description` | Single-line `Input` |
| `textarea` | `key`, `label`, `placeholder`, `description` | Multi-line `Textarea` |
| `select` | `key`, `label`, `options`, `options_source`, `description` | Dropdown `Select` merging static `options` and `ui.<key>` options |
| `toggle` | `label`, `source` or `key`, `description` | `Switch` bound to `config.enabled` or boolean config `<key>` |
| `action` | `label`, `endpoint`, `action_id`, `confirm` | `Button` (`test`, `restart_server`, `reset_cursor`, or `hub_v1` `custom`) with optional `ConfirmDialog` |
| `notice` | `label`, `text` or `source`, `tone` | Toned plain-text callout box |
| `link` | `label`, `url` or `source`, `text` | Scheme-checked (`http://`/`https://`) external link button |
| `copy` | `label`, `text` or `source` | Monospace value with copy button |
| `stats` | `label`, `source` | `StatStrip` bound to `ui.<key>` stats (default `ui.stats`) |
| `logs` | `label` | Collapsible redacted `recent_logs` viewer |
| `section` | `label`, `description` | Visual divider and section heading |

When `ui.panel` is empty, the host generates a default panel containing `status`, `enabled` toggle, server info (when managed), declared `secrets` and `config` inputs, `Test connection`, `Restart server` + `logs` (when managed), and `Reset cursor` (with `confirm`, when `poll`).

### 4.3 Store tables and trust config

Schema v17 (`crates/meerai-store/src/migrations/v17.sql`) provides:

- `hub_connector_state`: per-workspace, per-connector cursor, merged config JSON, `connected`, `last_error`, `last_poll_at_ms`, and `updated_at_ms`.
- `hub_connector_items`: `short_id` mapping between external channel messages/chats and Hub `approval`, `question`, `permission_request`, or `orchestrator_run` items.

Per-connector SHA-256 trust digests live in store config under `hub_trusted_connectors_v2` keyed by `<canonical_workspace>\0<connector_id>`.

### 4.4 Outbound events and action callback format

- **Outbound `notify` kinds:** `approval`, `question`, `permission`, `failed_run`, `completion`, `reply`, `message`.
- **Action decisions:** `accept`, `accept_session`, `decline`, `grant`, `deny`.
- **Callback token format:** `<prefix>:<short_id>:<action_id>`, where `<prefix>` is `ap` for `approval` and `question` items and `pm` for `permission_request` items. Structured multi-question / option-based questionnaires submit `ap:<short_id>:answers` together with `answers: [{"header": "...", "selected": ["..."]}]`.
- **Telegram questionnaire UI:** The official Telegram pack renders interactive step-by-step cards for `question` events with `questions` and empty `actions`: single-choice buttons, multi-choice checkbox toggles with `Next`/`Submit`, `Back`, and `Other (reply)` for custom text answers.

### 4.5 Pack extension contract (`EXT_API_VERSION = 1`)

Official `hub_v1` connector packs load workspace-owned extensions from `<workspace>/.meerai/connectors/<id>/` without modifying pack-owned files. Pack updates preserve these files, and any change to them updates `connector_sha256` and resets connector trust until the operator re-trusts.

- **`extensions.yml`** (optional, no symlinks, `version: 1`):
  - `suppress_events`: list or comma-separated outbound event names to drop.
  - `commands` (max 100, name matches `[a-z0-9_]{1,32}`, cannot override `whoami`):
    - `command`, optional `description` (max 256 chars), `mode`: `orchestrator` (default) or `local`.
    - `orchestrator` mode rewrites the message using `prompt_template` (supports `{args}` and `{text}`) or `prompt_prefix`, and optionally sets `thread_key` (max 64 chars, no control chars, not `hub-ops`).
    - `local` mode replies directly from the connector with non-empty `reply` (supports `{args}` and `{text}`) and zero LLM cost.
  - `outbound_routes`: list of `{ match: { event?, text_contains?, title_contains?, thread_key? }, chat_id?, message_thread_id?, suppress?, title_prefix? }`. First matching route wins.
- **`extensions/*.py`** (optional, sorted by filename, skips `_*.py` and symlinks):
  - Must define module-level `EXT_API_VERSION = 1`.
  - Optional `extensions/requirements.txt` is installed by `uv run --with-requirements`.
  - Hooks may be sync or `async`:
    - `register_commands(ctx)` → list of `{"command": str, "description": str}` dicts or `(command, description)` tuples.
    - `on_inbound(ctx, event)` → `None` or a dict:
      - `{"action": "pass"}` — continue unchanged.
      - `{"action": "drop"}` — discard event before Hub dispatch.
      - `{"action": "reply", "text": "...", "title": "...", "markdown": true}` — answer directly and skip Hub dispatch.
      - `{"action": "rewrite", "event": {"text": "...", "answer_text": "...", "thread_key": "..."}}` (top-level keys also accepted) — patch event and continue.
    - `on_outbound(ctx, payload)` → `None` (unchanged), `{"action": "drop"}` or `{"suppress": True}` (suppress), or a replacement payload dict.
    - `on_action(ctx, action_id, payload)` → `None` or a result dict for custom panel actions.
- **`ExtensionContext` (`ctx`):**
  - Attributes: `api_version` (`1`), `connector_id`, `workspace`, `default_chat_id`, `config` (read-only `MappingProxyType` with keys containing `token` or `secret` stripped).
  - Methods: `log(message)`, `is_allowed(chat_id, sender_id="")`, `await send_message(text, *, chat_id=None, title="", markdown=True, message_thread_id=None)`, `await send_typing(chat_id)`.
- **Secrets, HTTP, and schedules:**
  - Extensions have **no** general vault access. Only secrets declared in `manifest.secrets` are injected as environment variables into the managed connector process.
  - Extensions run inside the connector host process (outside `ExecutionWorld`), so outbound HTTP is allowed.
  - `extensions_runtime.py` has **no** built-in scheduler. Use Hub schedule triggers paired with `hub-connector_send` for scheduled alerts.

#### Sample `extensions.yml`

```yaml
version: 1
commands:
  - command: alerts
    description: Summarize open incidents
    mode: orchestrator
    prompt_template: "Summarize active alerts and next actions. Focus: {args}"
    thread_key: ops-alerts
  - command: runbook
    description: Show quick runbook link
    mode: local
    reply: "Runbook: see `docs/runbook.md` ({args})"
outbound_routes:
  - match:
      event: message
      title_contains: "[CRITICAL]"
    title_prefix: "URGENT "
```

#### Sample `extensions/ops_sample.py`

```python
EXT_API_VERSION = 1


def register_commands(ctx):
    return [{"command": "extping", "description": "Check extension status"}]


async def on_inbound(ctx, event):
    text = str(event.get("text") or "").strip()
    if text == "/extping":
        return {"action": "reply", "text": f"ok from {ctx.connector_id}"}
    if text.startswith("/note "):
        return {
            "action": "rewrite",
            "text": f"[Operator note] {text[6:].strip()}",
            "thread_key": "ops-notes",
        }
    return {"action": "pass"}


def on_outbound(ctx, payload):
    if payload.get("event") == "message" and "[SILENT]" in str(payload.get("text") or ""):
        return {"action": "drop"}
    return None
```

## 5. Invariants

- A connector manifest never stores a secret value.
- An orchestrator never reads a secret value.
- Zero channel-specific protocol adapters live in kernel runtime code (`connector_runtime.rs`); official packs use `hub_v1` manifests and bridge servers identically to custom connectors.
- A connector requires explicit operator trust bound to its per-connector SHA-256 content hash before any network request, vault secret resolution, secret prompt, or local server spawn runs.
- Inbound actions invoke only existing `HubRunner` decision paths after verifying workspace, connector id, pending status, bound chat, and sender authorization.
- `meerai web` remains loopback-only (`127.0.0.1`); connectors use only outbound `push` and `poll` transports, while inbound webhooks stay on Hub webhook triggers.
- A Hub-managed local connector server is an external host process outside `ExecutionWorld`, never a sandbox boundary.
- Inbound channel messages are untrusted input: screened, budget-checked, sender-authorized, and isolated in `connector:<id>:<thread_key>` threads.
- A connector UI panel is declarative data, not executable code. Server-supplied `GET /ui` payloads are bounded, sanitized, and redacted with `redact_text`; `link` URLs require `http://` or `https://`; and `custom` actions require manifest declaration under `ui.panel`.

## 6. Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Should `hub_v1` include a `POST /files` or attachment URL array for screenshots and generated artifacts? | First multi-modal channel integration |
| 2 | Should the default cap of `4` Hub-managed local connector servers per workspace be user-configurable? | Runtime resource measurement across multi-channel workspaces |
