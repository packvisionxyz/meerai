# Hub Autonomous Skeleton

This document defines the target split between the **thin domain-agnostic Hub kernel** inside `meerai` and the **Integrator-built workspace layer** (local MCP servers, custom tools, webhook relays, skills, and role definitions), so a single operator can run an autonomous product company across workspaces without wiring business or SaaS logic into `meerai` itself.

| | |
| --- | --- |
| **Status** | Phase A implemented (schema v8, durable ops state, rolling budgets, timezone crons, webhook idempotency, blueprint capabilities, trusted custom tools for `support`/`content`, generic channel connectors). Phase B/C tracked as follow-up backlog. |
| **Related** | [hub.md](hub.md) · [browser-ui.md](browser-ui.md) · [threat-model.md](threat-model.md) · [../AGENTS.md](../AGENTS.md) |

---

## 1. Architecture Split: Core Kernel vs. Integrator-Built Layer

| Layer | Owns | Examples |
| --- | --- | --- |
| **`meerai` Core Kernel** (`meerai-hub`, `meerai-store`, `meerai-engine`) | Primitives a worker cannot safely enforce on itself: identity, workspace isolation, policy, rolling spend caps, encrypted secrets, scheduling, webhook ingress/dedup, durable ops state, and operator communication channels | `PolicyEngine`, OS sandbox, `vault_secrets`, `HubCostWindow`, `ScheduleSpec` timezones, `hub_notifications`, `hub_escalated_questions`, `hub_webhook_dedup`, `HubConnectorRuntime` |
| **Integrator-Built Workspace Layer** (`<workspace>/.meerai/*`) | Every department, product, and external SaaS capability — built by `integrator` workers or the operator without editing `meerai` | Playwright/browser MCP, Stripe/Shopify/Meta/CRM/Linear/GitHub MCPs, image/video MCPs, `.meerai/tools/*.yml` scripts, external webhook payload relays, `.meerai/skills/*/SKILL.md`, `.meerai/agents/*.md`, `.meerai/hub.yml` |

### Core Design Rule

1. **Never compile platform/SaaS SDKs into `meerai` for business workflows.** External tools connect through MCP (`.meerai/mcp.json`) or sandboxed workspace scripts (`.meerai/tools/*.yml`).
2. **One exception for operator reachability:** Because `meerai web` is strictly loopback-only (`127.0.0.1`), outbound-only per-workspace **channel connectors** (long-polling) are part of the kernel so `meerai` can notify the operator and receive approval/question decisions without opening an inbound port or requiring a browser tab.

---

## 2. Phase A — Implemented Autonomous Kernel

### 2.1 Durable Ops State (SQLite Schema v8)

- `hub_notifications`: Run completion and failure notifications persist in SQLite instead of an in-memory queue and survive restarts.
- `hub_escalated_questions`: Worker `question-ask` items escalated by an orchestrator via `hub-escalate_question` persist in SQLite and remain visible in Ops and through connectors across restarts.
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

### 2.6 Channel Connectors

- **Local workspace config:** `<workspace>/.meerai/connectors/*.yml` declares generic `push` or `poll` connectors (`hub_v1` bridge-server contract or generic `http` adapter) with optional Hub-managed local bridge servers under `.meerai/connectors/<id>/`, with zero hardcoded platform templates. See [hub-connectors.md](hub-connectors.md).
- **Encrypted secrets:** Stored in the Hub SQLite vault under `kind = 'env'` (`provider_id = "env:<workspace>:<KEY>"`). Secrets are never written to the manifest, DTOs, logs, or error strings.
- **Per-connector trust gate & Workspace API:** Manifests and `.meerai/connectors/<id>/` assets stay `NeedsTrust` (`hub_trusted_connectors_v2` per-connector SHA-256) until explicitly trusted (`POST /api/hub/workspaces/connectors/trust` or global `POST /api/hub/workspaces/trust`); `POST /api/hub/workspaces/connectors/save` merges config and validates secret keys without auto-trusting other connectors, `test`/`action` require `TrustState::Trusted`, and `delete` removes the manifest, clears state/trust, and stops any task or managed server.
- **Loopback stays loopback:** Connectors use `push` and `poll` transports (`HubConnectorRuntime`) plus loopback-bound managed servers (`127.0.0.1`); `meerai web` opens zero non-loopback inbound ports.
- **Single approval path:**
  - `ApprovalRequested` → inline buttons → `HubRunner::decide_inbox_approval`.
  - Escalated `PermissionRequest` → inline buttons → `HubRunner::decide_permission_request_as_operator`.
  - `QuestionAsked` → inline buttons or text reply → `HubRunner::answer_inbox_question`.
  - Failure alerts, completion alerts, and two-way channel replies (`OrchestratorRun`).
- **Sender and chat authorization:** Inbound events enforce `sender_policy` (`allowlist` default), `screen_untrusted_text`, budgets, `connector:<id>:<thread_key>` thread isolation, and bound `external_chat` verification before invoking any decision method or dispatching a run.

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

1. **No second approval path:** Connectors only invoke `HubRunner`'s existing operator decision methods after strict identity verification.
2. **Loopback stays loopback:** Outbound long-polling never exposes `meerai web` to non-loopback network interfaces.
3. **Secrets stay out of workspace files:** Tokens and keys live in `vault_secrets` (AEAD encrypted) or connect-time env vars; workspace configs hold only non-secret identifiers and trust hashes.
4. **Least privilege by default:** `support` and `content` workers only receive custom tools that are SHA-256 trusted AND explicitly listed in `capabilities.tools`; `code-shell` remains excluded from non-`full` profiles.
