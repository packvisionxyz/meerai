# Hub Autonomous Skeleton & Per-Workspace Telegram Integration

This document defines the target split between the **thin domain-agnostic Hub kernel** inside `meerai` and the **Integrator-built workspace layer** (local MCP servers, custom tools, webhook relays, skills, and role definitions), so a single operator can run an autonomous product company across workspaces without wiring business or SaaS logic into `meerai` itself.

| | |
| --- | --- |
| **Status** | Phase A implemented (schema v8, durable ops state, rolling budgets, timezone crons, webhook idempotency, blueprint capabilities, trusted custom tools for `support`/`content`, per-workspace Telegram Bot API bridge). Phase B/C tracked as follow-up backlog. |
| **Related** | [hub.md](hub.md) · [browser-ui.md](browser-ui.md) · [threat-model.md](threat-model.md) · [autonomy.md](autonomy.md) · [../AGENTS.md](../AGENTS.md) |

---

## 1. Architecture Split: Core Kernel vs. Integrator-Built Layer

| Layer | Owns | Examples |
| --- | --- | --- |
| **`meerai` Core Kernel** (`meerai-hub`, `meerai-store`, `meerai-engine`) | Primitives a worker cannot safely enforce on itself: identity, workspace isolation, policy, rolling spend caps, encrypted secrets, scheduling, webhook ingress/dedup, durable ops state, and operator communication channels | `PolicyEngine`, OS sandbox, `vault_secrets`, `HubCostWindow`, `ScheduleSpec` timezones, `hub_notifications`, `hub_escalated_questions`, `hub_webhook_dedup`, `HubTelegramBridge` |
| **Integrator-Built Workspace Layer** (`<workspace>/.meerai/*`) | Every department, product, and external SaaS capability — built by `integrator` workers or the operator without editing `meerai` | Playwright/browser MCP, Stripe/Shopify/Meta/CRM/Linear/GitHub MCPs, image/video MCPs, `.meerai/tools/*.yml` scripts, external webhook payload relays, `.meerai/skills/*/SKILL.md`, `.meerai/agents/*.md`, `.meerai/hub.yml` |

### Core Design Rule

1. **Never compile platform/SaaS SDKs into `meerai` for business workflows.** External tools connect through MCP (`.meerai/mcp.json`) or sandboxed workspace scripts (`.meerai/tools/*.yml`).
2. **One exception for operator reachability:** Because `meerai web` is strictly loopback-only (`127.0.0.1`), an outbound-only per-workspace **Telegram Bot API bridge** (long-polling `getUpdates`) is part of the kernel so `meerai` can notify the operator and receive approval/question decisions without opening an inbound port or requiring a browser tab.

---

## 2. Phase A — Implemented Autonomous Kernel

### 2.1 Durable Ops State (SQLite Schema v8)

- `hub_notifications`: Run completion and failure notifications persist in SQLite instead of an in-memory queue and survive restarts.
- `hub_escalated_questions`: Worker `question-ask` items escalated by an orchestrator via `hub-escalate_question` persist in SQLite and remain visible in Ops and Telegram across restarts.
- `hub_webhook_dedup`: Webhook requests carrying `idempotency_key` deduplicate retries per `(trigger_id, idempotency_key)` and return the original `(run_id, session_id)` instead of running duplicate turns.

### 2.2 Rolling Spend Budgets (`lifetime | daily | monthly`)

- `HubCostWindow` (`lifetime | daily | monthly`, evaluated in UTC calendar day/month boundaries) applies to both `hub_agents` (`cost_window`) and `hub_workspaces` (`max_cost_usd`, `cost_window`), configurable via `POST /api/hub/workspaces/budget` and agent create/update routes.
- Enforced before dispatch (`enqueue_run`, `drain_dispatchable`, `ingest_webhook`, `run_manual`, `submit_session_prompt`, `maybe_auto_compact`) and mid-run on `UsageUpdated`.
- Breach of either the agent's window cap or the workspace's window cap cancels the turn immediately.

### 2.3 Timezone-Aware Schedules

- `hub_triggers.timezone` accepts an IANA timezone name (validated via `jiff::tz::TimeZone::get`, defaulting to `UTC`).
- `ScheduleSpec::next_after_in_tz` computes the next cron fire in the configured timezone, handling DST transitions deterministically without panicking.

### 2.4 Blueprint `capabilities` Support

- `.meerai/hub.yml` worker entries support `capabilities` (`mcp_servers`, `working_dirs`, `subagents`, `tools`).
- On explicit **Import blueprint**, worker capabilities are clamped through `clamp_worker_capabilities` against the workspace orchestrator's ceilings before saving.

### 2.5 Trusted Custom Workspace Tools for `support` & `content`

- `.meerai/tools/*.yml` is SHA-256 hashed (`hub_trusted_tools` in store config). Creating, toggling, or deleting a custom tool from the Hub UI auto-trusts the workspace tools hash; pre-existing files on disk remain `needs_trust` until explicitly trusted via **Trust tools**.
- `full` workers keep access to enabled custom tools as before.
- `support` and `content` workers (when not in `plan` mode and when workspace tools are trusted) load only the enabled `.meerai/tools/*.yml` tools explicitly granted (`allow` or `ask`, never `deny`) in their `capabilities.tools`, without ever receiving raw `code-shell`.

### 2.6 Per-Workspace Telegram Bot Integration

- **Local workspace config:** `<workspace>/.meerai/telegram.yml` stores `enabled`, `chat_id`, `allowed_user_ids`, optional `token_env`, optional `api_base_url`, notification flags (`notify_approvals`, `notify_permissions`, `notify_questions`, `notify_failures`, `notify_completions`), `allow_chat`, and `poll_timeout_secs`.
- **Encrypted bot token:** Stored in the Hub SQLite vault under `kind = 'telegram'` (`provider_id = "hub:telegram:<sha256(workspace)>"`), or resolved at connect time from `token_env`. Bot tokens are never written to `telegram.yml`, DTOs, logs, or error strings (all `reqwest` errors sanitize URLs/tokens).
- **Trust gate & Workspace API:** Pre-existing `<workspace>/.meerai/telegram.yml` files stay `NeedsTrust` (`hub_trusted_telegram` SHA-256) until explicitly trusted (`POST /api/hub/workspaces/trust` with `kind: "telegram"`); saving via `POST /api/hub/workspaces/telegram/save` writes `.meerai/telegram.yml` and auto-trusts it, `POST /api/hub/workspaces/telegram/test` requires `TrustState::Trusted` before calling `getMe`, and `POST /api/hub/workspaces/telegram/clear-token` clears the vault token without altering file trust.
- **Outbound-only polling:** Uses HTTPS `getUpdates` long-polling (`HubTelegramBridge`); `meerai web` binds only `127.0.0.1` and opens zero inbound ports for Telegram. Duplicate bot tokens across workspaces are rejected from double-polling.
- **Single approval path:**
  - `ApprovalRequested` → inline buttons (`Approve`, `Allow session`, `Decline`) → `HubRunner::decide_inbox_approval`.
  - Escalated `PermissionRequest` → inline buttons (`Grant`, `Deny`) → `HubRunner::decide_permission_request_as_operator`.
  - `QuestionAsked` (orchestrator or escalated worker question) → inline option buttons (for a single-question, single-select prompt with 1–6 options, paired with a numbered list in the message body) or text reply (`reply_to_message` / `/answer <id> <text>`) → `HubRunner::answer_inbox_question`.
  - Failure alerts (`notify_failures`) and optional completion alerts (`notify_completions`).
  - Operator commands (`/status`, `/inbox`, `/pause`, `/resume`, `/help` or `/start`) and direct orchestrator chat (`allow_chat`, sending final assistant reply back to Telegram when the run completes).
- **Sender authorization:** Every incoming update must match `chat.id == cfg.chat_id` and have a sender `from.id`. Group chats (`chat_id < 0`) require non-empty `allowed_user_ids`. Private chats default to `user_id == chat_id` when `allowed_user_ids` is empty.

---

## 3. Phase B & C — Follow-Up Backlog

The items below are intentionally deferred so Phase A stays small, safe, and shippable. Pick them up incrementally as workspace volume grows:

| Phase | Item | Why / Scope |
| --- | --- | --- |
| B | **Vault secret bindings for `.meerai/tools/*.yml`** | Allow custom workspace scripts to declare `auth` / `env_keys` backed by encrypted `vault_secrets` (matching `.mcp.json`), so custom tools never rely on host shell env vars. |
| B | **Per-trigger webhook rate limits, priority queues & attachments** | Prevent high-volume customer webhooks from saturating `hub.max_concurrent_runs` and starving Dev/QA/Ops; allow staged image/file attachments on `WebhookPayload`. |
| B | **Generic workflow fields on `hub_tasks`** | Add `priority`, `depends_on` (task IDs), `due_at_ms`, and `artifacts_json` (links to PRs, specs, test reports, campaign assets) for PM → Dev → QA → Ops pipelines. |
| B | **Generic outbound webhook event sink** | Emit signed JSON webhooks for `ApprovalRequested`, `PermissionRequested`, `QuestionEscalated`, `RunFailed`, and `BudgetThreshold` so Integrator workers can also bridge Slack, Discord, email, or custom dashboards. |
| B | **Skill editor & catalog refresh in Hub UI** | First-class view/create/edit card for `.meerai/skills/*/SKILL.md` in Workspace Settings (today Integrator writes `SKILL.md` via file tools and new sessions discover it). |
| C | **Git branch/PR/merge automation + `dev`/`staging`/`prod` isolation** | Named branches, PR creation/diff review handoff, and automatic worktree cleanup on top of `git_worktree`, plus environment-scoped credentials/MCPs. |
| C | **Automatic run & thread retention pruning** | Scheduled cleanup for old `hub_runs`, `hub_webhook_dedup`, and archived customer `sessions` rows for storage and PII hygiene. |
| C | **OS service unit generator (`launchd` / `systemd`)** | Generate and validate restart-on-boot service manifests for `meerai web` without embedding a daemonizer. |
| C | **Company KPI summary & prompt/skill eval runner** | Aggregate response time, escalation rate, pass rate, and cost per department; run regression checks before promoting `.meerai/skills` or instruction edits. |

---

## 4. Security Invariants for Extensions

1. **No second approval path:** Remote bridges (Telegram or future webhook bridges) only invoke `HubRunner`'s existing operator decision methods after strict identity verification.
2. **Loopback stays loopback:** Outbound long-polling never exposes `meerai web` to non-loopback network interfaces.
3. **Secrets stay out of workspace files:** Tokens and keys live in `vault_secrets` (AEAD encrypted) or connect-time env vars; workspace configs hold only non-secret identifiers and trust hashes.
4. **Least privilege by default:** `support` and `content` workers only receive custom tools that are SHA-256 trusted AND explicitly listed in `capabilities.tools`; `code-shell` remains excluded from non-`full` profiles.
