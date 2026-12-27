# Agent Hub

This document specifies a standalone long-running local hub (`meerai-hub`, launched by
`meerai web`, hub mode) that owns a roster of named agents across workspaces — where each workspace
represents a business, company, or product run by a flat 2-level org (one active orchestrator/
secretary plus subordinate workers) without a terminal attached.

| | |
| --- | --- |
| **Status** | Hub v2 is implemented: persistent Assistant (Secretary) orchestrator, on-demand ephemeral and scheduled workers, per-worker-type memory (`worker_type:<id>`), soft termination preserving run history, and a chat-first minimalist Assistant UI in `meerai-desktop` with all workspace management (`General`, `Team & Helpers`, `Tasks & Activity`, `Automations`, `Knowledge`, `Safety & Integrations`) inside the `Workspace & Team` modal. The legacy browser SPA and Hub Flow Board are archived under `archive/`. §2 and §9 record the original design and rollout. |
| **Audience** | Maintainers of `meerai-hub`, `meerai-cli`, `meerai-host`, `meerai-agents`, `meerai-session`, `meerai-store`, `meerai-mcp`, and security review |
| **Scope** | `meerai-hub` as the hub **engine** (no socket, no lock, `HubEngine::dispatch`), mounted by `meerai-daemon` under `/api/hub/` on the same port, store schema v20, `"hub"` in `meerai-mcp` `RESERVED_SERVER_NAMES`, and shared-layer hooks in `meerai-agents`, `meerai-session`, `meerai-store`, and `meerai-host`. `meerai web` and `meerai tui` are the two top-level commands; there is no `meerai hub`. `meerai-tui` keeps zero hub code and zero `meerai-hub` dependency. |
| **Related** | [architecture.md](architecture.md) · [harness-spec.md](harness-spec.md) · [harness-internals.md](harness-internals.md) · [studio.md](studio.md) · [threat-model.md](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Hub mode is implemented. This document keeps the design record: the data model, the daemon
lifecycle, the orchestrator/worker organization, and the `hub-*` toolset. §2 records the state the
design started from, not an audit of current behavior.

The outcome this document targets: **one single-instance hub engine with its own
workspace-first UI shows all registered workspaces; each workspace represents a business, company,
or product run by a flat 2-level org (one active orchestrator/secretary plus subordinate workers)
— receiving direct orders from the operator and inbound events from schedules or webhooks,
creating, updating, scheduling, and assigning work to subordinate workers strictly within that
workspace and within operator-set ceilings, optionally messaging another workspace's orchestrator
only over operator-allowlisted links, waking automatically on subordinate lifecycle events and
stalls to monitor, steer, amend, recover, or escalate blockers, automatically compacting
long-running thread history without losing operational state, and posting concise reports back to
the operator — while the operator supervises every workspace, task, agent, thread, run, approval,
and escalated question from the Hub UI.**

The hub serves both engineering and general business workspaces (marketing, sales/promotions,
customer support, social-channel responders, product management, design, and software engineering)
by composing generic primitives — workspace directory conventions, schedules, keyed
multi-conversation webhooks, MCP servers, skills, per-agent least-privilege policies, and durable
task tracking — without compiling platform-specific bot SDKs into `meerai`.

The hub is not a new agent runtime, and it does not live inside `meerai-tui` or `meerai-web`. It
is a standalone crate (`meerai-hub`) acting as a scheduler, dispatcher, and supervisor over the
existing `SessionRegistry`, worker, session log, compaction engine, and policy engine. It adds
durable identity, task tracking, time, inbound/lifecycle events, idle compaction orchestration,
and its own workspace-first UI. It must not add a second turn loop, a second approval path, or a
second cost model.

**Done condition:** `meerai web` in hub mode starts with no session, survives a client disconnect and a process
restart, serves its standalone workspace-first UI listing all workspaces on `127.0.0.1`, lets each
workspace's orchestrator create, schedule, assign, monitor, amend, recover, and report on
subordinate workers with lossless lifecycle wake-ups and stall detection, fires scheduled and
keyed webhook runs unattended, compacts long thread histories non-destructively while keeping live
state intact, holds pending approvals and escalated questions durably until an operator answers
them, enforces per-agent spend, write isolation, and concurrency bounds, requires zero changes to
`meerai-tui` or `meerai-web`, and `make verify` is green.

**Position inside the current non-goals.** [architecture.md](architecture.md) §3.1 and
[harness-spec.md](harness-spec.md) §3 exclude "remote or multi-user browser hosting, actor
frameworks, and bot integrations". The hub is none of those: it is a standalone local supervisor
in `meerai-hub` (separate from `meerai-web` and [browser-ui.md](browser-ui.md)), staying
loopback-only, single-operator, in-process over `tokio` tasks and `SessionRegistry`, with no
built-in chat-bot SDKs (external channels connect via generic keyed webhooks and MCP servers).

**Boundary with planned Studio mode.** Hub (`meerai-hub`, `/api/hub/*`, `hub_*`) owns background
autonomous operations: persistent orchestrators, scheduled runs, webhooks, channel connectors,
escalations, and inbox approvals. Interactive creative and AI production workbenches — timelines,
3D/2D/audio/design canvases, generative asset provenance, and prompt/eval labs — belong to the
planned isolated **Studio** profile (`meerai-studio*`, `/api/studio/*`, `studio_*`; see
[studio.md](studio.md)). Keep `meerai-hub` strictly separate from
`meerai-studio*` (mutual `FORBID` in `scripts/check-crate-boundaries.py`); place shared plumbing
only in neutral lower crates.

## 2. Baseline before the hub (evidence)

### 2.1 What already supported a hub

| Capability | Where | Why it matters |
| --- | --- | --- |
| Many live workers in one process | `SessionRegistry`, `HashMap<SessionId, SessionRecord>` (`meerai-host/src/registry.rs:384`); one pump task per session (`meerai-host/src/registry/open.rs:108`) | The hub's dispatcher needs no new worker model |
| Live fan-out to any number of clients | bounded ring plus `broadcast`, `subscribe`, `subscribe_agent_events()` (`meerai-host/src/registry/open.rs:162`) | Live UI streaming already exists (though supervision needs a lossless lifecycle feed) |
| Workspace-scoped session open/create | `SessionOpener::create_session_at` (`meerai-host/src/session.rs:351`) | Agents can own threads pinned to distinct workspaces |
| Per-session provider, model, approval mode | columns on the `sessions` row (`meerai-store/src/v1.sql:31`) | An agent's runtime configuration survives restarts already |
| Durable log, blobs, snapshots, healing | `session_events` (`v1.sql:49`), `session_blobs` (`:65`), `session_snapshots` (`:74`), `heal_dangling_tool_calls` (`meerai-session/src/session/rewind.rs:45`) | A run interrupted by a restart leaves a recoverable log |
| Checkpoints and rewind | `CheckpointInterceptor` (`meerai-agents/src/checkpoint.rs:25`), `SessionEvent::CheckpointCreated` (`meerai-session/src/event.rs:355`), `AgentCommand::Rewind` (`meerai-agents/src/events.rs:282-285`) | Partial file edits from a stopped or crashed write turn can roll back cleanly |
| Non-destructive cache-aware compaction, turn pinning & memory capture | `MultiTurnAgent::run_compaction` (`meerai-agents/src/multi_turn_agent/compaction.rs:76`), `AgentCommand::Compact` (`worker.rs:23`, `:373-388`), `AgentCommand::SetTurnPinned` (`events.rs:316-319`), `CompactionSummary` (`event.rs:304`), `MemoryCapture` (`mod.rs:1717`) | Long threads compact without deleting log history or busting prompt cache, and key directives can be pinned |
| Untrusted input screening & MCP action gating | `screen_untrusted_text` (`meerai-agents/src/screen.rs:5`), `PermissionAction::Mcp` (`<server>/<tool>` rules in `meerai-policy`) | External webhook payloads can be screened and external MCP mutations gated by `PolicyEngine` |
| Durable approval and question records | `ApprovalRequested` / `ApprovalDecided` (`meerai-session/src/event.rs:317`, `:322`) and `QuestionAsked` / `QuestionAnswered` (`:327`, `:331`) | Durable approval and question inboxes need no new write path |
| Live approval and question handlers | `SessionRegistry::decide_approval` (`meerai-host/src/registry/input.rs:4`) and `SessionRegistry::answer_question` (`:54`) | The hub server reuses the same `SessionRegistry` answer seams |
| Live mid-turn steer and permission mode | `drain_inbox` handles `Steer` and `SetPermissionMode` (`meerai-agents/src/multi_turn_agent/worker.rs:21-22`); `handle_live_command` updates policy and session mode (`meerai-agents/src/multi_turn_agent/tools.rs:1749-1755`) | Two of the three live amend verbs already reach a running step boundary |
| Workspace directory discovery | `meerai-common/src/definitions.rs:10-15`, `meerai-mcp/src/config.rs:10`, `.meerai/settings.yml`, `.meerai/hooks.json`, `AGENTS.md` | Instructions, agent roles, skills, settings, hooks, and tighten-only `.mcp.json` already load per workspace root |
| Secret storage | AEAD vault, keychain DEK or passphrase (`meerai-providers/src/secrets/vault.rs`) | Webhook tokens have encrypted storage without plaintext on disk |

### 2.2 What blocked a hub

| # | Gap | Evidence |
| --- | --- | --- |
| 1 | The server could not start without a session and exited on Ctrl-C; there was no single-instance lockfile, no `meerai-hub` crate, and `"hub"` was not reserved in `RESERVED_SERVER_NAMES` (`meerai-mcp/src/config.rs:17-28`) | `meerai-cli/src/main.rs:1147`, `:1178`; `meerai-mcp/src/config.rs:17-28` |
| 2 | No scheduler for agent work: no `cron` or `webhook` symbol existed in any `*.rs` file, no scheduler crate was in `Cargo.lock`, and the only `scheduled`/`trigger` hits were browser `requestAnimationFrame` delta-flushing and SQLite FTS triggers | tree-wide search; `Cargo.lock` |
| 3 | No agent or hub-task entity: only sessions existed, with no name, roster, role, instructions, pause state, task ledger, or trigger binding | `meerai-store/src/v1.sql:31` |
| 4 | Both `ApprovalRequested` (`tools.rs:1617-1656`) and `QuestionAsked` (`tools.rs:1159`, `:1237`) block indefinitely on an in-memory `inbox.recv()` future; neither can survive a restart, `Approve`/`AnswerQuestion` are ignored when idle (`worker.rs:466-467`), and missing `inbox` immediately declines approvals | `meerai-agents/src/multi_turn_agent/tools.rs:1159`, `:1237`, `:1617-1656`; `worker.rs:466-467` |
| 5 | `RoutingCoordinator` acquires permits only around individual `collect_stream` LLM requests (`turn.rs:1071-1093`) and compaction (`compaction.rs:384`), not whole turns, and holds only one global in-memory `SpendState` that resets on restart | `meerai-agents/src/routing.rs:27-34`; `turn.rs:1071-1093`; `compaction.rs:384`; `meerai-cli/src/main.rs:1703` |
| 6 | `usage_ledger` already has an `agent_id` column (`v1.sql:120`), but `record_usage_row` passes `None` (`meerai-agents/src/multi_turn_agent/mod.rs:1064`) and `UsageRepo::total_cost` queries only by `session_id` (`meerai-store/src/usage.rs:90`) | `meerai-store/src/v1.sql:120`; `meerai-store/src/usage.rs:90`; `mod.rs:1064` |
| 7 | A live session's transcript is unbounded in memory and cloned on every detail read | `meerai-host/src/registry.rs:386`; `SessionRecord::to_detail` (`:403`) |
| 8 | No `meerai-hub` crate existed to serve the workspace-first UI or bind a webhook ingress route with per-trigger token verification | `meerai-web/src/server.rs:125` (the only server at the time) |
| 9 | In-turn subagents (`subagent-run`) are depth-1 children whose `cmd_tx` is dropped when the tool call awaits completion (`subagent.rs:859`); they cannot outlive the parent turn or accept external steering | `meerai-agents/src/subagent.rs:859`; `mod.rs:786` |
| 10 | A turn is bounded by `max_turn_secs` (1800 s default, checked against wall-clock elapsed time in `turn_deadline_exceeded` at `mod.rs:129-132`, `turn.rs:495`, `:918`) and `MAX_LOOP_TURNS = 4` (`loop_engine.rs:5`) | `meerai-agents/src/harness.rs:61`; `mod.rs:129-132`; `turn.rs:495`, `:918` |
| 11 | Live amend has two specific gaps: (a) `turn.rs:355` captures `plan_mode` once before the step loop and reuses it at `turn.rs:644`, so a live `SetPermissionMode` mid-turn does not refresh the model's tool definitions until the next turn; (b) `AgentCommand` (`events.rs:268-351`) has no live budget-update variant, and `spawn_worker` moves `MultiTurnAgent` into a task (`worker.rs:51-60`), so a live budget change must arrive via `cmd_tx` | `meerai-agents/src/multi_turn_agent/turn.rs:355`, `:644`; `events.rs:268-351`; `worker.rs:51-60` |
| 12 | `CliSessionHost` unconditionally registers `QuestionToolset` (`main.rs:1635`), `WorkspaceToolset` (`:1636`), `AcpRunToolset` (`:1643`), and `SubagentToolset` (`:1732`) on every non-read-only session, and caches `hooks`, `skill_catalog`, and `custom_agents` for one startup project root (`:1638-1735`) | `meerai-cli/src/main.rs:1635-1735` |
| 13 | No idle or turn-count auto-compaction policy exists for multi-week threads: `run_compaction` triggers only mid-turn at `high_watermark_pct` (`75%`, `turn.rs:587-608`, `harness.rs:47`) or on manual `/compact`, not automatically between runs when long orchestrator or worker threads accumulate turns and `chain` wake-ups | `meerai-agents/src/multi_turn_agent/turn.rs:587-608`; `harness.rs:47` |
| 14 | Silent worker crash and broadcast lag: `run_pump` (`meerai-host/src/registry.rs:539-553`) exits silently when `event_rx` closes (emitting no terminal event on worker panic/exit), and `agent_broadcast_tx` shares `CAPACITY = 4096` (`registry.rs:39`, `open.rs:9`) with every streaming `ItemDelta`, so fast multi-agent streaming can lag and drop `TurnCompleted` or `ApprovalRequested` | `meerai-host/src/registry.rs:39`, `:539-553`; `open.rs:9` |
| 15 | Global spend-cap wipe: `enforce_spend_cap` (`meerai-agents/src/multi_turn_agent/compaction.rs:510-512`) calls `coordinator.set_cap(None)` on `ApprovalDecision::AcceptForSession`, which would disable a shared `RoutingCoordinator` USD cap for every agent in the hub | `meerai-agents/src/multi_turn_agent/compaction.rs:510-512` |
| 16 | No per-agent tool/MCP least-privilege scoping or keyed webhook thread routing: `sessions` has no `external_thread_key` for multi-customer conversations, and `CliSessionHost` registers the same toolsets and MCP servers on every non-read-only session | `meerai-store/src/v1.sql:31`; `meerai-cli/src/main.rs:1626-1663` |

Gaps 4–7 and 10–16 were the load-bearing ones; the rest were wiring. All are closed by the phases
in §9.

## 3. Decisions

### Q1 — Who reaches the hub and how do external webhooks arrive? **Local single operator; loopback-only + tunnel/relay for public webhooks.** Decided.

`meerai-hub` embeds its own loopback HTTP/SSE server binding `127.0.0.1` only, uses one Basic
credential (same constant-time Basic auth, `Host`/`Origin`/`Content-Type` checks, and
loopback-only refusal posture as `meerai-web/src/auth.rs:11` and `server.rs:125`), and is reached
through an SSH tunnel when remote operator access is wanted.

External services (Facebook/Meta Page webhooks, Stripe, Shopify, GitHub) reach
`POST /api/hub/hooks/{id}` through an operator-managed tunnel or reverse-proxy relay (Cloudflare
Tunnel, Tailscale Funnel, or Nginx) forwarding only that webhook route to `127.0.0.1`. Each
webhook trigger authenticates via Bearer token or optional HMAC-SHA256 payload signature against its
vault secret. No non-loopback bind, no TLS termination inside `meerai-hub`, and no multi-user
identity. This keeps [threat-model.md](threat-model.md) §2.13 intact.

### Q2 — What happens when an unattended run needs an approval or question? **Park and page.** Decided.

When a live run hits `ApprovalRequested` or an escalated `QuestionAsked`, the run moves to `parked`
(`parked_reason = approval | question`). The underlying event stays pending in `session_events`,
and the operator answers it whenever they next open the Hub UI. The run never auto-declines and
never auto-approves.

Four consequences must be designed, not discovered:

- **A parked run must not be killed by `HarnessConfig::max_turn_secs`.** The turn clock is an idle
  deadline: each stream event and each completed step restarts it, and human approval/question
  waits are paused out. Hub sessions still set `HarnessConfig::max_turn_secs = 0` (disabling the
  internal turn clock), and the **hub dispatcher** enforces each agent's `run_deadline_secs`
  against *active* (non-parked) execution time by sending `AgentCommand::Cancel`.
- **A parked run releases the active-run concurrency slot (and workspace write lock).** The hub
  dispatcher gates active turns with its own active-run semaphore (`hub.max_concurrent_runs`) rather
  than relying on `RoutingCoordinator` (which only gates individual LLM HTTP streams). When a run
  transitions to `parked`, it releases its active-run permit (and write lock if held) and
  re-acquires them when answered, so stranded approvals never starve the rest of the roster.
- **Restart recovery cannot silently resume a mid-turn future (resolving R7 vs. R14).** Because
  `await_decision` (`tools.rs:1610-1656`) and `await_answer` (`tools.rs:1170`, `:1249`) wait on an
  in-memory channel receiver inside an active turn future, killing the process destroys that future.
  On restart, the reconciler marks every `running` or `parked` `hub_runs` row as `interrupted`, and
  `heal_dangling_tool_calls` closes the dangling tool call on next open. Unresolved
  `ApprovalRequested` / `QuestionAsked` events remain visible in the inbox with
  `interrupted: true`. When the operator answers an interrupted approval, the host records
  `ApprovalDecided` (and any `Session` grant) in the log and, if approved, explicitly enqueues a
  fresh continuation run (`origin: manual`) so the work finishes cleanly without a silent mid-turn
  resume.
- **No bounded auto-approve.** Rejected because any auto-approval outside `PolicyEngine` creates a
  second authorization path, which the security rules forbid.

### Q3 — How do agents relate? **Flat 2-level org per business/product workspace (one orchestrator, many workers, no worker-to-worker spawn).** Decided.

Each canonical workspace represents a **business, company, or product** with a strict **flat
2-level organization**:

- **Level 1 — Orchestrator (manager/secretary):** At most one active orchestrator per canonical
  workspace, which the operator talks to for that business/product.
- **Level 2 — Subordinate workers:** All specialized roles of that business (customer support,
  marketing, sales/promotions, product management, developer, designer) live flat at Level 2 under
  their workspace's orchestrator. The orchestrator creates, updates, schedules, assigns, monitors,
  amends, and stops its workspace's workers.

There is no 3rd tier (no worker-to-worker spawn, no global meta-orchestrator). One single-instance
hub daemon serves all registered workspaces at once. Cross-worker coordination within a workspace
always goes through that workspace's orchestrator.

Why this architecture works cleanly over the existing runtime:

- **Top-level sessions, not in-turn `SubagentBridge`.** Unlike `subagent-run` (which awaits a child
  inside a parent turn and uses `SubagentBridge` to merge grants upward into the parent), hub
  workers run as independent top-level sessions in `SessionRegistry`. That gives each worker its
  own durable `agent_id`, thread(s), `cmd_tx` handle, and policy boundary — and keeps worker grants
  isolated on the worker session instead of leaking upward into the orchestrator.
- **One secretary per workspace, zero spawn trees.** Giving the operator one manager thread per
  workspace prevents unbounded agent trees, keeps spend and concurrency under clear caps, isolates
  unrelated repositories or business domains, and gives one clear owner for status reports and
  schedule hygiene.
- **Bounded orchestrator turns.** A 24/7 manager is not one infinite turn (`MAX_LOOP_TURNS = 4`
  stays unchanged). It runs as short reactive turns woken by operator messages, its own schedules,
  webhooks, or `chain` lifecycle wake-ups from subordinates in its workspace (Q4).

Rejected: independent peers with a spawn tree (unbounded authority and cost, no single reporting
owner), a 3-level meta-orchestrator hierarchy (extra context dilution and token overhead), a single
global orchestrator managing every business (cross-business prompt and file bleed), and keeping only
in-turn `subagent-run` (dies with the turn, cannot manage persistent schedules or webhooks).

### Q4 — How does the manager monitor subordinates? **Event-driven `chain` wake-ups, `notify_manager` modes, and stall watchdog.** Decided.

A manager that only polls on a slow cron misses completions, failures, and stalls, while a
high-volume chatbot worker should not wake the manager on every routine customer reply:

- **`notify_manager` modes (`always | on_exception | never`).**
  - `always` (default for task worker templates: `explorer`, `planner`, `implementer`, `reviewer`, `integrator`): transitions to `done`, `failed`, `cancelled`, `interrupted`, `parked`, or `stalled` wake the workspace orchestrator.
  - `on_exception` (default for `support` and `content` templates): routine `done` runs stay quiet unless delegated with `task_id` or `parent_run_id` via `hub-assign`; `failed`, `interrupted`, `parked`, `stalled`, or explicit escalations always wake the orchestrator.
  - `never`: silent background jobs unless the operator inspects them.
- **Stall and progress watchdog.** The dispatcher records `last_event_at_ms` per live run. If a
  `running` (non-parked) worker emits no agent event for `hub.stall_warn_secs` (default `180 s`) or
  runs past `hub.progress_check_secs` without settling, the hub emits a compact `stalled` or
  `progress_check` `chain` wake-up to that worker's workspace orchestrator so it can inspect via
  `hub-follow`, steer via `hub-amend`, or stop the worker early.
- **Coalesced delivery.** If multiple transitions in the same workspace happen while that
  workspace's orchestrator already has a queued or running `chain` turn, the dispatcher coalesces
  pending events into one wake-up batch rather than stacking N separate turns.
- **Metadata-only wake-up payload.** The `chain` prompt includes only compact structured metadata:
  worker name/id, task id (if any), run id, origin, state (or `parked_reason`), steps used, active
  tool, duration, cost, short error or parked preview, and a hint to use `hub-follow` if details
  are needed. Full worker output is never pushed into the orchestrator's context (preserving R21).
- **Loop and depth protection.** `hub_runs.parent_run_id` tracks lineage. The hub stops chaining at
  `hub.max_chain_depth` (default `10`) and never chains an orchestrator run onto itself.

### Q5 — How do subordinate `question-ask` calls resolve? **Manager-first with operator escalation.** Decided.

In unattended worker runs, a worker may hit a genuine ambiguity and call `question-ask` (which is
read-classified and grants no permissions). Approvals and questions are split strictly:

- **Tool/sandbox/outside-workspace approvals (`ApprovalRequested`)** never route to any
  orchestrator. They always park and wait for the human operator in the Approvals inbox.
- **Clarification questions (`QuestionAsked`)** park the worker (`parked_reason = question`) and
  wake that worker's workspace orchestrator via `chain`:
  1. If the orchestrator knows the answer from the operator's instructions or project state, it
     calls `hub-answer_question` (forwarding `AgentCommand::AnswerQuestion` to the worker).
  2. If the orchestrator needs the operator's decision, it calls `hub-escalate_question`, which
     surfaces the question in the Hub Inbox with `escalated: true` and notifies the operator.
  3. If no active orchestrator exists for that worker's workspace, or an orchestrator itself calls
     `question-ask`, the question surfaces directly in the operator Inbox.

### Q6 — Workspace scope & cross-workspace communication: **One secretary per business/product workspace, strict isolation by default, plus opt-in allowlisted orchestrator messaging (Option B).** Decided.

Every agent's `workspace` is canonicalized on write (`fs::canonicalize` / normalized path) so
equivalent paths resolve to the same workspace key:

- Each canonical workspace has at most one active orchestrator (secretary).
- An orchestrator may create, update, observe, follow, assign, schedule, amend, or stop workers
  **only within its own workspace**: `worker.workspace` defaults to `orchestrator.workspace` and
  must equal or be a canonical descendant of `orchestrator.workspace`.
- Any cross-workspace file access, task/roster/trigger read, or worker mutation from an
  orchestrator is strictly refused (`403`).
- **Opt-in allowlisted orchestrator-to-orchestrator messaging (Option B).** Cross-workspace
  messaging is **deny-all by default**. Operators may explicitly configure directed links
  (`hub_workspace_links`: `from_workspace -> to_workspace`) in Hub Settings so workspace A's
  orchestrator can notify or request work from workspace B's orchestrator via
  `hub-message_orchestrator(target_workspace, subject, message)`:
  - Delivered as an `origin = chain` prompt on the target orchestrator, capped at
    `hub.report_max_chars`, tagged untrusted and screened via `screen_untrusted_text`.
  - Bounded by `hub.max_chain_depth` so two orchestrators cannot ping-pong indefinitely.
  - Subject to the receiving workspace's own `PolicyEngine`, spend cap, and human approvals — the
    sending orchestrator gains zero file, roster, or tool authority in the target workspace.
  - Workers can never call `hub-message_orchestrator`.
- `CliSessionHost` loads project settings, hooks, agent/skill definitions, and `.mcp.json` per
  agent workspace rather than caching one startup project root.
- In unattended hub runs, untrusted project hooks and untrusted `.mcp.json` remain untrusted (no
  interactive TTY prompt, no implicit self-trust).

### Q7 — How does the hub keep context across long-running compaction? **Automatic idle/turn-count compaction + live injected brief + durable task ledger.** Decided.

Hub threads — especially a workspace orchestrator's secretary thread — persist across weeks of
direct orders, schedules, webhooks, and `chain` wake-ups. Relying only on in-turn `75%` pressure
compaction lets long threads sit near the ceiling between turns, while repeated summarization alone
eventually loses exact IDs (`agent_id`, `run_id`, `trigger_id`) and active assignments.

- **Two complementary compaction triggers:**
  1. **In-turn pressure compaction** stays active (`high_watermark_pct = 75%`, `turn.rs:587-608`),
     paired with `ProjectionPolicy::clear_old_tool_results = true`.
  2. **Between-run (idle) automatic compaction** driven by the hub dispatcher after a run finishes
     when either: (a) the session's last reported context usage meets or exceeds
     `hub.idle_compact_watermark_pct` (default `60%`), or (b) uncompacted turns since the last
     `CompactionSummary` reach `hub.compact_after_turns` (default `24`).
- **Compaction-proof operational state (SQLite as live memory):**
  - Before every orchestrator turn, the hub injects a fresh deterministic `RuntimeContext` brief
    containing that workspace's live roster (`id`, `name`, `role`, `state`), open `hub_tasks`,
    active/parked/failed/interrupted runs, and schedules. Even after 10 compactions, the manager
    never forgets exact IDs or running delegations.
  - Standing workspace policies stay in `hub_agents.instructions` and pinned `project_memories`.
  - Critical operator directive turns can be pinned via existing `AgentCommand::SetTurnPinned`
    (`events.rs:316-319`).
- **Reuses existing cache-aware path & non-destructive storage.** The dispatcher sends
  `AgentCommand::Compact { focus, from_turn_id: None }` (`worker.rs:373-388`) using the default
  cache-aware same-model summarizer, logs `CompactionSummary` (and `MemoryCapture`) without deleting
  any `session_events` row, and skips compaction if paused, over budget, or already compacting.
- **Bounded memory + paginated replay.** `SessionRecord.entries` keeps only the newest
  `hub.live_window_entries` entries in RAM; older pre-compaction history loads on demand from
  SQLite (`GET /api/hub/sessions/{id}/events?before_seq=...`).

### Q8 — Crash detection, recovery, and continuing stopped/interrupted work. **Lossless lifecycle feed, crash detection, `hub_restarted` wake-up, and side-effect-safe `hub-continue`.** Decided.

- **Lossless lifecycle feed & crash detection.** `SessionRegistry` emits a synthetic `WorkerExited`
  terminal event when `run_pump` (`registry.rs:539`) sees `event_rx` close mid-turn (unexpected
  task panic or exit), and exposes a dedicated lossless lifecycle channel carrying only turn
  start/end, approval/question, usage, and worker exit events — never per-token `ItemDelta`s — so
  high-throughput streaming can never lag out `TurnCompleted` or `ApprovalRequested`.
- **Post-restart recovery signal.** After startup reconciliation marks half-runs `interrupted`, the
  reconciler records one pending `hub_restarted` signal per workspace that has `interrupted` worker
  runs. It never enqueues a wake-up run on open. The next orchestrator run injects the signal in its
  `RuntimeContext` brief and marks it delivered, so the orchestrator reviews what stopped, reports
  it to the operator, and decides recovery.
- **First-class `Continue` (`hub-continue` + UI button).** Resumes an `interrupted`, `cancelled`,
  or `failed` run on its **same thread** after `heal_dangling_tool_calls`, injecting an explicit
  continuation prompt ("previous run stopped at X; reuse findings above, verify workspace state,
  and continue without repeating completed work") so prior exploration is preserved.
- **Idempotency / side-effect safety rule:**
  - **Read-only / exploration turns** (no `Write`, `Execute`, or `External` tool call logged in the
    interrupted turn) are safe for the orchestrator to continue automatically via `hub-continue`.
  - **Write / execute / external turns** (file edits, shell commands, or MCP mutations such as
    publishing posts, issuing refunds, or changing ad budgets) must **never** be blindly
    auto-replayed; the orchestrator inspects current state (and may call `hub-rewind` using
    `CheckpointCreated` snapshots to roll back partial file edits) or asks the operator before
    continuing.

### Q9 — Concurrent write safety inside one workspace. **Directory-scoped write locks by default, opt-in `git_worktree`.** Decided.

- **Default (`shared_lock`):** Parallel read-only (`plan` / `readonly`) explorers and external-only
  (`support`) workers — as well as **Delegate-only** Orchestrators whose `allowed_tools`
  restricts them to non-writing inspection and coordination tools (`hub-*`, read-only `code-*`,
  `retrieval-*`, `lsp-*`, `memory-*`, `question-*`, `skill-*`; also disallowed `subagent-run`) —
  run concurrently without taking a write lock, while workspace-writing workers acquire write locks
  over their effective writable directory set (`capabilities.working_dirs` `read_write` paths when
  scoped, or the workspace root plus `edit` extra dirs when unscoped). Department workers with
  disjoint writable directories run concurrently, while overlapping directories serialize so parallel
  writers cannot corrupt each other's files or `CheckpointInterceptor` snapshots.
- **Opt-in parallel code edits (`git_worktree`):** For git-backed repositories, a write-capable
  worker may set `workspace_isolation = git_worktree`, assigning it a dedicated git worktree under
  the workspace so multiple developers can edit and test concurrently while the orchestrator
  reviews and merges.

### Q10 — External business channels & least-privilege worker profiles. **Generic webhooks + MCP servers + per-agent policies, no built-in bot SDKs.** Decided.

To support business operations (Facebook Page chatbot, marketing, sales/promotions, customer
support, product management, design, engineering) without violating the "no chat-bot integrations"
non-goal:

- **Outbound actions go through MCP servers.** Platform integrations (Meta/Facebook Pages, Meta Ads,
  Shopify, Stripe, Figma, Slack/Email, CRM) run as user-configured MCP servers (`PermissionAction::Mcp`
  with `<server>/<tool>` rules), never compiled into `meerai-hub`.
- **Inbound conversations use keyed webhooks (`thread_key`).** `POST /api/hub/hooks/{id}` accepts
  an optional `thread_key` (e.g. `fb:page_id:psid` or `ticket:4812`). The hub maps
  `(agent_id, external_thread_key)` to a dedicated `sessions` row so each customer conversation
  keeps isolated context and serializes turns per thread while running up to `agent.max_concurrency`
  conversations concurrently.
- **Untrusted external input & least-privilege profiles.** Webhook payloads are tagged untrusted
  and screened via `screen_untrusted_text` (`meerai-agents/src/screen.rs:5`). Each worker declares
  a `tool_profile` (`full | content | support | readonly`), optional `allowed_tools_json`, and
  tighten-only `permissions_yaml`: e.g., a public Facebook responder gets `tool_profile = support`
  with only `mcp__fb__*` + FAQ read tools and zero shell/file-write/billing tools, while sales and
  marketing workers put high-impact MCP actions (`publish`, `budget`, `refund`, `discount`) behind
  `ask` approvals.

### D4 — Database. One `Store`, schema version 20.

The hub's tables join `meerai.db`. `meerai-store/src/schema.rs` holds a `MIGRATIONS` table that maps
each target version to its SQL file, so a schema change is one entry plus one `.sql` file: version 1
is the base schema, version 2 adds `sessions.provider`, version 3 adds the hub tables, version 4
adds per-session and per-hub-agent `effort`/`temperature` columns plus the `hub_workspaces` and
`hub_workspace_dirs` tables, version 5 drops the unused `hub_workspaces.root_dir` column,
version 6 adds `hub_agents.capabilities_json` and the `hub_permission_requests` table, version
7 adds `default_effort` and `default_temperature` columns to `hub_workspaces`, version 8 adds
`cost_window` on `hub_agents`, `max_cost_usd` and `cost_window` on `hub_workspaces`, `timezone` on
`hub_triggers`, plus `hub_escalated_questions` and `hub_webhook_dedup`, version 9 moves run notifications out of SQLite into
`<workspace>/.meerai/notifications.jsonc`, version 10 adds the workspace env vault tables,
version 11 adds `hub_workspaces.network_policy_json`, version 12 adds `mcp_tool_cache`,
version 13 adds `hub_runs.chain_depth` and the `hub_ingress` table, version 14 adds
`hub_runs.dismissed_at_ms`, and version 15 adds the `hub_audit` table. No second database file, because the hub's
cost, task, and identity rows must join `sessions` and `usage_ledger` for FK and for one read path.

The database always lives in the app data directory, never inside a workspace. A workspace keeps its
config, agents, skills, and instructions as plain files under `<workspace>/.meerai`, so removing the
store never touches a user's files and removing a workspace never touches the store's other rows.
There is one config directory per workspace and it is derived, not stored: the project root is
`find_project_root` from the workspace directory, so a workspace cannot point its config at a
second location.

### D5 — Process shape. One single-instance daemon, lightweight `tokio` tasks, no actor framework.

One hub engine serves all workspaces, guarded by a single-instance lockfile in the
data directory (`$XDG_DATA_HOME/meerai/web.lock`). Starting `meerai web` in a directory starts the
daemon (or refuses cleanly if already running), binds `meerai-hub`'s own loopback HTTP/SSE server
with an empty `SessionRegistry`, registers that canonical directory if absent, and runs the
startup reconciler, scheduler tick task, and dispatcher/supervisor loop over `tokio::sync`
channels and `SessionRegistry`. Hub UI **New workspace** registers additional workspace directories
into the already-running daemon, and `Settings → Workspace` can remove a workspace once every agent
in it is deleted; the directory itself is never touched. No per-agent actor runtime, no supervisor tree abstraction above
what `tokio` already gives.

### D6 — Trigger inputs are typed, and only triggers or commands start a run.

A run has exactly four origins: `manual`, `schedule`, `webhook`, and `chain`. `hub_triggers.kind`
holds `schedule | webhook` (`chain` is emitted by the hub supervisor on worker transitions, stall
watchdogs, and restart recovery, not stored as a trigger row). A trigger can only cause a prompt
submission (plus optional `thread_key` routing); it cannot set a model, a mode, a workspace, a
permission, or a tool allowlist. Those belong to the agent's stored definition and to `PolicyEngine`.

### D7 — Scheduling arithmetic is in-house.

No `cron` crate is in `Cargo.lock`, and `jiff` 0.2 is already a workspace dependency. The hub parses
a five-field cron expression and an `every <n><s|m|h>` interval itself, in one module, with table
tests. A new dependency is a `deny.toml` review, not a phase-3 side effect. If the in-house parser
grows beyond one screen of logic, stop and propose a dependency instead of growing it.

### D8 — Threads are sessions. New columns, not new tables.

A hub thread is a `sessions` row carrying `agent_id` (and optional `external_thread_key`). Do not
add a `hub_threads` table that duplicates title, provider, model, and timestamps; that would be two
row owners for one fact.

### D9 — Standalone crate boundary (`meerai-hub`).

`meerai-hub` lives in its own crate and owns its loopback HTTP/SSE server, wire DTOs, webhook
ingress, scheduler, dispatcher, manager toolset, idle compaction driver, and embedded
workspace-first UI. It shares core workspace crates (`meerai-store`, `meerai-session`,
`meerai-agents`, `meerai-policy`, `meerai-providers`, `meerai-host`) and has **zero** dependency
on or edits to `meerai-tui`, `meerai-web`, `meerai-web-protocol`, or `meerai-commands`.

### D10 — Workspace directory feeding & optional `.meerai/hub.yml` blueprint.

Existing workspace surfaces (`AGENTS.md`, `.meerai/instructions.md`, `.meerai/agents/*.md`,
`.meerai/skills/*/SKILL.md`, `.meerai/settings.yml`, `.meerai/hooks.json`, `.mcp.json`) are
discovered automatically per workspace root using `meerai`'s existing tighten-only and explicit-trust
rules. An optional `.meerai/hub.yml` lets a workspace declare its intended orchestrator, workers,
and schedules in git, applied **only on explicit operator import/sync** (Hub UI **Import blueprint** or Hub
UI **Import blueprint**, bound to SHA-256). Imported agents default to `ask` (or `plan` for
`readonly`), never `auto`; MCP servers stay exclusively in `.mcp.json` (with `"hub"` reserved in
`RESERVED_SERVER_NAMES`); secrets stay exclusively in `vault_secrets` or connect-time `${VAR}`.

## 4. Target behavior

### 4.1 Data model (`v3.sql` plus `v4.sql`–`v18.sql` workspace, capability, sampling, budget, timezone, ops, env vault, network, MCP cache, ingress, and connector tables/columns)

```sql
CREATE TABLE hub_agents (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    workspace TEXT NOT NULL,             -- canonical workspace path
    agent_definition TEXT,
    instructions TEXT,
    provider TEXT,
    model TEXT,
    approval_mode TEXT NOT NULL,
    tool_profile TEXT NOT NULL DEFAULT 'full',            -- full | content | support | readonly
    allowed_tools_json TEXT,                              -- optional tighten-only JSON tool/MCP globs
    permissions_yaml TEXT,                                -- optional tighten-only PermissionRule list
    workspace_isolation TEXT NOT NULL DEFAULT 'shared_lock', -- shared_lock | git_worktree
    run_deadline_secs INTEGER NOT NULL,
    max_cost_usd REAL,
    max_concurrency INTEGER,
    role TEXT NOT NULL,                  -- orchestrator | worker
    managed_by TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    notify_manager TEXT NOT NULL DEFAULT 'always',        -- always | on_exception | never
    state TEXT NOT NULL,                 -- active | paused
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE UNIQUE INDEX hub_agents_one_active_orchestrator_per_workspace
    ON hub_agents(workspace) WHERE role = 'orchestrator' AND state = 'active';
CREATE INDEX hub_agents_by_workspace ON hub_agents(workspace, role, state);

CREATE TABLE hub_triggers (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,                  -- schedule | webhook
    spec TEXT NOT NULL,                  -- cron, interval, or trigger id; never a secret
    auth_mode TEXT NOT NULL DEFAULT 'bearer', -- bearer | hmac_sha256
    prompt TEXT NOT NULL,                -- prompt text (or webhook instruction prefix)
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
    trigger_id TEXT,                     -- webhook hub_triggers(id) or workspace .meerai/config.jsonc cron id (FK dropped in v9.sql)
    task_id TEXT REFERENCES hub_tasks(id) ON DELETE SET NULL,
    parent_run_id TEXT REFERENCES hub_runs(id) ON DELETE SET NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    prompt TEXT NOT NULL,
    origin TEXT NOT NULL,                -- manual | schedule | webhook | chain
    state TEXT NOT NULL,                 -- queued | running | parked | done | failed | cancelled | interrupted
    parked_reason TEXT,                  -- NULL | approval | question | env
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

- **Workspace environment & secret vault (`v10.sql`), network sandbox (`v11.sql`), MCP cache (`v12.sql`), & atomic ingress (`v13.sql`).** `hub_env_entries` stores per-workspace env metadata (`workspace`, `key`, `description`, `is_secret`, `is_set`), `hub_env_requests` tracks worker access or value-prompt requests (`pending_user | pending_orchestrator | granted | denied | cancelled`), and raw values live encrypted in Hub SQLite `vault_secrets` under `kind = 'env'` (`provider_id = "hub:env:<sha256(workspace)>:<KEY>"`)—never in SQLite metadata, `.meerai/` files, DTOs, or transcripts. Only explicitly granted keys (`HubAgentCapabilities.env_vars`) are injected dynamically as `WorldCommand.injected_env` (`$VAR`) into a worker's `code-shell`, `sac-run_script`, and `.meerai/tools/*.yml` subprocesses; active non-readonly orchestrators automatically inherit stored workspace env vars when their `env_vars` override list is empty (matching `OrchestratorCeiling`), and `hub-env_get` returns raw values only when `is_secret == false`. `hub_workspaces.network_policy_json` (`v11.sql`) and `HubAgentCapabilities.network` configure outbound sandbox network access (`deny`, `allowlist` with anchored host/host:port regexes enforced by `AllowlistProxy`, or `allow_all`), clamped by the orchestrator ceiling, always denied in `plan`/`readonly`, and resolved dynamically per command via `SharedNetworkPolicyResolver` so operator whitelisting takes effect immediately on live sessions. When `AllowlistProxy` or a denied sandbox blocks outbound requests in `code-shell`, stderr/hints report the blocked hostnames and instruct Hub agents to request host whitelisting. Under `WorkspaceWrite`, Seatbelt and Bubblewrap also default `UV_CACHE_DIR` and `BUN_INSTALL_CACHE_DIR` to writable temp subdirectories unless overridden by `injected_env`, so `uv` and `bun` workspace tool projects work without failing on read-only home cache directories. `mcp_tool_cache` (`v12.sql`) caches discovered MCP tools per workspace and server, and `v13.sql` adds `hub_runs.chain_depth` plus `hub_ingress` (`kind`, `source_id`, `event_key`, `payload_hash`, `run_id`, `state`) for atomic webhook and schedule deduplication.

- **Webhook token storage.** `hub_triggers.spec` for a webhook holds the trigger id only. The
  bearer/HMAC secret is generated by the hub on operator request, stored in `vault_secrets`
  (`meerai-store/src/v1.sql:6`) under `provider_id = "hub:webhook:<trigger_id>"` with
  `kind = 'webhook'`, and verified in constant time (`subtle::ConstantTimeEq`). `list_providers` /
  `auth list` filter to `'api' | 'oauth'` rows so webhook secrets never appear as LLM providers,
  and `reset-vault` reports cleared webhook tokens alongside provider credentials. A parsed trigger
  never holds a secret, matching the `${VAR}` rule on `.mcp.json`.

### 4.2 Daemon lifecycle

1. `meerai web [--port N] [--user NAME] [--password PASS] [--auth]` acquires the single-instance
   `web.lock`, opens the store, builds one shared `RoutingCoordinator` (with **no** shared USD cap,
   §4.4), initializes the hub active-run semaphore, per-workspace write locks, and dispatcher,
   and starts **one** loopback server that serves both the harness API and the hub API. The hub
   runs as `meerai_hub::HubEngine`, mounted on the same port under `/api/hub/`; it binds no socket
   and takes no second lock. There is no separate `meerai hub` command: the web client switches
   mode in the app, and mode switching selects that mode's config directory, data directory,
   credential store, and store database. Workspace registration and blueprint import happen in the
   Hub UI (New workspace, and Import Blueprint for a SHA-256-trusted `.meerai/hub.yml`).
2. **Reconciler.** On startup, every `hub_runs` row in `running` or `parked` is marked `interrupted`
   (with error `"interrupted by hub restart"`), and dangling tool calls in those sessions are closed
   via `heal_dangling_tool_calls` on next open. A restart never silently resumes an in-memory turn
   future. A `queued` row never had an in-memory future, so it survives: the supervisor re-adopts it
   normally unless it belongs to an orchestrator whose previous run on that session ended as
   `interrupted`, `failed`, or `cancelled` (in which case the queued run is marked `interrupted`
   for explicit user recovery). For every workspace that had `interrupted` worker runs, the
   reconciler records one pending `hub_restarted` signal for that workspace. It does not enqueue a
   wake-up run on open; the next orchestrator run injects the signal in its `RuntimeContext` brief
   and marks it delivered, letting the Hub UI open a recovery dialog (continue, compact, new
   session, or inspect) instead.
3. **Scheduler & workspace JSONC state.** Scheduled crons and workspace model/budget defaults live in `<workspace>/.meerai/config.jsonc` (validated against `site/schemas/workspace-config.schema.json`; runtime `next_fire_ms` state lives in SQLite `config` under `hub_cron_runtime_state`), while webhook triggers remain in `hub_triggers`. Each workspace's `<workspace>/.meerai/notifications.jsonc` stores durable run notifications (`v9.sql` drops `hub_notifications` and clears legacy schedule rows from `hub_triggers`), and pre-existing `.meerai/config.jsonc` crons remain `NeedsTrust` until explicitly SHA-256 trusted. The tick loop selects due enabled cron entries for trusted workspaces: for an active agent it first prepares the thread (created inside the agent's worktree when `workspace_isolation = git_worktree`), then advances `next_fire_ms` and inserts the `queued` run. Disabled crons or paused agents still advance `next_fire_ms` past `now` without enqueuing runs so they never accumulate a fire backlog. A thread that cannot be prepared leaves the occurrence pending for the next tick and surfaces the error. `Supervisor` skips manager chain wake-ups on operator-cancelled runs (`HubRunState::Cancelled`), suppresses duplicate `Parked` chain wake-ups for the same `HubParkedReason` on one run, and rebuilds live worker `PolicyEngine` state on the next run when agent permissions change while parked or running.
4. **Dispatcher and supervisor.** Subscribes to `SessionRegistry`'s **lossless lifecycle channel**
   (and watches `last_event_at_ms` on a stall-watchdog tick). For each queued run:
   - check agent `state == active`, rolling persisted spend (`usage_ledger`) against both per-agent
     (`hub_agents.max_cost_usd`, `cost_window`) and workspace (`hub_workspaces.max_cost_usd`,
     `cost_window`) caps, and per-agent `max_concurrency`;
   - acquire an active-run permit from the hub semaphore (`hub.max_concurrent_runs`) — plus the
     per-workspace write lock when the agent is write-capable with `workspace_isolation = shared_lock`
     (or prepare/open its assigned worktree when `git_worktree`);
   - obtain or create the agent's thread session (keyed by `(agent_id, external_thread_key)` when
     a webhook supplies `thread_key` — rejecting the reserved `hub-ops` key case-insensitively —
     or using the dedicated `hub-ops` internal operations thread for manager `chain` wake-ups,
     pinned to the agent's workspace/worktree, with `HarnessConfig::max_turn_secs = 0` and the
     role/profile-appropriate toolset);
   - if the agent is an `orchestrator`, inject the fresh `RuntimeContext` workspace brief (roster,
     open `hub_tasks`, active/parked/failed/interrupted runs, schedules) before submitting;
   - open the session in `SessionRegistry` if not live, send one `SubmitPrompt`, write/update the
     `hub_runs` row (`running`), and start a hub-owned active-execution deadline timer for
     `run_deadline_secs` (paused whenever `parked`);
   - process lossless lifecycle events:
     - update `last_event_at_ms` on every step/tool/activity event; emit a `stalled` /
       `progress_check` `chain` wake-up if a live non-parked run goes silent past
       `hub.stall_warn_secs` or `hub.progress_check_secs`;
     - on `ApprovalRequested` or escalated `QuestionAsked`: mark the run `parked`, pause its active
       deadline timer, release its active-run permit (and workspace write lock if held), and wake the
       orchestrator if `notify_manager` != `never`;
     - queue live inbox responses. Re-acquire the global active-run permit, check per-agent
       concurrency, and take the required write lock **before** delivering the response. Resume
       the deadline timer and return the run to `running`. A queued response remains in memory;
       the underlying request remains pending until answered;
     - on `UsageUpdated`: enforce both `hub_agents.{max_cost_usd, cost_window}` and
       `hub_workspaces.{max_cost_usd, cost_window}` rolling caps mid-run (sending
       `AgentCommand::Cancel` and recording a budget error if exceeded) and track the latest
       context watermark;
     - on `WorkerExited` (unexpected worker crash/panic before `TurnCompleted`): mark the run
       `failed`, release permits/write lock, heal on next open, and wake the workspace orchestrator;
     - on `TurnCompleted` or terminal error: finalize `hub_runs` (`done`, `failed`, or
       `cancelled`), release permits/write lock, record duration/cost/error, and:
       1. apply `notify_manager` (`always | on_exception | never`) to enqueue a coalesced `chain`
          wake-up for the active orchestrator of that worker's canonical workspace;
       2. run the post-turn **idle compaction check** (Q7): if the session is active, under
          budget, has no queued prompt, and either context watermark >=
          `hub.idle_compact_watermark_pct` or uncompacted turns >= `hub.compact_after_turns`, send
          `AgentCommand::Compact` with the role-appropriate `focus`.
   - never send a second `SubmitPrompt` while a turn runs on the same session; queue behind it.
5. **Shutdown.** Ctrl-C or `POST /api/hub/stop` cancels every active run, waits for
   `SessionRegistry::shutdown_all`, and drains `meerai-hub`'s HTTP server cleanly.

### 4.3 Inbox (Approvals and Questions)

The hub inbox is a **projection of the session log**, not a new table:

- A pending approval is a `SessionEvent::ApprovalRequested` (`meerai-session/src/event.rs:317`)
  with no matching `ApprovalDecided` (`:322`) in the same session.
- A pending question is a `SessionEvent::QuestionAsked` (`:327`) with no matching
  `QuestionAnswered` (`:331`) in the same session, filtered by escalation state (orchestrator
  questions and operator-escalated worker questions appear immediately; unescalated worker
  questions appear only while no orchestrator is active for that workspace or if the operator
  toggles "show all").
- `meerai-session` exposes one read query for unresolved approvals/questions; `meerai-hub` maps
  them into inbox rows carrying `workspace`, `session_id`, `agent_id`, `run_id`, `created_at_ms`,
  `stale`, and `interrupted` (`true` when the owning run is `interrupted` rather than live
  `parked`).
- Live items are answered through `SessionRegistry::decide_approval` and
  `SessionRegistry::answer_question`.
- Post-restart `interrupted: true` items can still be resolved from the inbox: answering appends
  `ApprovalDecided` (and records any `Session` grant in the agent's policy state) or
  `QuestionAnswered` to the session log, clears the item from the inbox, and — when approved/answered
  with "approve & re-run" — explicitly enqueues a fresh `manual` continuation run on that thread
  after `heal_dangling_tool_calls`.
- Items pending longer than `hub.approval_stale_secs` are flagged stale and sorted to the top of
  the inbox.

### 4.4 Budget and Concurrency

- **Two-layer concurrency + write lock.** The hub dispatcher owns a global active-run semaphore
  (`hub.max_concurrent_runs`) that bounds live turns (releasing permits while a run is `parked`),
  plus directory-scoped write locks for `shared_lock` writers (overlapping writable paths serialize;
  disjoint department directories and Delegate-only Orchestrators run in parallel). Every session
  receives one shared
  `RoutingCoordinator` for provider-level HTTP stream concurrency.
- **Spend-cap isolation (`AcceptForSession` guard).** `enforce_spend_cap`
  (`meerai-agents/src/multi_turn_agent/compaction.rs:510-512`) calls `coordinator.set_cap(None)` on
  `AcceptForSession`. In hub mode, `RoutingCoordinator`'s shared USD cap is left unset (`None`)
  so one agent's approval can never disable spending limits for other agents.
- **Persisted per-agent and workspace rolling spend caps.** `AgentHarness` carries
  `agent_id: Option<String>` so `record_usage_row` populates `usage_ledger.agent_id`. `UsageRepo`
  provides window-bounded `cost_by_agent_since` and `cost_by_workspace_since` queries. Both
  `hub_agents` and `hub_workspaces` carry `(max_cost_usd, cost_window)` where `HubCostWindow` is
  `lifetime | daily | monthly` (UTC calendar day/month boundaries). Before starting a run (and
  mid-run on `UsageUpdated`), the supervisor checks both the agent cap and the workspace cap and
  refuses or cancels the turn if either is exhausted.
- **Timezone-aware schedules and durable ingress.** `hub_triggers.timezone` accepts an IANA
  timezone name (validated via `jiff`) for cron arithmetic. Webhook requests accept an optional
  `idempotency_key`; acceptance is recorded in `hub_ingress` together with the queued run in one
  transaction, keyed by trigger and event key. A retry returns the original run, and reusing a key
  with a different payload is refused. Schedule occurrences are keyed by trigger and due time, so a
  replayed tick does not create a second run. `hub_runs.chain_depth` is persisted, so a recovered
  queued run keeps its delegation depth.
- **Deletion cascade.** `usage_ledger.session_id` cascades on session delete (`v1.sql:117`). To
  prevent deleting a thread from erasing an agent's spend history, deleting a session while its
  owning `hub_agents` row exists is refused. Deleting an agent deletes its triggers, runs,
  sessions, and ledger rows together in one transaction.

### 4.5 Long-history compaction, state preservation, and transcript memory

Multi-week orchestrator and worker threads require compaction, compaction-proof operational state,
and bounded live memory:

1. **In-turn pressure compaction.** `HarnessConfig::high_watermark_pct` (`75%`) and
   `ProjectionPolicy::clear_old_tool_results = true` stay active on every hub session.
2. **Automatic between-run (idle) compaction.** After `TurnCompleted`, `meerai-hub` checks context
   watermark against `hub.idle_compact_watermark_pct` (default `60%`) and uncompacted turn count
   (via `meerai-session`) against `hub.compact_after_turns` (default `24`). When exceeded — and
   the agent is active, under spend cap, and has no open compaction — `meerai-hub` sends
   `AgentCommand::Compact { focus, from_turn_id: None }` with a role-aware focus prompt
   (orchestrator orders/tasks/roster/blockers vs. worker task/files/issues), using the cache-aware
   same-model summarizer and triggering `MemoryCapture`.
3. **Manual compaction.** Operators can trigger compaction from any thread in the Hub UI via
   `POST /api/hub/sessions/{id}/compact`.
4. **Bounded live window and paginated replay.** `SessionRecord.entries`
   (`meerai-host/src/registry.rs:386`) grows without bound today and `to_detail` clones it on every
   read. `meerai-host` therefore maintains a bounded live window (`hub.live_window_entries`, newest
   `N` entries in RAM) and `meerai-hub` serves older pre-compaction pages on demand via
   `GET /api/hub/sessions/{id}/events?before_seq=...` using `replay_from_events`.
5. **Compaction-proof operational state.** Before every orchestrator turn, the hub injects a fresh
   `RuntimeContext` brief of live `hub_agents`, built-in `[WorkerTemplates]`, `hub_tasks`,
   `hub_runs`, and `hub_triggers` in that workspace; standing instructions live in
   `hub_agents.instructions` and pinned `project_memories`; critical directive turns can be pinned
   via `AgentCommand::SetTurnPinned`.

### 4.6 Manager (Orchestrator) and Subordinates (Workers)

Each workspace is a flat 2-level org. `hub_agents.role` is `orchestrator` (Level 1) or `worker`
(Level 2). At most one active agent per canonical `workspace` holds `role = orchestrator` (enforced
by the partial unique index in §4.1; promoting a second in the same workspace is refused until the
first is paused or demoted). `managed_by` records which orchestrator created a worker for audit
only. Every `hub-*` tool is strictly scoped to the caller orchestrator's own canonical workspace
(`hub.max_workers` applies per workspace), and cross-workspace reads or mutations are refused (`403`)
— with the sole exception of operator-allowlisted `hub-message_orchestrator` links (Q6).

**Starter worker templates and orchestrator framing.** Creating a workspace creates only the workspace orchestrator so workers are created on demand when the orchestrator needs them. When launching an orchestrator (`role = orchestrator`), the runtime prepends `DEFAULT_ORCHESTRATOR_INSTRUCTIONS` so the orchestrator plans multi-step goals (`loop-plan` + `hub-task_upsert`), delegates via `hub-assign`, answers routine worker questions, monitors progress, verifies outputs, and reports clear outcomes rather than micromanaging or stalling on low-risk decisions. Five domain-agnostic starter task-worker templates (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`, all defaulting to `notify_manager = always`) plus `support` and `content` (`notify_manager = on_exception`) are available: `explorer`, `planner`, and `reviewer` use `readonly` / `plan`, while `implementer` and `integrator` (building tools, connectors, workflows, and `.mcp.json` integrations for other workers) use `full` / `ask`. The orchestrator can create or assign workers on demand from any template via `template` on `hub-agent_create` or `hub-assign`, reuse existing workers, or tailor their instructions via `hub-agent_update`. Operators can also list templates via `GET /api/hub/worker-templates` and explicitly seed starter workers via `POST /api/hub/workspaces/seed-workers`.

**Per-worker scoped capabilities and escalation.** Each Hub agent can hold structured
`capabilities` (`hub_agents.capabilities_json`) across five dimensions: `mcp_servers` (`deny | ask
| allow` per server), `working_dirs` (`none | read | read_write` per path), `subagents` (`deny |
ask | allow` per subagent type), `tools` (`deny | ask | allow` per tool or glob), and `network`
(`HubNetworkPolicy`). Worker permissions never exceed the workspace and orchestrator ceilings (`approval_mode`, `tool_profile`,
and all capability dimensions are clamped on create, update, orchestrator grant, and session
build). Workers have a read-classified `hub-request_permission` tool to request extra permissions
(including `kind = "network"` for hostnames or wildcard domains such as `*.example.com`, rejecting
private/local/IP/broad `*` targets) from the orchestrator, and orchestrators have `hub-request_network`
to ask the operator to whitelist outbound hosts directly. The orchestrator decides worker requests via `hub-list_permission_requests` and
`hub-decide_permission_request` (`grant`, `deny`, or `ask_user`); grants above the orchestrator's
ceiling are refused (`403`) and must be escalated (`ask_user`) to the operator Ops Inbox / Attention drawer, where
operator approval updates both the workspace/orchestrator ceiling and the worker capability together and immediately takes effect on live sessions. Live network requests (`hub-request_network` or `hub-request_permission` with `kind = "network"`) park the active run on `HubParkedReason::Permission` until every requested host is decided and wake the turn in place without queuing synthetic chat messages; when no live waiter is parked, multiple operator approvals coalesce into a single queued notice per session.

#### Manager toolset (`hub-*`, registered on `role = orchestrator` only)

| Tool | Effect | Authority / Clamping |
| --- | --- | --- |
| `hub-agent_create` | Create a persistent subordinate (`name`, `workspace`, optional `template` in `explorer \| planner \| implementer \| reviewer \| integrator \| support \| content`, `definition`, `instructions`, `provider`, `model`, `approval_mode`, `tool_profile`, `allowed_tools`, `permissions_yaml`, `capabilities`, `workspace_isolation`, `notify_manager`, `max_cost_usd`, `cost_window`, `run_deadline_secs`) | `workspace` must equal or sit inside the orchestrator's canonical workspace (cross-workspace refused `403`); `approval_mode`, `tool_profile`, `capabilities`, `allowed_tools`, and `permissions_yaml` cannot loosen past orchestrator ceilings; `max_cost_usd` <= orchestrator remaining budget and `cost_window` >= orchestrator strictness when capped; workspace roster count < `hub.max_workers` |
| `hub-agent_update` | Update subordinate `instructions`, `definition`, `provider`, `model`, `approval_mode`, `tool_profile`, `allowed_tools`, `permissions_yaml`, `capabilities`, `workspace_isolation`, `notify_manager`, `max_cost_usd`, `cost_window`, `run_deadline_secs`, or `state` (`active \| paused`); explicit `null` clears optional fields and refreshes idle live sessions | Same workspace and ceiling clamping rules; cannot promote to `orchestrator` |
| `hub-agent_remove` | Delete a worker (with confirmation if active) | Only `role = worker` in the orchestrator's workspace; cancels active runs first |
| `hub-trigger_set` | Create, edit, or toggle a `schedule` trigger (`cron` or `every`, optional IANA `timezone`, `prompt`, `enabled`) on a worker. Pass `trigger_id` with `spec`, `prompt`, `timezone`, or `agent_id` to edit; pass `trigger_id` alone to toggle `enabled`; pass `agent_id`, `spec`, and `prompt` to create | `schedule` only, same workspace; **never** creates or reads `webhook` triggers or tokens |
| `hub-trigger_remove` | Delete a worker's `schedule` trigger | `schedule` only, same workspace |
| `hub-task_upsert` / `hub-task_list` / `hub-task_remove` | Create, update (`open \| in_progress \| blocked \| done \| cancelled`), assign, list, and delete durable workspace orders in `hub_tasks` | Scoped to the orchestrator's workspace |
| `hub-assign` | Enqueue a task run (`prompt`, optional `task_id`) on an existing worker by `agent_id`/`name`, or create-and-run a new worker (optionally from `template`, `max_cost_usd`, `cost_window`); returns `(agent_id, run_id)` immediately without awaiting. A `task_id` must exist in the manager's workspace; the assignment and active run are recorded on the task | Target must be in the orchestrator's workspace; clamps any newly created worker fields to orchestrator ceilings; checks budget and concurrency |
| `hub-observe` | Read workspace roster status, `hub_tasks`, active/recent `hub_runs` (`state`, `parked_reason`, `steps_used`, `active_tool`, `last_event_at_ms`, `stalled`, `cost`, `duration`), and pending inbox summary | Read-only, scoped to the orchestrator's workspace |
| `hub-follow` | Pull the bounded tail of one worker attempt, plus run and thread id. Pass `run_id` to target an exact attempt; omit it to use the worker's latest run. A `run_id` that belongs to another worker is rejected | Read-only, same workspace; never pushes full transcript into orchestrator context |
| `hub-amend` | Modify one live worker run: `steer` (`AgentCommand::Steer`), `approval_mode` (`AgentCommand::SetPermissionMode`), `max_session_tokens` / `max_cost_usd` (`AgentCommand::SetBudget`). Queued runs are rejected; use `hub-continue` or the queued-prompt route instead. The run must be the session's active run; the change is not written to the worker's roster record | Same workspace and `role = worker`; mode is clamped to the orchestrator's mode; budget cannot exceed orchestrator remaining budget |
| `hub-continue` | Resume an `interrupted`, `cancelled`, or `failed` worker run on its existing thread after `heal_dangling_tool_calls` with a continuation prompt | Same workspace; auto-allowed for read-only/exploration turns; requires explicit state-verification / inspection note if the interrupted turn logged `Write`, `Execute`, or `External` tool calls |
| `hub-rewind` | Roll back partial workspace file edits from a stopped/crashed worker turn via `AgentCommand::Rewind` on existing `CheckpointCreated` snapshots | Same workspace; `role = worker` only |
| `hub-checkpoint_create` | Create a git-backed whole-workspace snapshot (`label`, optional `reason`, `snapshot_id`, `tags`) in the isolated shadow bare repository (shared via `meerai-host::checkpoints`) | Same workspace; never mutates project `.git` `HEAD`, branches, or index |
| `hub-checkpoint_list` | List recent shadow-git workspace checkpoints in reverse chronological order (`limit`) | Read-only, same workspace |
| `hub-checkpoint_diff` | Diff a checkpoint against another checkpoint or the live `working_tree` (`include_patch` capped at 24 KiB) | Read-only, same workspace |
| `hub-checkpoint_restore` | Restore the workspace (or relative `paths`) to a checkpoint after creating an `auto-pre-restore` safety checkpoint | Same workspace; refuses while workers are `running` unless `force = true`; rejects path traversal and `.git` paths |

Hub Desktop exposes shared workspace version-control panels inside **Workspace & Team → Checkpoints** (`WorkspaceCheckpointsPanel` and `WorkspaceChangesPanel` from `meerai-desktop/lib/ui/shared/{workspace_checkpoints_panel,workspace_changes_panel}.dart`) and prompt-driven instructions updates inside **Instructions & Blueprint** (`PromptDiffApplyDialog` from `meerai-desktop/lib/ui/shared/prompt_diff_apply_dialog.dart`). Neutral shared logic lives in `meerai-host::{checkpoints, worktree, diff, text_proposal}` and `meerai-protocol::checkpoints`:
- `GET /api/hub/workspaces/checkpoints?workspace=<ws>&limit=<n>`
- `GET /api/hub/workspaces/checkpoints/diff?workspace=<ws>&from=<id>&to=<id|working_tree>&patch=true|false`
- `POST /api/hub/workspaces/checkpoints`
- `POST /api/hub/workspaces/checkpoints/restore`
- `GET /api/hub/workspaces/worktrees?workspace=<ws>`
- `GET /api/hub/agents/:id/worktree/diff?patch=true|false`
- `POST /api/hub/agents/:id/worktree/apply` (refuses overlapping dirty workspace edits with `409`, creates safety and applied checkpoints)
- `POST /api/hub/agents/:id/worktree/discard`
- `GET /api/hub/workspaces/changes?workspace=<ws>`
- `GET /api/hub/workspaces/changes/diff?workspace=<ws>&path=<rel>&status=<st>`
- `POST /api/hub/workspaces/changes/stage`
- `POST /api/hub/workspaces/changes/commit` (manual scoped Git commit using `meerai_host::commit_workspace_changes`)
- `POST /api/hub/workspaces/auto-commit` (operator-owned SQLite `hub_workspaces.auto_commit` toggle; default on, never enabled by untrusted repo files)
- `POST /api/hub/workspaces/instructions/propose`
- `POST /api/hub/workspaces/instructions/apply` (takes an automatic pre-edit shadow-git checkpoint and returns `409` on stale `baseSha256`)

When workspace `auto_commit` is enabled (default `true` on `hub_workspaces`, schema v23), Hub creates scoped commits via the neutral isolated-index helper `meerai_host::commit_workspace_changes` only for completed writable runs (diffed against an automatic pre-run shadow-git checkpoint so unrelated dirty files stay untouched) and `apply_agent_worktree` — not individual workspace config, prompt, or connector edits.

Visual media captures (`studio_snapshots`) remain Studio-only; Hub shares only shadow-git checkpoints, worktrees, working-tree Git changes, and prompt-driven document diff/apply.

Hub Desktop uses the shared Agent-style tabbed right drawer (`DrawerTabBar` in `meerai-desktop/lib/ui/widgets/drawer_tab_bar.dart` and `HubDrawerPanel` in `meerai-desktop/lib/features/hub/hub_drawer_panel.dart`) with openable/closeable tabs (`Needs Review`, `Sessions`, `Behaviors`, `Memory`, and persistent `Terminal` tabs).
| `hub-answer_question` | Answer a worker's parked `question-ask` via `SessionRegistry::answer_question` | Questions only, same workspace; **never** answers `ApprovalRequested` |
| `hub-escalate_question` | Mark a worker's parked `question-ask` as escalated to the operator inbox | Read/supervision only, same workspace |
| `hub-list_permission_requests` | List worker permission requests in this workspace (optionally filtered by status) | Read-only, same workspace |
| `hub-decide_permission_request` | Decide a worker permission request (`grant`, `deny`, or `ask_user` to escalate to operator) | Same workspace; `grant` refused `403` when requested level exceeds orchestrator ceiling |
| `hub-request_network` | Ask the operator to whitelist one or more outbound hostnames or wildcard domains (`*.example.com`) for this workspace | Read-classified; rejects empty, `localhost`/`*.local`, IP literals, single-label, and bare `*` targets; operator approval widens workspace allowlist live |
| `hub-env_list` | List configured workspace environment variable and secret metadata (`key`, `description`, `is_secret`, `is_set`) without exposing secret values | Read-only, same workspace |
| `hub-env_get` | Access a stored workspace env variable (returning non-secret values or confirming shell injection for secrets), or escalate to the operator (`HubParkedReason::Env`) when restricted by `inherit`/`ask` or missing | Read-only, same workspace; respects explicit `deny` overrides |
| `hub-env_set` | Prompt the human operator (suspending cleanly via `HubParkedReason::Env`) to store/update an env var or secret in Hub `vault_secrets` (`kind = 'env'`) | Available to both orchestrators and workers; secret values stay out of transcripts and tool outputs |
| `hub-decide_env_request` | Approve (`grant`), deny (`deny`), or escalate (`ask_user`) a worker's `hub-env_get` request for an already-stored workspace env var | Same workspace; `grant` refused `403` if outside orchestrator's `env_vars` ceiling when restricted |
| `hub-stop` | Cancel a worker's active or queued run (`AgentCommand::Cancel`, run moves to `cancelled`) | Only `role = worker` in the orchestrator's workspace |
| `hub-run_remove` | Delete a finished, failed, cancelled, or interrupted worker run from history | Only `role = worker` in the orchestrator's workspace; active runs must be stopped first |
| `hub-message_orchestrator` | Send a bounded message (`target_workspace`, `subject`, `message`) to another workspace's active orchestrator | Requires an enabled directed link in `hub_workspace_links` (`403` otherwise); capped at `hub.report_max_chars`; screened via `screen_untrusted_text`; shares `hub.max_chain_depth`; never accesses target files, roster, or workers |
| `hub-suggest_tool` | Check host/workspace tool availability and build setup suggestions (plus optional operator notification) for runtimes (`nodejs`, `uv`, `bun`, `nvm`), MCP servers (`browse` from `https://github.com/anomalyco/browse`), or coding choices (ACP `agy`/`claude`/other vs. a dedicated coding worker) | Read-only, same workspace; emits only an informational operator notification when `notify_user` is enabled |

#### Required `meerai-agents` and `meerai-host` changes (localized, minimal)

`Steer` and `SetPermissionMode` are already handled in `drain_inbox`
(`meerai-agents/src/multi_turn_agent/worker.rs:21-22`) and `handle_live_command`
(`meerai-agents/src/multi_turn_agent/tools.rs:1749-1755`). Because hub workers run as top-level
sessions in `SessionRegistry`, the hub already holds each worker's `cmd_tx`. Four targeted edits
support live amend, per-agent usage tracking, and crash-safe supervision:

1. **Dynamic `plan_mode` refresh in `turn.rs`.** `turn.rs:355` currently captures `plan_mode` once
   before the step loop and reuses it at `turn.rs:644`. Recompute `plan_mode` from
   `harness.policy.mode() == ApprovalMode::Plan` on each step refresh (keeping MCP tools excluded in
   `plan` mode), and log a `SessionEvent::UserMessage { source: InputSource::RuntimeContext, .. }`
   note when `SetPermissionMode` changes the mode mid-turn so the change is visible in the
   transcript.
2. **`AgentCommand::SetBudget` variant.** Add
   `AgentCommand::SetBudget { max_session_tokens: Option<u64>, max_cost_usd: Option<f64> }` to
   `meerai-agents/src/events.rs`, forward it to `inbox_tx` in `worker.rs`, apply it in
   `handle_live_command` (updating `harness.config.max_session_tokens` and the hub's run budget),
   and log a `RuntimeContext` notice in the transcript.
3. **`agent_id` on `AgentHarness`.** Pass `agent_id: Option<String>` through `AgentHarness` into
   `record_usage_row` (`meerai-agents/src/multi_turn_agent/mod.rs:1064`) instead of `None`.
4. **Lossless lifecycle channel & `WorkerExited` (`meerai-host`).** In `meerai-host/src/registry.rs`,
   when `run_pump` (`:539`) observes `event_rx` closing mid-turn without `TurnCompleted`, emit a
   synthetic `WorkerExited` lifecycle event, and expose a dedicated lossless lifecycle channel
   (omitting `ItemDelta` streaming chunks) for `meerai-hub`.

#### Hard rule: four-layer worker and workspace isolation

1. **Route/action gate:** The hub refuses `POST /api/hub/agents`, trigger mutations, and roster
   actions originating from a worker or trigger session (`403`), and refuses cross-workspace reads
   or mutations originating from another workspace's orchestrator (`403`). Cross-workspace
   orchestrator messages are permitted **only** across enabled directed rows in
   `hub_workspace_links`.
2. **Orchestrator-only toolset:** `hub-*` tools are registered only when `role == orchestrator`.
3. **Stripped worker session builder:** When `CliSessionHost` opens a `role == worker` hub session,
   it omits `SubagentToolset` (`subagent-run`) and `AcpRunToolset` (`acp-run`) unless the worker's
   `capabilities` grant them under a permitting `tool_profile` (specifically `implementer`
   receives `acp-*` under `HubToolProfile::Full` so it can either code directly or delegate/manage
   external ACP agents `agy`/`claude`/`codex`), and always omits `WorkspaceToolset` (`workspace-cd`)
   so workers stay within their configured workspace/worktree.
4. **Per-agent least-privilege profile & untrusted webhook screening:** `tool_profile`
   (`full | content | support | readonly`), `allowed_tools_json`, and tighten-only
   `permissions_yaml` restrict which built-in and MCP tools a worker receives and which actions
   require operator approval; external webhook inputs are wrapped via `screen_untrusted_text`.
   In-turn `subagent-run` children inherit the same effective profile, allowlist, disabled-tool
   set, capability grants, and MCP allowlist, so a child can only narrow the worker's authority.
   Child spend is reported with the child's own step cost and counts toward the worker run budget.

#### Bounded reports and proactive manager summaries

- `hub-follow` returns at most `hub.report_max_chars` (default `4 000`) plus a reference to the
  worker's thread (`session_id`) so the operator can inspect the full transcript in the Hub UI.
- When `chain` wake-ups fire on worker completion, failure, stall, restart recovery, or `parked`
  state, the orchestrator runs in its dedicated `hub-ops` internal thread (never a keyed customer
  conversation), reviews the compact metadata and `hub_tasks` board (calling `hub-follow`
  only when needed), steers/continues/rewinds/answers if within its authority, updates `hub_tasks`,
  and posts a concise outcome or blocker report to that internal thread.

### 4.7 Hub UI (workspace mode in `meerai-web/app`)

`meerai-hub` is a pure-Rust, UI-agnostic library crate (`HubEngine`, `HubRunner`, scheduler, durable tasks/triggers/inbox; zero HTTP dependencies, zero static assets). `meerai-web` mounts `/api/hub/*` routes on the same loopback server behind `ServeAuth` (except webhook ingest at `POST /api/hub/hooks/{id}`, which authenticates by trigger secret), and `meerai-web/app` renders Hub tabs using `--m-*` tokens in `src/index.css`:

| Surface | Content | Endpoint |
| --- | --- | --- |
| Workspaces rail | Compact list of registered workspaces with a running/failed dot and worker count. `+ Workspace` opens a three-step **New workspace** wizard, so one action registers the directory, writes its directory permissions, and creates its orchestrator; registering an already-registered workspace does not recreate its orchestrator. Creating a workspace writes a starter `.meerai/instructions.md` when the workspace has none, and never overwrites an existing one; the config directory is always `<workspace>/.meerai` and is derived, not a wizard field. The rail collapses from the top-bar left toggle or `Alt+S` | `GET /api/hub/workspaces`, `POST /api/hub/workspaces/create`, `POST /api/hub/workspaces/trust`, `POST /api/hub/workspaces/import-blueprint` |
| Worker and orchestrator model changes | A live thread takes the agent's stored `provider` + `model` as truth. `POST /api/hub/agents/{id}/update` pushes a changed selection into every live thread immediately, and each queued run re-applies it before submitting, so a thread opened under an earlier provider does not keep running it. `POST /api/hub/sessions/{id}/model` changes one thread: it updates the live session, the agent row, and the `sessions` row, and `GET /api/hub/sessions/{id}/events` returns the live `provider`/`model` so the composer chip reflects the change. The Hub model picker reads `hub.providers`, never the Agent catalog. Effort and temperature are separate from the model: `POST /api/hub/sessions/{id}/sampling` calls `SessionRegistry::set_sampling` on the live thread, works while a turn runs, and persists to the `sessions` row. `GET /api/hub/agents/{id}/threads` returns each thread's `effort` and `temperature`, so the composer shows the open thread's values after a switch or reload. With no thread open, the composer changes the orchestrator's own `effort` and `temperature` through `POST /api/hub/agents/{id}/update` | `POST /api/hub/agents/{id}/update`, `POST /api/hub/sessions/{id}/{model\|sampling}` |
| Chat | Direct 1-click operator chat across the workspace orchestrator (Manager) and workers from the left sidebar **Team** roster (with live status dot and pending count badges) plus a responsive quick-switch pill strip when the rail is collapsed, with per-agent conversation headers and scoped thread tabs (`HubTabStrip` in the top bar for Agent mode remains clean). Uses Markdown rendering, load-earlier history, and per-row `Rewind`. The composer and transcript reuse the Agent components (`views/composer_controls.rs`, `views/transcript.rs` `TranscriptScroll`): a model chip (selectable before or after opening a thread), a sampling chip that cycles effort, an approval-mode chip, a live run status that doubles as `Stop`, active-agent composer placeholder, Enter to send, Shift+Enter for a newline, a `/`-command hint row, and the same `80px` near-bottom auto-follow + floating `↓ Latest` jump button when scrolled up. In-thread approvals and questions reuse `render_inbox_item` alongside the right-side Pending/Permission requests panel. Maintenance actions and skill invocation are slash commands: `/compact [focus]`, `/cancel`, `/mode plan\|ask\|auto`, `/effort low\|medium\|high\|extrahigh\|max`, `/model`, `/rewind [both\|code\|conversation]`, `/new [first message]`, `/delete`, `/skill <id> [prompt]`, `/skills`, and `/help`, and inline `@skill/<id>` mentions apply workspace skills before sending (mention-only applies without starting a turn; prompt text preserves the raw input as `display`). Workspace skills are discovered strictly via `load_workspace_only_definitions` (`.meerai/skills`, `.agents/skills`, `.claude/skills`, read-only, symlinks skipped) and indexed in Hub system prompts via screened `skill_index` (8 KiB cap). while the thread header and tab close open `RemoveSessionDialog` (`Summarize & remove` with optional focus to save a summary to Brain before deleting via `POST /api/hub/sessions/{id}/summarize-delete`, or `Remove without summary` via `DELETE /api/hub/sessions/{id}`; both keep workspace files and durable `hub_tasks`). Recovery/resume prompts for finished (`done`) or broken (`failed`, `cancelled`, `interrupted`) orchestrator sessions open `HubSessionRecoveryModal` so the operator can resume/continue, inspect, compact, or start a new session (and broken runs also surface in the header `Recovery needed` pill, the `Alerts` popover, and `Ops` rather than inline inside chat history). Deleting a session removes the thread row, its runs/permissions, and its on-disk transcript | `GET/api/hub/agents/{id}/threads`, `GET /api/hub/sessions/{id}/events`, `GET /api/hub/workspaces/skills`, `POST /api/hub/sessions/{id}/apply-skill`, `POST /api/hub/sessions/{id}/{prompt\|compact\|rewind\|cancel\|model\|mode\|summarize-delete}`, `DELETE /api/hub/sessions/{id}`, `POST /api/hub/agents/{id}/run` (`new_thread: true` for `/new`) |
| Team | The whole team for the selected workspace: a roster row with the workspace path, the orchestrator section, then the workers. `+ New worker` opens `HubAgentModal` with a **Role** choice, per-agent `effort`, `temperature`, `max_cost_usd`, rolling `cost_window` (`lifetime \| daily \| monthly`), and scoped capability pickers (`+ Pick MCP`, `+ Pick Subagent`, `+ Pick Tool`, `+ Pick Env Var`, `+ Pick External Dir`), and a visible `Workspace:` line. The orchestrator card exposes `Open chat`, `Run`, and an overflow `⋯` menu (`Configure`, `Pause`/`Resume`, and `Delete` via `HubConfirmModal`); a worker card exposes `Run`, `Open chat`, and the same `⋯` overflow menu. Provider, model, effort, and temperature inherit from workspace defaults unless overridden | `GET/POST /api/hub/agents`, `POST /api/hub/agents/{id}/{update\|pause\|resume\|delete\|run}`, `GET /api/hub/agents/{id}/threads` |
| Work | One tab for delivery: the durable task board (`open \| in_progress \| blocked \| done \| cancelled`) with assignee picker, quick `Mark done`/`Reopen`, and `Delete`, followed by run history grouped by `session_id` with `Clean up sessions` / `Clear finished runs` cleanup triggers (`HubConfirmModal`), session-level header badges (`active`, `done`, `failed/stopped`, total cost) plus `Inspect session` and `Remove session` (`RemoveSessionDialog` with summarize-and-remove or direct delete), and per-run rows showing origin/state/cost, errors, `Stop`, inline `Amend` (`running`), inline `Continue` (`failed \| cancelled \| interrupted` only), `Remove session` (non-active runs), and 1-click `Clear` (`done \| failed \| cancelled \| interrupted`) without deleting the chat session | `GET/POST /api/hub/tasks`, `DELETE /api/hub/tasks/{id}`, `GET/POST /api/hub/runs`, `DELETE /api/hub/runs/{id}`, `POST /api/hub/runs/{id}/{stop\|amend\|continue\|queued-prompt\|steer-queued}`, `POST /api/hub/workspaces/cleanup`, `POST /api/hub/sessions/{id}/summarize-delete`, `DELETE /api/hub/sessions/{id}` |
| Triggers | Cron schedules (with optional IANA `timezone`) and webhooks (`bearer \| hmac_sha256`, optional `idempotency_key`), visible webhook endpoint path + `Copy URL`, one-time secret reveal/copy banner, `Enable`/`Disable`, `Edit` (cron spec/timezone or target agent & prompt), `Rotate`/`Revoke` token, and `HubConfirmModal` delete confirmation | `GET/POST /api/hub/triggers`, `POST /api/hub/triggers/{id}/{toggle\|update\|delete\|rotate-token\|revoke-token}` |
| Ops | The `Ops` tab is one filtered view over the shared attention list: session recovery cards (when the latest orchestrator run ended interrupted/failed/cancelled), pending approvals, escalated worker permission requests, pending env variable/secret requests, questions across workspaces, failed runs (`Open session` and soft `Dismiss` via `POST /api/hub/runs/{id}/dismiss`, preserving `Continue` retry and webhook dedup), pending trust reviews, and durable run notifications with Acknowledge. The Hub header `Attention` entry point opens the same list in a panel, URL-addressable at `/hub/attention` and `/hub/attention/{kind}`, and the Hub `Chat` requests sidebar renders it too, so one request has one shape and one action set everywhere. The classic view switch keeps a count badge on `Ops`, so parked work is never silent. Every decision reports pending and failure inline | `GET /api/hub/inbox`, `POST /api/hub/inbox/{sid}/{approvals\|questions}/{rid}`, `GET /api/hub/permission-requests`, `POST /api/hub/permission-requests/{id}/decide`, `GET /api/hub/env-requests`, `POST /api/hub/env-requests/{id}/{provide\|decide}`, `POST /api/hub/runs/{id}/dismiss`, `GET /api/hub/notifications`, `POST /api/hub/notifications/{id}/ack` |
| Workspace / Brain & Settings | Configuration only, never creation. The `Workspace` tab includes the **Brain** section (`/hub/workspace/brain`, also opened from the Hub header `Brain` button) to search, filter (`notice`, `decision`, `progress`, `fact`, `convention`), add, edit, pin, and delete persistent workspace memories; only pinned invariants preload (capped at 2 KiB and injection-screened) into `[Brain]` inside `<hub_runtime_context>` for orchestrator runs and into freshly composed session prompts for workers, while unpinned entries expose a compact count hint and load lazily on demand via `memory-search` and `memory-get` (available read-only even to read-only workers and subagents), while static orchestrator guidance and BLUF/SBAR reporting rules stay cached in the system prompt rather than repeating inside per-turn runtime context, alongside `Provider & models` (workspace default provider, model, `default_effort`, and `default_temperature` chosen from the Hub provider catalog, plus per-agent overrides or `Apply to all agents` with confirmation), `Workspace Spend Budget` card (`max_cost_usd` + `cost_window`), `Network Sandbox` card (`Deny` / regex `Allowlist` / `AllowAll` workspace default), `Environment & Secrets` card (`HubWorkspaceEnvCard` backed by Hub SQLite `vault_secrets` `kind = 'env'`), `Connectors` card (orchestrator-created channel manifests in `.meerai/connectors/*.yml`, trust, secret and config fields, test, delete), path, discovery, `.mcp.json` / hook / custom tools / connector trust, `.meerai/hub.yml` blueprint preview/export/import, `.meerai/board.json` layout persistence, MCP/subagent/tool/external-dir settings, lifecycle (`Start`, `Stop`), session/run cleanup (`Clean up idle sessions`, `Clear finished runs`), and Danger Zone (`Reset workspace`, `Delete workspace`) backed by `HubConfirmModal`. The topbar `Settings` modal carries `Connect providers` (connect API keys, base URLs, and ChatGPT OAuth in the isolated Hub vault, without model selection) and `Appearance` (shared browser color scheme) | `GET/POST /api/hub/workspaces/memories`, `POST /api/hub/workspaces/memories/{id}/pin`, `DELETE /api/hub/workspaces/memories/{id}`, `GET /api/hub/workspaces`, `POST /api/hub/workspaces/{start,stop,reset,cleanup,delete,models,budget,network,dirs}`, `GET /api/hub/workspaces/env`, `POST /api/hub/workspaces/env/{set,delete}`, `POST /api/hub/workspaces/connectors/{save,test,delete}`, `POST /api/hub/workspaces/instructions`, `POST /api/hub/workspaces/trust`, `GET/POST /api/hub/workspaces/board`, `GET /api/hub/workspaces/blueprint`, `POST /api/hub/workspaces/blueprint/export`, `GET /api/hub/providers`, `POST /api/hub/agents/{id}/update` |
| Flow Board | Lucid-style workspace org canvas showing **workers only** by default (the manager orchestrator and subordinate workers, with per-worker managed subagents collapsed by default and toggled on demand from the worker card CTA, and permissions/skills opened from the card's Setup CTA into the Worker Inspector) plus a live **Environment sticky note** (`note:workspace-env` metadata + inline Hub vault add/update; secrets never touch `.meerai/board.json`), arbitrary sticky notes & swimlane groups, directional `from → to` edges with message bubbles rendered on active or selected connections (keeping idle edges uncluttered), an accessible `Outline` tree (`O`) with roving tabindex and arrow keys, cost tint, `.meerai/hub.yml` blueprint export, collapsible `manager` / `workers` / `subagents` lanes persisted in the existing `collapsed_lanes` field of `.meerai/board.json`, a board status strip (running, blocked, open tasks, done tasks, spend), an explicit save indicator that reports pending, saved, and failed instead of silently debouncing, and a reactive **Worker Inspector** (`Ongoing`, `Plan`, `Done`, `Setup`) with live `active_tool`, `LoopState` checklist, durable tasks, inline message/steer/stop, permissions/skills summary, and one-click subagent capability toggles. Does not render runs, triggers, env vars, MCP servers, or dirs as graph nodes | Uses existing Hub mutation endpoints plus `GET /api/hub/activity`, `GET /api/hub/sessions/{id}/events` (`active_tool`, `loop_state`), `agent_activity` + throttled `session_updated` SSE events, `GET/POST /api/hub/workspaces/board`, `GET /api/hub/workspaces/blueprint`, `POST /api/hub/workspaces/blueprint/export`, and `POST /api/hub/triggers/{id}/update` |

### 4.8 Hub as an unconditional mode of `meerai web`

- `meerai-hub` is a pure-Rust engine (`HubEngine`, `HubRunner`, scheduler). It binds no socket, acquires no lock, and holds no static web assets.
- `meerai-engine` boots isolated `RuntimeProfile::Agent` (`meerai`) and `RuntimeProfile::Hub` (`meerai/hub`, `MEERAI_HUB_VAULT_PASSPHRASE`) runtimes with separate config dirs, data dirs, SQLite stores, vaults, `ProviderCatalog`s, and `SessionRegistry` instances.
- `meerai-web` enforces single-instance startup via `web.lock`, unconditionally mounts `/api/hub/*` alongside Agent routes on the same loopback port, and gates all non-webhook routes with `ServeAuth`. `POST /api/hub/hooks/{id}` bypasses `ServeAuth` and authenticates solely by the trigger's vault secret.
- `meerai-web/app` switches modes with the top-bar `Agent | Hub` `.mode-switcher` (`Alt+1` / `Alt+2`, synced to `/` and `/hub`), keeping Agent mode state intact across switches.
- There is no `meerai hub` command. The two top-level UI commands are multi-instance `meerai tui` (`meerai`) and single-instance `meerai web`. `meerai auth [--hub]` and `meerai config [--hub]` target either profile explicitly.
- `meerai-tui` has zero hub surface and zero `meerai-hub` dependency; Hub support in the TUI is deferred.

### 4.9 Business-role blueprints (composition without built-in bot SDKs)

All of the business and product roles below sit flat at Level 2 as `hub_agents` workers under a
business/product workspace's Level-1 orchestrator by combining `tool_profile`, keyed webhooks,
schedules, MCP servers, and `PolicyEngine` rules:

| Business Role | `tool_profile` & Tools | Triggers | `notify_manager` | Policy / Approval Guardrails |
| --- | --- | --- | --- | --- |
| **Facebook Page chatbot / Customer support** | `support`: read-only FAQ/knowledge lookup + `mcp__fb__*` / `mcp__support__*` only; no `code-shell`, `code-write_file`, or billing MCP | Keyed webhook (`thread_key = fb:<page>:<psid>`) via tunnel/relay | `on_exception` (wakes manager only on escalation, failure, or stalled thread) | Untrusted input screened; `allow` read/reply, `ask` refunds/account changes, `deny` shell/files |
| **Marketing agency (creatives, content, post, follow)** | `content`: workspace asset/copy read+write + image/media/social MCP (`mcp__meta__*`, `mcp__cms__*`) | Schedule (content calendar, metrics follow-up) + `hub-assign` | `always` | Drafts/assets `auto`; outbound `publish_*` or `schedule_post` set to `ask` until trusted |
| **Sales / Promotions (API/MCP, budget, participants)** | `content` + `mcp__promo__*` / `mcp__ads__*` / `mcp__crm__*` (tight `allowed_tools_json`) | Keyed webhook (`thread_key = lead:<id>`) + schedule (campaign ROI check) | `on_exception` (routine replies) / `always` (campaign tasks) | `hub_agents.max_cost_usd` for LLM spend; `ask` required on MCP tools that change ad spend, create discount codes, or issue refunds |
| **Product manager** | `readonly` or `content` (specs/docs only) + `mcp__linear__*` / `mcp__jira__*` | Schedule (triage/digest) + manual / `hub-assign` | `always` | Writes scoped to `docs/`; issue-tracker mutations gated by `ask`/`auto` per rule |
| **Developer** | `full` (`CodeTools`, `LspToolset`, `RepoMapToolset`) with `shared_lock` or `git_worktree` | `hub-assign` + webhook (CI failure) | `always` | Sandbox enforced (`ExecutionWorld`); `ask` for `SandboxEscape` or outside-workspace access |
| **Designer** | `content` + `mcp__figma__*` / asset generation MCP | `hub-assign` | `always` | Writes scoped to design/asset paths; external publish gated by `ask` |

### 4.10 Workspace directory layout, discovery, and optional `.meerai/hub.yml` blueprint

Running `meerai web` in a business/product directory (or registering one with Hub UI **New workspace**)
reuses `meerai`'s existing workspace conventions:

```text
my-business/
  AGENTS.md                         # Standing business rules, brand voice, constraints
  .mcp.json                         # Workspace MCP narrowing (tighten-only; SHA-256 trusted)
  .meerai/
    instructions.md                 # Extra workspace instructions (loaded after AGENTS.md)
    settings.yml                    # Tighten-only policy rules (ask/deny) and step/token caps
    hooks.json                      # Lifecycle hooks (runs only after explicit trust)
    hub.yml                         # (Optional) Declarative team blueprint (explicit sync only)
    tools/*.yml                     # Custom sandboxed workspace tools (SHA-256 trusted)
    connectors/*.yml                # (Optional) Per-workspace channel connector manifests (secrets in vault)
    agents/
      secretary.md                  # Level-1 orchestrator role prompt (mode: primary)
      fb-support.md                 # Level-2 support prompt + tighten-only permissions (mode: subagent)
      marketing.md                  # Level-2 marketing prompt (mode: subagent)
      sales.md                      # Level-2 sales/promo prompt (mode: subagent)
      developer.md                  # Level-2 developer prompt (mode: subagent)
    skills/
      fb-reply-sop/
        SKILL.md                    # Support playbook + escalation criteria
        templates.md                # Supporting reply templates (loaded via skill-load)
      promo-launch/
        SKILL.md                    # Promotion checklist and approval rules
  knowledge/                        # Workspace files: FAQs, pricing, brand guide, code
```

| Directory Surface | How the hub feeds it | Security Boundary |
| --- | --- | --- |
| `AGENTS.md` & `.meerai/instructions.md` | Automatically injected into every agent opened in that workspace (plus scoped `subdir/AGENTS.md`) | Read-only prompt text; grants no tools or permissions |
| `.meerai/agents/<role>.md` | Referenced by `hub_agents.agent_definition` (`.meerai` → `.agents` → `.claude` order, `definitions.rs:10-15`); supplies role instructions, `model`, `steps`, and tighten-only `permissions` | Cannot grant `allow` rules or switch providers (`:` in `model` ignored) |
| `.meerai/skills/<name>/SKILL.md` | Indexed in prompt (8 KiB cap); workers read SOPs and supporting files via read-only `skill-load` | Read-only; never executes scripts or widens policy |
| `$XDG_CONFIG_HOME/meerai/.mcp.json` + workspace `.mcp.json` | User-global `.mcp.json` defines MCP servers; workspace `.mcp.json` narrows enabled servers, `read_only`, and `tools.allow`; worker `tool_profile` + `allowed_tools_json` filters per role | Single MCP surface (`meerai-mcp/src/config.rs:10`); workspace `.mcp.json` is tighten-only and SHA-256 trusted; `"hub"` reserved in `RESERVED_SERVER_NAMES` (`:17-28`); `${VAR}` expands at connect time only |
| `.meerai/settings.yml` | Loaded per workspace to apply project `ask`/`deny` rules and clamp step/token caps | Never grants `allow`, never sets `approval_mode`, never touches `providers` or `sessions` |
| `.meerai/hooks.json` | Loaded per workspace when opening that workspace's sessions | Stays untrusted in unattended hub runs until explicitly trusted (`meerai hooks trust` or Hub UI) |
| `.meerai/hub.yml` (optional) | Declarative blueprint defining orchestrator, Level-2 workers (`agent_definition`, `tool_profile`, `allowed_tools`, tighten-only `permissions`, clamped `capabilities`, `notify_manager`, `workspace_isolation`), schedule triggers (optional `timezone`), and webhook placeholders (`id`, `auth_mode`) | **Never auto-applied on startup.** Applied only on explicit operator Hub UI **Import blueprint** (SHA-256 bound); imported agents default to `ask` (or `plan` for `readonly`), never `auto`; `capabilities` clamped to orchestrator ceilings; no MCP servers; no secrets |
| `.meerai/tools/*.yml` | Sandboxed custom workspace scripts (`custom-<id>`). Available to `full` workers when enabled, and to `support`/`content` workers only when SHA-256 trusted (`hub_trusted_tools`) AND explicitly listed in `capabilities.tools` (`allow`/`ask`) | Pre-existing tool definitions stay `needs_trust` until trusted; editing any `.yml` drops trust; `support`/`content` never receive `code-shell` |
| `.meerai/connectors/*.yml` | Per-workspace channel connector manifest (transport, secrets, inbound mapping, outbound template, panel rows) | Secrets live encrypted in `vault_secrets` (`kind = 'env'`); SHA-256 trusted (`hub_trusted_connectors`); inbound actions route only through existing `HubRunner` inbox/permission APIs; managed connector subprocesses prepend `.meerai/bin/` and `<hub_data_dir>/bin/` to `PATH` so curated `uv` connectors run without a global `uv` |
| `.meerai/bin/` & `.meerai/tmp/` | Workspace-local curated standalone binaries (`bun`, `uv`, `rg`, `just`) cached under `<data_dir>/meerai/hub/bin/`, plus writable scratch directory (`TMPDIR`, `TEMP`, `TMP`, `UV_CACHE_DIR`, `BUN_INSTALL_CACHE_DIR`) added to `.gitignore`. Shared plumbing lives in neutral `meerai-host::binaries` | Writable Hub agents get `.meerai/tmp/` and cache env vars; `readonly`/`plan` agents get only `PATH` (`.meerai/bin/` + `<hub_data_dir>/bin/`) and never create `.meerai/tmp/`. Installing a binary via `hub-request_binary` or `hub-request_permission(kind="binary")` is operator-only (`escalated`) and never widens agent profiles or capabilities; `hub-list_binaries` is read-only. Managed under **Workspace & Team → Safety & Integrations → Standalone Binaries (.meerai/bin/)** (`GET /api/hub/workspaces/binaries`, `POST /api/hub/workspaces/binaries/install`, `POST /api/hub/workspaces/binaries/remove`, mutations blocked `403` for worker sessions) |

## 5. Requirements

| # | Requirement | Class |
| --- | --- | --- |
| R1 | `meerai web` in hub mode starts with no session and stays alive with no client attached | NEED |
| R2 | An agent is a named row with canonical workspace, role, tool profile, instructions, provider, model, mode, budget, and state | NEED |
| R3 | Each agent owns one or more threads (`sessions` rows), optionally keyed by `external_thread_key` | NEED |
| R4 | A run has one origin: `manual`, `schedule`, `webhook`, or `chain` | NEED |
| R5 | A schedule trigger submits its stored `prompt` without a client attached, and never fires twice for one due time | NEED |
| R6 | A webhook trigger enqueues one run (routing by optional `thread_key`), screens input as untrusted, and cannot set model, mode, workspace, or permissions | NEED |
| R7 | Pending approvals and questions survive a client disconnect and a process restart via the session log | INSIST |
| R8 | A trigger can never raise a permission, an approval mode, a workspace outside its agent's workspace, or a budget | INSIST |
| R9 | The webhook secret is stored in the AEAD vault (`kind = 'webhook'`) and verified in constant time (`bearer` or `hmac_sha256`) | INSIST |
| R10 | The hub binds loopback (`127.0.0.1`) only | INSIST |
| R11 | Hub active-run concurrency and `RoutingCoordinator` stream concurrency are shared across all agents; parked runs release active-run slots and write locks | NEED |
| R12 | Per-agent spend is keyed by `usage_ledger.agent_id` in SQLite and enforced both before dispatch and mid-run; `RoutingCoordinator` holds no shared USD cap that `AcceptForSession` can clear | INSIST |
| R13 | Run history records origin, task, parent run, state, parked reason, last event timestamp, duration, cost, and error | NEED |
| R14 | A restart reconciles half-runs to `interrupted` instead of silently resuming an in-memory future | INSIST |
| R15 | A live transcript window is bounded in memory and older history loads paginated on demand | NEED |
| R16 | A worker outlives the delegation call and has its own thread(s) and `cmd_tx` | NEED |
| R17 | A non-implementer worker cannot create an agent, mutate triggers, spawn `subagent-run` unless capability-granted or `acp-run` unless `implementer` (`Full` + `acp-*`), leave its workspace, or message a sibling | INSIST |
| R18 | The standalone Hub UI (served by `meerai-hub`) displays all workspaces, opens each workspace's orchestrator chat, task board, and subordinate roster, and provides a cross-workspace inbox — with zero changes to `meerai-tui` or `meerai-web` | NEED |
| R19 | Flat 2-level org per business/product workspace: at most one active orchestrator per canonical workspace owning its Level-2 workers; no 3rd tier | NEED |
| R20 | The orchestrator can observe, follow, amend (`Steer`, `SetPermissionMode`, `SetBudget`), continue, rewind, and stop any worker in its workspace without awaiting it | NEED |
| R21 | Worker output enters orchestrator context bounded (`hub.report_max_chars`), and only when pulled via `hub-follow` | INSIST |
| R22 | Orchestrator agent creation, updates, and live amendments clamp workspace (to the orchestrator's workspace), tool profile, permissions, mode, and budget to orchestrator ceilings | INSIST |
| R23 | Worker lifecycle transitions and stalls wake only that worker's workspace orchestrator via coalesced, metadata-only `chain` runs (respecting `notify_manager` and `hub.max_chain_depth`). A wake-up reuses the orchestrator's most recently updated thread (keyed or not) and creates a thread only when none exists: one thread is one session | NEED |
| R24 | The orchestrator can create, update, pause, resume, remove, and schedule persistent subordinates (schedules only, no webhook tokens) and assign tasks to existing workers | NEED |
| R25 | Subordinate `question-ask` parks and routes manager-first with operator escalation; `ApprovalRequested` always routes exclusively to the operator inbox | INSIST |
| R26 | Hub sessions set `max_turn_secs = 0` (hub enforces active-only deadlines) and load hooks/definitions/MCP per agent workspace without trusting untrusted project files | INSIST |
| R27 | Long-running hub threads compact automatically when idle above `hub.idle_compact_watermark_pct` or `hub.compact_after_turns` (and on manual request), using the cache-aware non-destructive compaction path and role-appropriate focus | NEED |
| R28 | Orchestrator turns receive a fresh injected workspace `RuntimeContext` brief and use durable `hub_tasks` so repeated compactions never lose active orders, IDs, or roster state | NEED |
| R29 | `SessionRegistry` emits a terminal exit event on unexpected worker crash and exposes a lossless lifecycle channel separate from token deltas; a stall watchdog wakes the workspace orchestrator on silent stalls | INSIST |
| R30 | Interrupted, stopped, or failed runs support same-thread continuation (`hub-continue`) with a post-restart `hub_restarted` signal injected into the next manager run, read-only vs. write/external idempotency guards, and `CheckpointCreated`/`Rewind` rollback for partial edits | NEED |
| R31 | Workspace-writing workers serialize via directory-scoped write locks by default (disjoint `working_dirs` run concurrently; overlapping paths serialize) or isolate in opt-in `git_worktree`, while read-only and external-only workers run concurrently | INSIST |
| R32 | Hub agents support per-agent least-privilege `tool_profile`/`allowed_tools`/tighten-only `permissions_yaml`, `notify_manager` modes (`always \| on_exception \| never`), and multi-conversation `thread_key` webhook routing with untrusted-input screening | INSIST |
| R33 | Single-instance hub engine manages all workspaces (with lockfile and Hub UI **New workspace**), discovers existing workspace conventions automatically, and applies optional `.meerai/hub.yml` blueprints only on explicit operator trust/sync (SHA-256 bound, tighten-only, no secrets, no MCP duplication) | INSIST |
| R34 | Cross-workspace orchestrator messaging is deny-all by default and permitted only over operator-configured directed `hub_workspace_links` via `hub-message_orchestrator`, bounded, screened as untrusted input, depth-capped by `hub.max_chain_depth`, and with zero cross-workspace file/roster/worker access | INSIST |

Every requirement has a matching control or non-goal in §8.

## 6. Acceptance criteria

### Phase 1 — daemon, workspaces, and roster

**AC-1.1** Given no stored session or agent, when `meerai web` starts in hub mode, then the hub engine is
listening on `127.0.0.1`, `GET /api/hub/workspaces` returns `[]` with HTTP `200`, and neither
`meerai-tui` nor `meerai-web` is required or modified.
Failure: the process exits with a message that it needs a session, or depends on `meerai-web`/`meerai-tui`.

**AC-1.2** Given a workspace with one active agent and no client connected, when the operator posts
"Run now", then one `hub_runs` row moves `queued → running → done` and one session appears in
the agent's thread list.
Failure: the run stays `queued` with no error.

**AC-1.3** Given a live run, when the browser closes and reopens, then `GET /api/hub/runs` shows the
run in `running` and the transcript resumes at the same turn.
Failure: the run is missing from the list or shown as `failed`.

**AC-1.4** Given two registered workspaces A and B, each with its own orchestrator and workers,
when the operator opens the Hub UI, then `GET /api/hub/workspaces` lists both workspaces with
status counts and selecting workspace A opens orchestrator A's thread and workspace A's workers
only.
Failure: workspaces are collapsed into one flat roster or show another workspace's workers.

**AC-1.5** Given `meerai web` running on workspace A, when a second `meerai web` starts, then the
lockfile refuses cleanly; when Hub UI **New workspace** adds directory B, workspace B is registered into the
running hub; and an untrusted `.meerai/hub.yml` or `.mcp.json` in workspace B renders as
`needs trust` and is never auto-applied until explicitly trusted/imported.
Failure: two hub processes contend on `meerai.db`, or an untrusted blueprint/MCP file takes effect automatically.

### Phase 2 — durable supervision, crash/lag safety, and write locks

**AC-2.1** Given a run parked on an approval (`state = parked`, `parked_reason = approval`), when
the hub process is stopped and restarted, then the reconciler marks the run `interrupted`,
`GET /api/hub/inbox` lists the unresolved approval with `interrupted: true`, and approving it with
re-run records `ApprovalDecided` (and any `Session` grant) and enqueues a new `manual` run that
completes cleanly.
Failure: the approval is lost, the half-turn resumes silently without reconciliation, or approving
cannot continue the task.

**AC-2.2** Given an agent with `max_cost_usd = 1.00` and `1.05` already recorded in `usage_ledger`
for that `agent_id` (across any of its threads), when a new run is requested, then the run is
refused with a visible budget error and no `SubmitPrompt` is sent; and given a run that crosses
`max_cost_usd` mid-turn, then the hub cancels the turn on the `UsageUpdated` breach.
Failure: a refused run starts, or a live run exceeds `max_cost_usd` unchecked.

**AC-2.3** Given two agents with active runs and `hub.max_concurrent_runs = 1`, when both fire,
then at most one turn is `running` and the second stays `queued`; and when the first run parks on
an approval, the second run is allowed to start without waiting for the first approval.
Failure: two active turns run at once, or a parked approval starves the second agent.

**AC-2.4** Given a `hub_runs` row in `running` and no live session at startup, when the hub starts,
then the row becomes `interrupted` with an error and the thread's dangling calls are healed once on
next open.
Failure: the row stays `running`, or healing repeats on the next start.

**AC-2.5** Given an agent with `run_deadline_secs = 30`, when its run parks on an approval for 120 s
before the operator approves it, then the run resumes and completes without failing the turn clock.
Failure: `turn_deadline_exceeded` kills the run on the first step after approval.

**AC-2.6** Given a worker task that panics mid-turn or 4 workers streaming 10 000 `ItemDelta`
events, then the hub supervisor receives every terminal and approval event through the lossless
lifecycle channel without lag loss, marks a panicked run `failed`, releases its concurrency permits
and write lock, and wakes its workspace orchestrator.
Failure: a panicked run stays `running` forever, or `broadcast` lag drops `TurnCompleted` / `ApprovalRequested`.

**AC-2.7** Given two agents sharing `RoutingCoordinator`, when agent A hits a spend cap or resolves
an approval with `AcceptForSession`, then `RoutingCoordinator` has no shared USD cap wiped and
agent B's `max_cost_usd` enforcement stays intact.
Failure: one agent's `AcceptForSession` clears spend limits for other agents.

### Phase 3 — schedule

**AC-3.1** Given a schedule trigger `every 1m` with `prompt = "Check CI"`, when eleven minutes
pass with no client attached, then exactly ten runs exist for that trigger, each submitted with
`"Check CI"`.
Failure: eleven or nine runs, missing prompt text, or a duplicate `started_at_ms` claim.

**AC-3.2** Given a trigger due at time T, when the hub process is down at T and starts at T+300 s,
then the trigger fires once on startup and `next_fire_ms` advances past T+300 s.
Failure: it fires once per missed interval.

**AC-3.3** Given a disabled trigger or a paused agent, when its due time passes, then no run is
created and `next_fire_ms` still advances.
Failure: a paused agent accumulates a fire backlog.

**AC-3.4** Given a `git_worktree` agent with no thread yet, when its first schedule fires, then the
created thread's `cwd` is that agent's worktree, not the shared workspace.

**AC-3.5** Given a persisted `queued` schedule run, when the Hub restarts, then the run is adopted and
dispatched instead of being marked `interrupted`, and the trigger is not advanced a second time.

### Phase 4 — webhook and multi-conversation channels

**AC-4.1** Given a valid token, when `POST /api/hub/hooks/{id}` arrives with a prompt, then one run
with origin `webhook` is created and the response is `202` with the run id.
Failure: the response blocks until the turn finishes.

**AC-4.2** Given an invalid or revoked token, then the response is `401`, the failure is logged
without the token, and no run is created.
Failure: the token appears in any log line, or the token appears in `meerai auth list`.

**AC-4.3** Given a body that sets `model`, `mode`, `workspace`, or `permissions`, when it is posted
with a valid token, then those fields are ignored and only the prompt is used.
Failure: any of them takes effect.

**AC-4.4** Given a support/Facebook worker with `tool_profile = support` and
`notify_manager = on_exception`, when webhooks arrive for `thread_key = "fb:user-1"` and
`thread_key = "fb:user-2"`, then each routes to its own isolated `sessions` row concurrently,
untrusted payloads are screened and blocked from shell/file-write tools, and routine replies do not
spam orchestrator `chain` wake-ups.
Failure: conversations mix across users, untrusted input triggers shell/write tools, or every customer message wakes the manager.

### Phase 5 — manager (orchestrator), workers, compaction, and recovery

**AC-5.1a** Given a session with 50 000 stored entries, when it is opened and kept live in
`meerai-hub`, then `SessionRecord.entries` stays within `hub.live_window_entries` and older pages
load on demand via `GET /api/hub/sessions/{id}/events?before_seq=...`.
Failure: resident memory grows without bound or older history is unreachable.

**AC-5.1b** Given an orchestrator thread whose uncompacted turns reach `hub.compact_after_turns`
(or whose context exceeds `hub.idle_compact_watermark_pct`) after a run finishes, when the thread
becomes idle, then the hub triggers `AgentCommand::Compact` with orchestrator focus, appends a
`CompactionSummary` without deleting prior `session_events`, shrinks `derive_messages` prompt
tokens on the next turn, and skips auto-compaction when the agent is paused or over budget.
Failure: long threads never compact between runs, prior events are deleted, or compaction spends
past `max_cost_usd`.

**AC-5.2** Given a run that finishes while no client is connected, when a client connects to the Hub
UI, then the run appears as `done` with its cost, and one notification is offered if notifications
are enabled.
Failure: the completion is invisible.

**AC-5.3** Given the orchestrator, when it calls `hub-assign` (targeting either an existing
subordinate or a new one), then `hub-assign` returns an `agent_id` and a `run_id` within the same
turn and the worker's run continues after that turn ends.
Failure: the tool call blocks until the worker's run finishes, or cannot target an existing worker.

**AC-5.4** Given a worker mid-run, when the orchestrator calls `hub-amend` to steer it, change its
`approval_mode` (including into or out of `plan`), or update its budget (`AgentCommand::SetBudget`),
then the change is applied at the worker's next step boundary, tool definitions reflect `plan` mode
immediately on that step, and a runtime notice is visible in the worker's transcript. A run that is
still `queued` is rejected with a conflict, and the worker's roster record keeps its stored mode and
budget.
Failure: the change only applies after the worker's turn ends, or `plan` tools stay stale mid-turn,
or a queued run's amendment reaches the session's active run.

**AC-5.5** Given a worker with a 200 000-character final message, when the orchestrator calls
`hub-follow`, then the orchestrator receives at most `hub.report_max_chars` characters plus a thread
reference, and the full text remains readable in the worker's thread.
Failure: the full text enters the orchestrator's context.

**AC-5.6** Given an orchestrator in `ask` mode with `max_cost_usd = 5.00` and 4.50 already spent,
when it creates or assigns a worker requesting `mode: auto`, `max_cost_usd: 50.00`, or a workspace
outside the orchestrator's own workspace, then the out-of-bounds workspace is rejected (`403`) and
the created worker is clamped to `ask` mode with at most `0.50` of remaining budget.
Failure: any requested ceiling breach or cross-workspace target is honored.

**AC-5.7** Given two workers in workspace A with `notify_manager = always` that complete or fail
while workspace A's orchestrator is idle or busy, when their runs settle, then the hub enqueues one
coalesced `chain` wake-up run on workspace A's orchestrator containing compact metadata only, and
that orchestrator posts a concise summary report in its own thread.
Failure: worker completion never wakes the orchestrator, pushes full worker text, wakes another
workspace's orchestrator, or loops past `hub.max_chain_depth`.

**AC-5.8** Given a worker that calls `question-ask`, when the question emits, then the worker parks
with `parked_reason = question`, wakes its workspace orchestrator via `chain`, and resumes when the
orchestrator answers via `hub-answer_question` or waits for the operator when escalated via
`hub-escalate_question`; meanwhile any `ApprovalRequested` routes strictly to the operator inbox.
Failure: the orchestrator can approve a tool call, or a worker question hangs unseen forever.

**AC-5.9** Given the orchestrator, when it calls `hub-agent_create`, `hub-agent_update`, and
`hub-trigger_set`, then it can configure persistent subordinates and their cron/interval schedules
within its own workspace and budget ceilings, and cannot observe or mutate another workspace's
agents or create/read webhook tokens.
Failure: the orchestrator issues a webhook token or reaches outside its workspace.

**AC-5.10** Given an orchestrator thread compacted three times across multi-day operations, when the
next turn starts, then the injected `RuntimeContext` brief and `hub_tasks` still provide every
active order, worker ID, run status, and schedule accurately.
Failure: repeated compaction causes the manager to lose track of delegated workers or orders.

**AC-5.11** Given a worker silent past `hub.stall_warn_secs`, or a hub restart leaving `interrupted`
runs in workspace A, then workspace A's orchestrator receives a `stalled` `chain` wake-up, and the
next orchestrator run after a restart injects the pending `hub_restarted` signal in its
`RuntimeContext` brief; `hub-continue` resumes an interrupted read-only exploration run on the same
thread reusing prior findings, while interrupted write/external runs require inspection (and support
`hub-rewind`) before replay.
Failure: stalled workers run silently until killed, restart leaves work abandoned, or interrupted
write/external mutations auto-replay blindly.

### Phase 6 — worker and workspace isolation

**AC-6.1** Given a worker agent, when a request tries to create or mutate a roster entry or trigger
from that worker's session, then the hub refuses with `403` and no row changes.
Failure: a worker mutates the roster or schedules.

**AC-6.2** Given a worker agent without explicit capability grants (`acp-*` for `implementer` on `Full`, or granted `subagents`), when its tool list is built, then `hub-*`, `subagent-run`,
`acp-run`, and `workspace-cd` are absent and calling any of them fails as an unknown tool.
Failure: an ungranted worker receives delegation, hub-management, or workspace-switching tools.

**AC-6.3** Given an active orchestrator in workspace A, when a second agent is created or promoted as
an active orchestrator in workspace A, then SQLite and the hub refuse while the first is active and
allow it after the first is paused; meanwhile creating an active orchestrator in workspace B
succeeds, and orchestrator A is refused (`403`) if it tries to observe, assign, amend, or stop
workers in workspace B.
Failure: two orchestrators are active in the same workspace, or one workspace orchestrator reaches
across into another workspace.

**AC-6.4** Given two workers on the same task, when one worker finishes or reports, then no message
reaches the other worker directly and only the orchestrator decides what to forward via `hub-amend`
or `hub-assign`.
Failure: a worker-to-worker message path exists.

**AC-6.5** Given an unattended worker in a workspace containing untrusted `.meerai/hooks.json` or
`.mcp.json`, when the worker runs, then project hooks and project MCP servers remain untrusted and
never run.
Failure: an unattended hub run auto-trusts project hooks or MCP servers.

**AC-6.6** Given two `shared_lock` write workers and one `readonly` explorer in workspace A, when
all three are triggered at once, then at most one write worker runs while the explorer runs
concurrently; and given a `support` worker receiving a prompt-injected webhook payload, it cannot
call `code-shell`, `code-write_file`, or unapproved MCP tools.
Failure: concurrent writers clobber files in the same workspace, or a prompt-injected webhook invokes forbidden tools.

**AC-6.7** Given workspaces A and B with no link in `hub_workspace_links`, when orchestrator A
calls `hub-message_orchestrator("B", ...)`, then the hub refuses (`403`); when an operator enables
`A -> B`, the message delivers a bounded, screened `chain` prompt to orchestrator B without
granting orchestrator A access to B's files, roster, or workers, and ping-pong loops stop at
`hub.max_chain_depth`; workers calling `hub-message_orchestrator` fail as unknown tool / `403`.
Failure: unlinked workspaces message each other, messaging leaks target workspace authority, or
orchestrator ping-pong loops indefinitely.

## 7. Impact

| Area | Answer |
| --- | --- |
| Tenancy / authorization | None. Single local operator, loopback only, one credential (public webhooks arrive via operator-managed tunnel/relay). |
| Entitlements | None. There is no billing and no resource-limited object beyond the local spend cap. |
| Offline / local-first | Stays local. The hub needs no network except the provider/MCP calls it already makes. |
| Data lifecycle | Five new tables (`hub_agents`, `hub_triggers`, `hub_tasks`, `hub_runs`, `hub_workspace_links`) and two new columns on `sessions` (`agent_id`, `external_thread_key`), plus indexes in schema v3. Deleting an agent deletes its triggers, threads, runs, and ledger rows in one transaction. Deleting a thread alone is refused while the agent exists. Compaction shadows old events without deleting them. |
| Contracts | `SessionEvent` and `AgentEvent` are unchanged. `AgentCommand` adds `SetBudget`. `vault_secrets` adds `kind = 'webhook'`. Hub wire DTOs live inside `meerai-hub` (not `meerai-web-protocol`). |
| Crate boundaries | `meerai-hub` is the hub engine, mounted by `meerai-web` through the `web` feature on `meerai-cli`. It depends on `meerai-store`, `meerai-session`, `meerai-agents`, `meerai-policy`, `meerai-providers`, `meerai-mcp`, and `meerai-host`. `meerai-web` depends on `meerai-hub`; `meerai-tui` and `meerai-commands` do not. |
| Surfaces | New crate `meerai-hub` (engine, scheduler, dispatcher, manager toolset, workspace links, stall watchdog, idle compaction driver); `meerai-web` (mounts `/api/hub/*`, Hub UI); `meerai-cli` (per-workspace loading, stripped/profile-scoped worker builder); `meerai-mcp` (reserve `"hub"` in `RESERVED_SERVER_NAMES`); `meerai-store` (hub/task/link repos, `UsageRepo::cost_by_agent_since`); `meerai-session` (unresolved approval/question query, uncompacted-turn count helper); `meerai-agents` (dynamic `plan_mode` refresh in `turn.rs`, `AgentCommand::SetBudget`, `AgentHarness.agent_id`, `max_turn_secs = 0` support); `meerai-host` (lossless lifecycle channel, `WorkerExited` on pump close, bounded live entry window). |
| Localization | None in the codebase; nothing new is user-visible prose outside docs. |
| Failure states | Missing provider key: run fails with config error. Budget exhausted: run refused before submit or cancelled mid-run on `UsageUpdated` (idle auto-compaction skipped). Provider outage: existing retry and circuit breaker apply. Worker panic/exit: `WorkerExited` marks `failed` and wakes orchestrator. Process death: reconciler marks `interrupted` and records a pending `hub_restarted` signal for the next orchestrator run. Disk full: fails at log append. |
| Observability | `hub_runs` and `hub_tasks` are the durable record: origin, task, parent run, state, parked reason, `last_event_at_ms`, duration, cost, and error survive restart. |
| Rollout | Behind a dedicated `hub` feature on `meerai-cli` (independent of `tui` and `web`). No flag gates it beyond the subcommand; on-disk schema v3 migrates forward only, and nothing downgrades. |
| Support | The Hub UI shows the workspace overview, task board, run list with live telemetry and error text, `Continue` / `Rewind` recovery controls, compaction markers, and global inbox with `interrupted` / `stale` flags. |

### D11 — Audit log, run retention, and the MCP endpoint.

Three operational surfaces sit beside the supervisor loop. Each one narrows authority; none widens it.

**Audit log (`hub_audit`, schema v15).** An append-only table records who did what, where, and with
what outcome. Columns are `id`, `at_ms`, `workspace`, `actor_kind` (`operator | orchestrator | worker
| scheduler | webhook | system`), `actor_id`, `action`, `target_kind`, `target_id`, `outcome`
(`allowed | denied | failed`), `detail`, and `source_ip`. Actions are dotted names such as
`run.start`, `approval.decide`, `agent.create`, `trigger.token`, `webhook.ingest`, `workspace.trust`,
and `mcp.tool_call`. `crates/meerai-hub/src/audit.rs` holds the action constants and the
`AuditEvent` builder; `HubRunner::record_audit` writes one row and never fails the caller. Refusals
are recorded as `denied`, so a probe leaves a trace. Secrets never enter `detail`: webhook tokens
appear only as `rotated` or `revoked`, and `detail` is truncated to 2 000 characters. Read it at
`GET /api/hub/audit` with `workspace`, `action`, `actor_kind`, `outcome`, `since_ms`, `until_ms`, and
`limit` filters.

**Run retention and run search.** `hub_runs` is the durable run record and it used to grow without
bound. `HubRunQuery` adds `state`, `origin`, `since_ms`, `until_ms`, `include_dismissed`, `limit`,
and `offset` to the existing workspace and agent filters. `GET /api/hub/runs` uses it, and
`GET /api/hub/runs/summary` returns totals by state, by origin, and by agent with cost.
`prune_finished_runs_before` deletes only terminal rows (`done`, `failed`, `cancelled`,
`interrupted`) older than the cutoff, together with their `hub_webhook_dedup` rows. The scheduler
runs it every six hours under `run_retention_days` (default `0`, which disables pruning; set a
positive day count to enable it). The session log is
never touched: pruning removes the projection, not the history.

**MCP endpoint (`POST /mcp`).** `crates/meerai-hub/src/mcp_server.rs` implements MCP `2026-07-28`
Streamable HTTP JSON-RPC (`server/discover`, `tools/list`, `tools/call`) with legacy fallback
(`initialize`, `ping` for `2025-11-25` and `2025-06-18`) over the same listener, so an external agent
can read hub state. `GET /mcp` and `DELETE /mcp` return `405 Method Not Allowed` with `Allow: POST`.
Six tools exist: `hub_list_workspaces`, `hub_list_agents`, `hub_list_runs`, `hub_run_summary`,
`hub_list_audit` (annotated `readOnlyHint: true`), and `hub_run_agent` (`readOnlyHint: false`). The
endpoint validates `Accept` (`application/json`), `Content-Type: application/json`, and
`MCP-Protocol-Version` / `Mcp-Method` / `Mcp-Name` headers against the JSON-RPC payload (`400` with
`-32020` on mismatch, `-32022` on unsupported protocol versions), and returns `202 Accepted` for
notifications. The endpoint is **disabled by default** (`mcp_server_enabled: false`); when disabled
it answers `404`. When enabled it sits behind the same operator auth and `Host` checks as every
other route, because it is dispatched after `authenticate_operator`. It validates `Origin` when
present (`403` on disallowed or duplicate `Origin`) and allows absent `Origin` for
machine-to-machine MCP clients. It grants no new authority: `hub_run_agent` goes through
`run_manual_with_attachments`, so `PolicyEngine`, spend caps, and approvals apply unchanged, and every
tool call writes an audit row.

## 8. Non-goals

| Non-goal | Why |
| --- | --- |
| Remote or multi-user hosting, TLS, per-user identity | Q1. Loopback and one credential (operator-managed tunnel/relay for public webhooks). |
| An actor framework, a supervisor tree, or a second event bus | D5. `tokio` tasks over `SessionRegistry` already carry the load. |
| Platform-specific bot SDKs compiled into `meerai-hub` (Facebook, Slack, Discord, Shopify) | Q10. External channels connect through generic keyed webhooks + MCP servers + per-agent policies. |
| Hub panels, routes, or commands inside `meerai-tui` | D9 (revised). The hub runs as `meerai-hub`'s engine mounted by `meerai-web` under `/api/hub/`; `meerai-tui` keeps no hub code and no `meerai-hub` dependency. A hub surface in the TUI is explicitly deferred. |
| Auto-approving a tool call in the hub or by the orchestrator | Q2, Q5. A second authorization path beside `PolicyEngine` is forbidden. |
| Webhook token creation or reading by the orchestrator | Operator-only secret management in the Hub UI / vault. |
| Destructive history pruning during compaction | Q7. Compaction shadows old events via `CompactionSummary` and never deletes `session_events`. |
| Blind automatic replay of interrupted write, execute, or external turns | Q8. Read-only exploration may auto-continue; side-effect turns require inspection/rewind first. |
| A second turn loop, or a long-lived single turn per agent | Bounds stay: `run_deadline_secs` per active run (hub-enforced), `MAX_LOOP_TURNS` for the skill loop. The hub wakes runs; it does not stretch one indefinitely. |
| A trigger that changes model, mode, workspace, or permissions | D6, R8. |
| A `hub_threads` table | D8. A thread is a `sessions` row. |
| A new scheduler dependency in phase 3 | D7. Revisit only if the parser outgrows one module. |
| A hub-agent market, a template gallery, or shared pack distribution | Out of scope for every phase here. |
| Replacing `subagent-run` | Q3. It stays for interactive in-turn work; `hub-assign` is the asynchronous roster path. |
| Resuming a half-run turn silently after a crash | R14. Reconcile to `interrupted`, heal, and continue/re-run explicitly. |
| A worker that creates another agent, spawns `subagent-run`/`acp-run`, or switches workspaces | Q3, R17. Flat 2-level org: one orchestrator per workspace owns its workers; workers stay scoped. |
| A 3-level meta-orchestrator hierarchy (`meta-orchestrator -> workspace orchestrator -> worker`) | Q3. Each business/product workspace is a flat 2-level org (`orchestrator -> worker`). |
| Direct worker-to-worker messaging | Q3, §4.6. Cross-worker messages route through the workspace orchestrator. |
| Auto-trusting or auto-importing `.meerai/hub.yml` or `.meerai/hooks.json` on hub startup | D10, R33. Project blueprints and hooks require explicit operator trust. Workspace MCP (`.meerai/mcp.json` / `.mcp.json`) is auto-trusted for Hub workspaces, and MCP credentials/OAuth tokens live encrypted in SQLite `vault_secrets` (`kind = 'mcp'`). |
| A pushed full worker report | R21. Reports are pulled via `hub-follow` and capped; full text stays in the worker's thread. |
| Cross-workspace file, roster, trigger, or worker control — or unlinked cross-workspace messaging | R19, Q6, R34. Enforced by SQLite partial unique index, `403` workspace gate, and deny-by-default `hub_workspace_links` (allowing only explicit `hub-message_orchestrator` links). |
| An MCP endpoint that is on by default, or that grants authority beyond the operator's own | D11. `mcp_server_enabled` defaults to `false`, the route sits behind operator auth, and `hub_run_agent` reuses `run_manual_with_attachments` so `PolicyEngine`, spend caps, and approvals still apply. |
| Pruning `session_events`, or pruning a non-terminal `hub_runs` row | D11. Retention deletes only terminal run projections; the session log stays authoritative. |
| An audit row that carries a secret | D11. `detail` is truncated and webhook tokens are recorded only as `rotated` or `revoked`. |

## 9. Phases

Each phase is independently shippable and verifiable. Verify order is `fmt → clippy → test`.

| Phase | Content | Status / Ships |
| --- | --- | --- |
| 0 | `docs/hub.md`; standalone `meerai-hub` boundary and non-goal reading recorded in `architecture.md` §4.2, `harness-spec.md` §3, `browser-ui.md`, `AGENTS.md`, and `.agents/repo/profile.md` §11 | **Done** (design specification; no code) |
| 1 | `meerai-hub` engine (no socket; mounted by `meerai-web`), schema v3, single-instance lockfile, `hub` feature, workspace directory discovery & trust badges, empty-registry start, all-workspaces list, per-workspace orchestrator setup, manual run, thread view | **Done** — A single-instance hub with workspace-first UI that runs an agent by hand and survives a disconnect |
| 2 | Reconciler, `hub_runs`, lossless lifecycle channel + `WorkerExited` crash detection, approvals & questions inbox (with interrupted re-run), `usage_ledger.agent_id` + mid-run spend cap (and `RoutingCoordinator` cap isolation), hub active-run semaphore + per-workspace write lock, `max_turn_secs = 0` + hub active-time deadline timer, bounded live transcript window + paginated replay | **Done** — Unattended runs that survive disconnects, never drop events, and never clobber files |
| 3 | Cron and interval triggers with `prompt` and `BEGIN IMMEDIATE` claim-on-tick | **Done** — Time-driven work |
| 4 | Webhook ingress with AEAD vault token (`kind = 'webhook'`), constant-time `bearer`/`hmac_sha256` check, keyed `thread_key` multi-conversation routing, and untrusted-input screening | **Done** — Event-driven and multi-customer channel work |
| 5 | Role column, `hub_tasks` durable order board, injected workspace `RuntimeContext` brief, orchestrator manager toolset (`hub-agent_*`, `hub-trigger_set/remove`, `hub-task_*`, `hub-assign`, `hub-observe`, `hub-follow`, `hub-amend`, `hub-continue`, `hub-rewind`, `hub-answer_question`, `hub-escalate_question`, `hub-stop`, `hub-run_remove`, `hub-message_orchestrator`), `hub_workspace_links`, explicit-trust `.meerai/hub.yml` sync (`hub sync`), `notify_manager` modes (`always \| on_exception \| never`), coalesced `chain` wake-ups, stall watchdog, `hub_restarted` wake-up, manager-first question routing, dynamic `plan_mode` refresh + `AgentCommand::SetBudget`, automatic idle/turn-count compaction + manual compact, proactive reporting, notifications | **Done** — Each business/product workspace is run by one flat 2-level manager that tracks orders, recovers failures, and compacts long histories |
| 6 | Full worker isolation: roster/trigger refusal for worker sessions (`403`), `hub-*` gated by role, reserve `"hub"` in `meerai-mcp` `RESERVED_SERVER_NAMES`, stripped/profile-scoped worker builder (`tool_profile`, `allowed_tools_json`, tighten-only `permissions_yaml`, omitting `workspace-cd` and gating `subagent-run`/`acp-run` by capability & `Full` profile), optional `git_worktree` isolation, partial unique index for one active orchestrator per workspace, deny-by-default `hub_workspace_links`, cross-workspace `403` isolation, per-workspace untrusted-project enforcement | **Done** — Least-privilege workers for both code and external business roles with zero scope escape |
| A | Autonomous kernel ([hub-autonomy-skeleton.md](hub-autonomy-skeleton.md)): schema v8 durable `hub_escalated_questions` / `hub_webhook_dedup`, rolling `daily \| monthly \| lifetime` spend caps on agents & workspaces, IANA timezone cron triggers, blueprint `capabilities` clamping, SHA-256 trusted `.meerai/tools/*.yml` gating for `support`/`content`, and generic channel connectors ([hub-connectors.md](hub-connectors.md)) | **Done** — Unattended Hub runs survive restarts, enforce rolling budgets, and page/receive operator approvals & replies through a connector |
| B | Durable manager signals and dispatch hold (schema v16): `hub_signals` records every manager wake-up before delivery, `hub_workspaces.dispatch_held` holds queued, scheduled, and webhook work across restarts, `hub_tasks.active_run_id` clears when a run settles, `hub.progress_check_secs` emits a `progress_check` wake-up, `create_agent` enforces `hub.max_workers`, and `hub_webhook_dedup` is dropped | **Done** — A paused, held, or over-budget manager never loses a worker transition, and pausing an agent holds its queued work instead of failing it |

Phase 3 before 5 is deliberate: a manager that cannot be woken on a schedule cannot run 24/7, and
a schedule that fires into an unobservable process is worse than no schedule at all.

## 10. Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Is one default thread per agent enough for non-webhook workers, or do recurring workers benefit from per-run or per-topic thread rotation? Phase 1 assumes one default thread per agent plus `external_thread_key` threads for keyed webhooks. | Usage after phase 1 |
| 2 | Does a parked run hold its agent's next scheduled fire, or does the trigger skip while parked? Skipping risks missed work; queuing risks stacking runs behind one unanswered prompt. | Phase 3 observation |
| 3 | Should the hub own one credential per provider for all agents, or should agents support per-agent provider credentials? Today one vault holds one key per provider. | A user request for per-agent billing |
| 4 | How long is run history kept? Nothing prunes `hub_runs` yet. | Phase 5, once volume is known |
| 5 | Does a webhook need a per-trigger JSON payload field-extraction mapping (to extract `thread_key` and `prompt` directly from third-party webhook bodies like Meta/Shopify without an external relay reformatting)? Phase 4 assumes an optional relay or normalized `{ prompt, thread_key }` body. | Phase 4 review |
| 6 | What `hub.compact_after_turns` and `hub.idle_compact_watermark_pct` defaults balance summary cost vs. prompt-cache reuse best over multi-day orchestrator runs? Phase 5 starts with `24` turns and `60%`. | Phase 5 measurement |

## 11. Invariants

1. **The hub is a supervisor, not a runtime.** It sends `AgentCommand` and reads lifecycle events.
   It never runs a tool, opens a file, or holds a model client of its own.
2. **One writer per fact.** Pending approvals and questions are projected from the log, not stored
   twice. A thread is a `sessions` row, not a second table. Cost is read from `usage_ledger` via
   `agent_id`.
3. **A trigger is a prompt (plus optional `thread_key`), nothing more.** Any field that widens
   authority is dropped at the hub boundary before `PolicyEngine` is consulted; external payloads are
   screened via `screen_untrusted_text`.
4. **Claims happen inside a transaction.** A due schedule trigger is advanced and claimed in one
   `BEGIN IMMEDIATE` transaction, or a late tick double-fires.
5. **A restart is not a silent resume.** Startup reconciles to `interrupted`, heals through the
   existing idempotent helper, and records a pending `hub_restarted` signal for the workspace
   orchestrator; the next orchestrator run injects it. Post-restart approvals resolve via explicit
   continuation re-run. Never call `Session::open` from a read path.
6. **No second approval path.** `ApprovalRequested` is answered only by the operator through
   `SessionRegistry::decide_approval`. Never auto-approve in the hub or via the orchestrator.
7. **Manager-first questions, operator escalation.** Worker `QuestionAsked` parks and wakes the
   orchestrator, which may answer or escalate to the operator inbox (`SessionRegistry::answer_question`).
8. **Hub owns active-run deadlines and turn concurrency.** Hub sessions set `max_turn_secs = 0` so
   parked runs do not trip the turn clock; the hub semaphore releases slots and write locks while
   parked and enforces `run_deadline_secs` against active time only.
9. **Concurrency and spend are enforced durably.** One `RoutingCoordinator` for HTTP streams (with
   shared USD cap unset so `AcceptForSession` cannot clear caps), one hub active-run semaphore,
   per-workspace write locks, and `usage_ledger.agent_id` checked before dispatch and mid-run.
10. **Loopback only.** No non-loopback bind option, no TLS, no reverse-proxy assumption inside
    `meerai-hub` (public webhooks enter via operator-managed tunnel/relay).
11. **Standalone crate boundary.** `meerai-hub` lives in its own crate with its own loopback server
    and workspace-first UI, mounted by `meerai-web` in hub mode. `meerai-tui` and
    `meerai-web-protocol` carry zero hub code or dependencies, except that
    `meerai-web` mounts the hub engine when a hub engine is configured.
12. **Flat 2-level org per business/product workspace; opt-in allowlisted messaging only.**
    Enforced by SQLite partial unique index and strict workspace scoping (cross-workspace
    file/roster/worker reads and mutations refused `403`). Cross-workspace orchestrator messaging
    is deny-all by default and permitted only across operator-configured directed
    `hub_workspace_links` (`hub-message_orchestrator`, bounded, screened, depth-capped). Every
    worker is isolated from `hub-*`, `subagent-run`, `acp-run`, `workspace-cd`, and sibling
    messaging, and restricted by its `tool_profile`, `allowed_tools_json`, and tighten-only
    `permissions_yaml`.
13. **Delegation never awaits and never widens.** `hub-assign` returns immediately, and every
    created/amended worker setting clamps to the orchestrator's workspace, tool/policy ceiling,
    mode, and remaining budget.
14. **Lossless lifecycle feed, crash detection, and bounded wake-ups.** `SessionRegistry` emits
    `WorkerExited` on unexpected worker exit and delivers lifecycle events on a lossless channel
    separate from `ItemDelta` streaming. Wake-ups (`chain`) and stalls respect `notify_manager`
    modes and `hub.max_chain_depth`, and `hub-follow` caps pulled reports at `hub.report_max_chars`.
15. **Live amend reuses `drain_inbox`.** `Steer`, `SetPermissionMode` (with dynamic `plan_mode`
    tool refresh per step), and `AgentCommand::SetBudget` go through `drain_inbox` at a step
    boundary with a visible transcript notice, adding no branch to `turn.rs` loop control.
16. **Long history compacts non-destructively while live state stays outside prose.** Hub threads
    compact automatically at `hub.idle_compact_watermark_pct` or `hub.compact_after_turns` (and on
    manual request) via `AgentCommand::Compact` using the cache-aware same-model summarizer,
    shadowing old turns with `CompactionSummary` without deleting `session_events`, while
    `hub_tasks` and the per-turn injected `RuntimeContext` brief preserve active operational state.
17. **Side-effect-safe recovery and write isolation.** Read-only exploration turns may continue on
    the same thread via `hub-continue`; interrupted write/execute/external turns require inspection
    (and support `hub-rewind`) before replay. Workspace writers serialize under `shared_lock` by
    default or isolate via `git_worktree`.
18. **Single daemon, workspace-scoped discovery & trust.** One hub engine serves all workspaces
    (guarded by a lockfile). Directory blueprints (`.meerai/hub.yml`) and `.meerai/hooks.json` require
    explicit operator trust. Workspace MCP servers live in `<workspace>/.meerai/mcp.json` (plus root
    `.mcp.json`) and store OAuth/Bearer/Env secrets encrypted in SQLite `vault_secrets`; explicit
    Hub workspace creation (`create_workspace`) and Hub Settings MCP mutations auto-trust workspace
    MCP, whereas pre-existing `.mcp.json` files on registered repositories (`register_workspace`) stay
    `NeedsTrust` until the operator clicks **Trust workspace MCP**. Custom workspace tools live in
    `<workspace>/.meerai/tools/*.yml` and execute inside the OS sandbox via `ExecutionWorld` as
    `PermissionAction::Shell` / `EffectClass::Execute` (or `External` for network tools), disabled
    in `plan` and `readonly` modes. Custom subagents live in `<workspace>/.meerai/agents/*.md`, and
    workspace tool/subagent disables live in `<workspace>/.meerai/settings.yml`. External working
    directories exist strictly for worker work, data storage, and reusable/removable temp scripts
    and are never scanned for discovery.
19. **Durable signals and dispatch hold.** Every manager wake-up is recorded in `hub_signals`
    before delivery and marked delivered only when a chain run carries it. A paused, held, or
    over-budget orchestrator leaves signals pending; the injected `RuntimeContext` brief lists
    them. `hub_workspaces.dispatch_held` holds queued, scheduled, and webhook work across
    restarts; pausing an agent holds its queued runs instead of failing them. A settled run
    clears `hub_tasks.active_run_id` and leaves the task status for manager review.
20. **Role separation & fixed orchestrator mode.** Hub Orchestrators always run in `auto` approval
    mode (`ApprovalMode::Auto`, non-editable in UI and normalized across create/update/import/amend/startup),
    and support an optional **Delegate only** preset (`allowed_tools` restricted to read-only
    inspection plus `hub-*` coordination tools, also configurable via `orchestrator.delegate_only` in
    `.meerai/hub.yml`, keeping `tool_profile: full` so Worker ceilings stay intact while skipping
    write locks and `subagent-run` so the Orchestrator runs concurrently with active writers).
    Workers support per-agent approval modes, tool profiles, isolation, notify-manager rules, and
    workspace-only capability pickers.

### Hub Desktop Actions & Worker-Centric UX

- **Explicit thread creation & orchestrator recovery:** `POST /api/hub/agents/{id}/threads` creates a new durable session immediately for an active orchestrator or worker (returning `409 Conflict` if paused or terminated). `POST /api/hub/workspaces/orchestrator/ensure` returns the active workspace orchestrator, resumes it if paused, or creates one if absent. `WorkspaceOverviewDto` includes the workspace's configured `name`.
- **On-demand worker spawning & role prompts:** `POST /api/hub/workers/spawn` spawns an ephemeral worker for a given `worker_type` so operators can chat with or configure helpers directly. `POST /api/hub/worker-types/prompt` writes (or resets when blank) the workspace prompt override for `"orchestrator"`, built-in templates (`.meerai/prompts/workers/<id>.md`), or custom roles (`.meerai/agents/<id>.md`). Both routes are blocked for worker callers by `check_worker_session_guard` (`403 Forbidden`).
- **Session metadata & scoped summarize-delete:** `GET /api/hub/sessions/{id}/events` includes `approval_mode`, `effort`, and `temperature` for live and stored sessions. `POST /api/hub/sessions/{id}/summarize-delete` accepts an optional `scope` (`"workspace"` for Hub Brain or `"worker_type:<id>"` for role memory) and defaults to the worker's role scope or Hub Brain for orchestrators.
- **Desktop Hub UX (`meerai-desktop`):** The workspace rail lists Assistant chats alongside a **Workers** subsection (with a spawn menu and expandable per-worker sessions, including stopped read-only history). Deleting any session opens a unified dialog offering **Delete** or **Summarize & delete** (with optional focus and destination scope for worker chats). An in-context **Agent Inspector** right-side panel (`Sessions | Behaviors | Memory`) lets operators inspect and manage sessions, edit instructions/model/sampling/profile/isolation/notify settings, and add, edit, pin, summarize, or delete memories for Hub Brain or the worker's role.
