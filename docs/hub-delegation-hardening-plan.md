# Hub delegation hardening plan

This plan makes Hub reliable enough for a human operator to delegate ongoing business work to a manager without putting business-specific rules in the core runtime.

| | |
| --- | --- |
| **Status** | Implemented. Phases 1–5 are complete: exact run control, manager supervision, child permissions and budgets, durable ingress, and the pilot harness. Baseline reviewed on 2026-12-07. |
| **Audience** | Hub maintainers, workspace integrators, and operators. |
| **Scope** | Manager and worker authority, run and task lifecycle, subagents, durable event delivery, and rollout. |
| **Related** | [Hub design](hub.md) · [Autonomy and integrations](hub-autonomy-skeleton.md) · [Hub UI revamp](hub-ui-revamp-plan.md) · [Threat model](threat-model.md) |

## 1. Overview

Keep one active manager per workspace. The manager owns outcomes and delegates attempts to persistent workers. Workers can call short-lived subagents for bounded work. Hub owns identity, routing, permissions, recovery, and records; workspace integrations own business rules, external actions, and approval requirements. A SaaS support workflow and a non-SaaS internal research workflow must use the same core primitives.

The first release goal is **supervised business work**, not an unattended company. Run internal or draft-only workflows first. Expand to external changes one integration and action at a time. If Hub itself becomes a hosted SaaS, tenant identity, role-based authorization, storage and secret isolation, and per-tenant quotas need a separate design and release gate. A workspace is not a hosted tenant boundary.

## 2. Implemented baseline and gaps

Hub already has a workspace roster, a task ledger, a run dispatcher, parked approvals and questions, and schedule and webhook ingress. Workers run in persistent Hub sessions. `subagent-run` waits inside a parent turn and forwards approvals through the existing operator path. Preserve these boundaries rather than adding a second scheduler or approval engine.

The table below records the gap found in the review and the state after implementation.

| Area | Gap found in the review, and its state after implementation |
| --- | --- |
| Run controls | `hub-amend` is run-scoped: queued runs are rejected, the run must be the session's active run, roster defaults are not changed, and policy amendments mark the session dirty so the next run reopens from roster defaults. `cancel_run` covers the `starting`, `queue`, and `active` states under one lock, plus orphaned active DB rows. [Amend](../crates/meerai-hub/src/runner.rs#L3944) · [Dispatch](../crates/meerai-hub/src/supervisor.rs#L909) · [Stop](../crates/meerai-hub/src/supervisor.rs#L2180) |
| Task ledger | Assignment records the task link and assignment in the same call that queues the run, and rejects a task from another workspace. Continuation keeps the task link and updates `hub_tasks.active_run_id`. A finished attempt leaves the task `in_progress` for review; it does not close the task. [Assign](../crates/meerai-hub/src/tools.rs#L638) · [Delegate](../crates/meerai-hub/src/runner.rs#L2968) · [Continue](../crates/meerai-hub/src/runner.rs#L4039) |
| Manager routing | Manager wake-ups and worker lifecycle notices go to a dedicated internal thread (`hub-ops`, rejected on webhook ingress), not the manager's latest conversation. `hub-follow` exposes `run_id` in its schema, reports `run_state` and `session_moved_on`, and slices events to the requested run when the session moved on. Question wake-ups carry every question and answer option. [Internal thread](../crates/meerai-hub/src/threads.rs#L27) · [Wake-up](../crates/meerai-hub/src/supervisor.rs#L609) · [Follow](../crates/meerai-hub/src/runner.rs#L4136) |
| Worker and child permissions | A child inherits the worker's effective tool profile, allowlist, disabled-tool set, capability grants, and MCP allowlist, so it can only narrow the worker's authority. Child spend is accumulated monotonically alongside parent step cost so `SessionRegistry` credits every child step toward the worker run's budget. [Child factory](../crates/meerai-engine/src/host.rs#L1069) · [Child cost](../crates/meerai-agents/src/subagent.rs#L1189) |
| Recovery and ingress | Webhook acceptance and schedule materialization check and commit the `hub_ingress` record and queued run atomically per trigger and event key (hashing `cron.prompt` on schedules and rejecting `hub-ops` on webhooks). A retry returns the original run, key reuse with a different payload is refused, and old `hub_ingress` rows are pruned after 30 days. Queue recovery restores the persisted chain depth. [Ingress](../crates/meerai-store/src/hub.rs#L1812) · [Webhook](../crates/meerai-hub/src/runner.rs#L2654) · [Schedule](../crates/meerai-hub/src/scheduler.rs#L198) |

## 3. Original delivery specification and rollout checklist

Phases 1–5 are implemented in code (§5); the specification below captures the design requirements and ongoing external-action pilot rollout gates. Build and verify any remaining rollout controls independently. Manager UI additions must read from the same authoritative state as the tools, not infer it from a chat transcript.

| Phase | Deliverable | Exit gate |
| --- | --- | --- |
| **0 — Regression harness** | Add deterministic tests with controllable session startup, a fake clock, a temporary database, and mock integrations. Capture current contracts and label deliberate behavior changes. | Tests cover the observed failure paths without provider credentials or live integrations. |
| **1 — Exact run control** | Fix start/stop races; make amend, inspect, and retry target an exact run. Separate run overrides from roster defaults. | No prompt is submitted after a confirmed pre-start cancellation. Commands for a queued run never affect another run. |
| **2 — Manager supervision** | Give each manager a dedicated operations thread. Persist lifecycle signals and route questions by request. Make assignment and run history reliable. | A manager can account for each attempt and resolve a worker blocker after a restart, without crossing conversation boundaries. |
| **3 — Child permissions and budgets** | Enforce the worker's effective policy in each child. Attribute child spend to the worker run. Define policy refresh and stop behavior. | A child cannot use authority the worker lacks. Worker cancellation stops the in-process child, and child spend counts toward all applicable limits. |
| **4 — Durable ingress and recovery** | Make webhook acceptance and schedule materialization atomic. Persist dispatch metadata and retry lineage. Expose stalled or uncertain operations. | Crash and retry tests show one durable acceptance per event key and no silent schedule loss. Unknown external outcomes require review. |
| **5 — Pilot and rollout** | Validate with a SaaS workflow and a non-SaaS workflow. Enable external actions only after integration-level checks and operator sign-off. | Both pilots pass. The operator can stop work, see why it stopped, and recover without repeating known external effects. |

### 3.1 Exact run control

- Use one serialized transition or equivalent compare-and-set for claiming a queued run, recording stop intent, and submitting it. Account for the startup interval before a live worker exists. Return a pending stop result for live work until cancellation is acknowledged. Make terminal states stable. Document that stop does not undo completed external changes.
- Define controls by state: edit the stored prompt while queued; steer, stop, or set bounded overrides on the exact live run; create a new linked attempt to retry a terminal run. Validate all fields before applying a compound amendment. Do not change roster settings through a run amendment. Bind commands to the active run identity at delivery, not just at lookup.
- Use the exact run for result and side-effect inspection. If a session has moved on or its transcript cannot be read, do not infer which actions took place. Require review before repeating a potentially mutating attempt. Treat output truncation as incomplete, not as proof of success.
- Define and test operator controls separately: **pause dispatch** prevents new work; **stop run** cancels one attempt and its in-process children; neither is an external rollback. Provide an operator-only workspace hold during the external pilot. It must survive restart and prevent queued, scheduled, and webhook work from dispatching until released. Make ingress behavior during the hold explicit to integrations; do not silently drop events.

### 3.2 Manager supervision and the task ledger

- Persist a dedicated internal operations thread per workspace manager. Send lifecycle wake-ups, escalation details, and internal manager messages there. Do not select a destination by recency. Do not replay legacy internal messages into a new thread automatically. Keep keyed conversation histories separate and use structured provenance for worker reports. Treat report text as data, not operator instructions.
- Store lifecycle signals by event ID before delivery. Coalesce delivery, not the underlying records. Report dispatch failures, interrupted and incomplete runs, and unresolved blockers. A manager-initiated stop can stay quiet in chat but still needs a recorded terminal event. Pending signals must remain visible when a manager is paused, absent, or over budget.
- In one transaction, validate the task, worker, workspace, and source run; create the attempt; and update the task's assignment. Preserve `task_id` and parent attempt on continuation. Use one active attempt per task by default; track parallel pieces as separate tasks rather than silently replacing the active run. Never let a late event from an older attempt replace the current assignment.
- Define a task as **an outcome and its acceptance criteria**, and a run as **one attempt**. A successful attempt supplies evidence for review, not automatic task completion. Failures, cancellation, and questions must remain visible as blockers. Only the manager or operator closes a task after checking evidence against the criteria. Keep links to artifacts and decisions, not only a text summary. Do not delete task history as part of replacing a manager; keep ownership history and give the incoming manager the open work and blockers.
- Let `hub-follow` accept a `run_id` and return that run's bounded result, state, and open question references. Give the manager all questions and answer options for each pending request. Deduplicate by request ID. Route undelivered or unanswered requests to the operator after a bounded delay. Tool approvals always go to the operator through the existing approval path. Record whether an answer is queued, delivered, or only saved for a later continuation.

### 3.3 Worker and subagent limits

- Keep in-process subagents at depth one. Build their tools from the intersection of operator policy, workspace policy, worker profile and grants, global disables, child preset, and call-time restrictions. Apply the same effective filter at discovery and invocation. Preserve existing approval rules. Do not let changing a run mode silently widen stored capabilities.
- Give each child a visible identity within the parent run. Record its model, limits, progress, result, and terminal reason. A worker specifies the task, permitted tools, and lower limits at launch. It reads the result when the child returns. Independent steer/retry/stop handles for children are not required for the pilot; use a persistent Hub worker for work that needs those controls.
- Use the worker's remaining token, cost, time, and concurrency budgets as ceilings. Account for concurrent children and charge their actual model usage to the parent run once. If a dollar cap is configured and price data is missing, block new autonomous calls until an operator selects a known-price model or changes policy. Show that a post-call cost cap is not a prepaid guarantee; an in-flight provider request can incur cost before cancellation takes effect.
- Define behavior for policy changes during a run: stop affected children on a revocation that cannot be applied live, then rebuild under the new policy before further work. Keep human approvals bound to the requesting action and scope. Verify that an in-process child stops with its parent. Treat external ACP agents separately; their process and policy are not the Hub sandbox. Leave them out of the external-action pilot unless an operator explicitly approves the separate boundary.

### 3.4 Durable ingress and recovery

- In one database transaction, commit a webhook receipt and its queued run. Scope receipt identity by trigger and event key. Return the original receipt on retry, and reject reuse of the key with a different payload. Define key retention independently of run history cleanup. Require stable keys for integrations that can cause external changes. An accepted event is queued work, not a completed external action.
- In one transaction, materialize a due schedule occurrence and advance its cursor. Key by schedule and occurrence time. Define whether missed ticks coalesce, are skipped, or catch up to a bound. Record skips and do not hide errors behind a successful tick. Verify restart and simultaneous tick behavior, time zones, and daylight saving changes.
- Persist immutable origin, task and parent IDs, chain depth, retry count, and dispatch metadata needed for safe replay. Do not reconstruct control state from prompts. Resume queued work only when its policy and inputs are valid. Mark interrupted running work as uncertain if the result of an external action is unknown. Do not silently resume an in-memory approval or tool call.
- At the integration boundary, reuse an action-level idempotency key across all attempts and store the external receipt when possible. Where a service does not support this, require a state check or operator reconciliation before retry. Hub can prevent duplicate event acceptance; it cannot promise exactly-once side effects at another service.
- Use additive Hub storage and API changes where possible. Test an upgrade from an existing database. Preserve replay of historical events and keep Agent mode unaffected. Do not guess missing legacy lineage or classify a legacy thread as internal based on recency. Hold ambiguous queued work for review. Get maintainer approval before a compatibility break or change to a trust boundary.

### 3.5 Verification and release gates

Use barriers to hold session setup and command delivery at known points. Test cancellation during setup, two runs on one session, parallel worker threads, a manager with both internal and keyed external threads, and a crash between acceptance and dispatch. Reopen the same database in recovery tests. Verify child restrictions through the real Hub engine, not only a mock opener. Test inbox behavior for a paused manager, two questions in one run, and an interrupted approval. Cover both the browser and Telegram where they act on the same request.

Run the focused checks for each phase and run `make verify` before release. Run explicit Hub engine and browser checks in addition to the workspace checks:

```sh
cargo test -p meerai-hub
cargo test -p meerai-engine --features hub
cargo test -p meerai-agents subagent
pnpm --dir crates/meerai-web/app typecheck
pnpm --dir crates/meerai-web/app exec vitest run --pool=threads
make verify
```

Expose queue age, start and stop latency, undelivered manager events, unanswered questions, spend by run, rejected or duplicate ingress events, and unknown external outcomes. Link alerts to the workspace, task, run, and request where applicable. Keep secrets, raw payloads, and customer text out of operational metrics. Check that browser controls report pending, succeeded, and failed operations from authoritative state, including after reconnect.

| Rollout | Example | Approval to expand |
| --- | --- | --- |
| Internal, draft-only | Manager assigns a scheduled internal research brief; worker uses a bounded child; manager reviews the artifact. | Operator can trace the task through assignment, blocker, result, and restart. No external write tools are needed. |
| SaaS shadow pilot | A support webhook queues one draft reply per delivery. Two test customers have separate histories. A mock action service records intended sends. | Retries create no duplicate acceptance or action. No internal update enters a customer thread. Interruptions are visible and recoverable. |
| One live action at a time | Permit one integration action, such as sending a reviewed reply, under an explicit operator approval policy. | Run the same tests with integration receipts, limits, and a workspace hold. Confirm the operator can inspect and resolve an unknown result before release. Refunds and production mutations remain outside this pilot. |

If a rollout shows cross-conversation routing, an untracked external action, unreliable stop, or spend that cannot be attributed, hold the workspace and disable the affected action. Reconcile the external record before resuming. Never use a model retry as a substitute for this check.

## 4. Invariants

- The operator sets authority. The manager delegates within it. A child can only narrow its worker's authority.
- Run actions target the named run. Task acceptance is separate from turn completion.
- Customer conversations and internal operations do not share a thread.
- A held, failed, or unverified operation is visible. It does not turn into a success on restart.
- Business integrations use these invariants; they do not introduce a second scheduler, approval path, or execution policy.

## 5. Implementation record

Each phase landed with a regression test that fails on the previous behavior.

| Phase | Landed change | Regression test |
| --- | --- | --- |
| 1 | A `starting` set closes the startup window; atomic `cancel_run` covers active, starting, queued, and orphaned DB rows; `hub-amend` is run-scoped, resets dirty session policy on next run, and no longer writes roster defaults. | `tests/hub/delegation.rs`: stop during startup, queued-amend rejection, cross-workspace amend, dirty policy reset. |
| 2 | Manager wake-ups use a dedicated `hub-ops` thread (rejected on webhook ingress); `hub-follow` exposes `run_id` in its schema and isolates moved-on session runs; question wake-ups list every question; continuation keeps the task link and updates `active_run_id`. | `tests/hub/delegation.rs`: follow targeting, moved-on slicing, schema check, continuation task link, pilot `hub-ops` check, webhook `hub-ops` rejection. `phase5`: wake-up uses a separate thread. |
| 3 | Children inherit the worker's profile, allowlist, and disabled tools; child spend accumulates monotonically alongside parent steps so `SessionRegistry` credits every child step. | `custom_tools_hub.rs`: support worker's child has no shell or writes. `subagent.rs` & `tests/hub/delegation.rs`: monotonic child step cost. |
| 4 | `hub_ingress` checks read-only before session creation, hashes schedule prompts, commits acceptance and queued run atomically, and prunes rows older than 30 days; chain depth is persisted and restored. | `store.rs`: ingress atomicity and key reuse. `phase3`: replayed occurrence, recovered chain depth. `telegram_and_autonomy`: webhook key reuse refused. |
| 5 | The pilot test runs a SaaS support workflow (with keyed customer chat isolated from `NotifyMode::Always` manager wake-ups on `hub-ops`) and a non-SaaS research workflow through one delegation path. | `tests/hub/delegation.rs`: pilot test. |

The pilot test found one remaining gap: `run_delegated` queued the run without recording the task assignment. It now validates the task's workspace and records the assignment and active run, so the ledger and the run agree.

Schema changes are additive: `v13.sql` adds `hub_runs.chain_depth` and the `hub_ingress` table. Existing databases upgrade in place.
