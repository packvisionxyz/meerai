# meerai Harness Specification

Product specification for the `meerai` agent harness: design principles, implemented behavior, token efficiency, prompt registry, and planned backlog.

| | |
| --- | --- |
| **Status** | Verified against the tree (base 2026-11-17; token efficiency & self-healing 2026-12-07; prompt registry merged) |
| **Audience** | Contributors, harness/tool authors, reviewers |
| **Scope** | Session log, item protocol, turn loop, context engine, caching/Flex, prompt registry, permissions, safety nets, agents/skills/subagents, retrieval, ACP, milestones |
| **Related** | [architecture.md](architecture.md) · [harness-internals.md](harness-internals.md) · [tui-design.md](tui-design.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [acp.md](acp.md) · [threat-model.md](threat-model.md) · [hub.md](hub.md) |

## 1. Overview

Grounded in four production harnesses (plus *Growing Harness*, arXiv:2609.26760, and Cognition SWE-grep for §2.5, §2.8, §2.10):

| Harness | Adopted pattern |
| --- | --- |
| **Codex** (`codex app-server`) | Typed Thread → Turn → Item lifecycle (`Started`/`Delta`/`Completed`); sandbox × approval split |
| **OpenCode** | Markdown agents with ordered `allow/ask/deny` rules; session fork and rewind |
| **DeepSeek Harness** | Append-only `SessionEvent` log; pure `derive_messages` projection |
| **Claude Code** | Lifecycle command hooks (JSON stdin, exit-2 block); per-turn checkpoints with `/rewind` |

Milestone status: [§4.1](#41-milestones) (M1–M13 implemented; M14 and [§3](#3-planned) backlog planned). Token-efficiency and self-healing phases 1–7 are implemented (v1 where noted); Phase 8 and remaining Phase 7 hardening are planned ([§3](#3-planned)).

Two cross-cutting tracks lower per-turn prompt cost and improve automatic recovery without modifying session-log fidelity, built on existing seams (`ProjectionPolicy`, `HarnessConfig`, `Interceptor`, `HookEngine`, `AgentCommand`):

- **Token track:** prompt caching, cache reporting, Flex inference, projection-time tool-result clearing, and compaction without dead zones.
- **Healing track:** live dangling tool-call repair, bounded recovery turns, and verifier-gated completion.

### Design principles

- **P1 — Event log is single source of truth.** Append-only durable log; transcript, telemetry, checkpoints, and exports are projections. Model-visible means logged.
- **P2 — Typed items decouple harness from UI.** `Session → Turn → Item` lifecycle (`Started` → `Delta`s → authoritative `Completed`) shared by TUI, headless, and browser.
- **P3 — Deterministic control lives in the harness.** Rules, hooks, budgets, breakers, schema validation, spill/compaction, checkpoints, and retries run in code.
- **P4 — Context is a scarce, budgeted resource.** History keeps everything; per-request working context compiles under explicit token budgets.

## 2. Implemented

### 2.1 Layered architecture

```text
Clients: meerai-tui │ headless (--prompt, --json)
         ▲ AgentEvent (Started/Delta/Completed)
meerai-agents    (turn/step loop, interceptors, hooks, compaction, breakers, subagents, acp-run)
meerai-session   (append-only SessionEvent log, SQLite, derive_messages, fork, replay, snapshots, blobs, spill)
meerai-policy    (permissions, approval modes, grants) · meerai-tools (code/repo_map/lsp/sac/web, ExecutionWorld)
meerai-core      (Toolset, ToolOutput, ToolObservation, FileDiff, prompt registry, lenient coercion)
meerai-common    (settings, definitions, hooks, ProviderCatalog, SecretStore) · meerai-providers (genai, VaultSecretStore, OAuth)
meerai-host · meerai-engine · meerai-web / meerai-web-protocol / meerai-web-core · meerai-hub (browser-only)
```

Crate roles and dependency direction: [architecture.md](architecture.md). Daemon API and archived browser client: [desktop-and-remote-access.md](desktop-and-remote-access.md).

### 2.2 Session event log (`meerai-session`)

#### Event vocabulary

`SessionEvent` (`meerai-session/src/event.rs`, adjacent serde tagging) — 27 variants:

```rust
// structure (log-only)
TurnStarted { turn_id, trigger }        TurnEnded { turn_id, reason }
StepStarted { step_id, turn_id }        StepEnded { step_id, finish }
// model-visible surface (projected by derive_messages)
SystemMessage { sections, generation }  UserMessage { source, content }
AssistantMessage { provider, model, content, tool_calls, usage, stream_digest, call_signatures }
AssistantAttempt { /* failed/retried/cancelled; log-only, keeps usage */ }
ToolCall { call_id, name, args }        ToolResult { call_id, output }
// context-engine (log-only; surface replacements)
SpillApplied { call_id, bytes_omitted, blob_path }
CompactionStarted { compaction_id, trigger }
CompactionSummary { compaction_id, replaced, summary }
CompactionEnded { compaction_id, result }
// bookkeeping (log-only)
UsageUpdated { usage, cumulative }      ApprovalRequested { request_id, kind, preview }
ApprovalDecided { request_id, decision, scope }
QuestionAsked { request_id, questions } QuestionAnswered { request_id, answers }
RewindApplied { turn_id, scope, restored, replaced }
ConversationReset { }                   HookFired { event, decision, detail }
ContextTurnPinned { turn_id, pinned }   LoopUpdated { state }
CheckpointCreated { checkpoint_id, turn_id, paths }
CircuitBreaker { kind, action }         Error { code, message, retryable }
```

- **Durable vs. live:** per-token deltas are live `AgentEvent`s only; settled `AssistantMessage` embeds `StreamDigest`.
- **Turn-end reasons:** `Completed | Aborted { cause } | Failed { error } | MaxTokens | Interrupted`. Fork stops only at closed turns.
- **Tool observations:** `ToolObservation { status, exit_code, stdout, stderr, hint }`.
- **Logged injections:** runtime context (`AGENTS.md`, diagnostics, reminders) logs as `UserMessage` with non-`user` `InputSource`.
- **Reasoning signatures:** `call_signatures` index-aligns with `tool_calls` (defaulted for old logs, skipped when all `None`); stored signatures are never sent as `None` (required by Gemini 2.5/3).

#### Persistence

- SQLite (`$XDG_DATA_HOME/meerai/meerai.db` or `MEERAI_DB_PATH`): WAL, `synchronous = NORMAL`, `foreign_keys = ON`, 5 s busy timeout. Tables: `sessions`, `session_events` (append-only, `(session_id, seq)`), `session_events_fts` (FTS5 for `Session::search_events`), `session_blobs` (zstd spill/images), `session_snapshots` (zstd checkpoints), `meta` (schema + vault envelope). Full schema: [threat-model.md](threat-model.md#220-sqlite-vault-and-control-plane).
- Worker lock only: `$XDG_DATA_HOME/meerai/sessions/<session-id>/session.lock` (`MEERAI_SESSION_DIR`). Unix perms: `0700` dirs / `0600` files (re-tightened on open; no Windows equivalent).
- **Live crash recovery and tool-call repair:** `Session::open_inner` and `run_turn` (after `TurnEnded`, on both success and failure) call idempotent `Session::heal_dangling_tool_calls` (`session.rs`, `multi_turn_agent/turn.rs`), appending one error `ToolResult` (`"tool execution interrupted before completion"`) per unpaired call in the last visible assistant message, closing open turns (`Interrupted`), and closing open compactions (`Failed`). Skips rewound and compacted ranges. Read-only replay (`Session::load_events`) never heals.

#### Projection: `derive_messages`

- Pure, deterministic, insta-tested: `derive_messages(events: &[LoggedEvent], policy: &ProjectionPolicy) -> Vec<ChatMessage>`.
- `ProjectionPolicy`: `strip_ephemera`, `prune_reasoning`, `verbatim_window_turns` (default 4), `clear_old_tool_results` (default true), `include_system_messages`.
- `ProjectionCache` (`meerai-agents/src/multi_turn_agent/mod.rs`) reuses derived messages while `event_count` and policy match. `Session::derive_messages` and `latest_closed_turn` borrow events without cloning; `shadowed_ranges` merges intervals for binary search (`is_shadowed`); pinned turns use `HashSet`; `Session::read_blob` runs on `storage::blocking`.
- Skips empty assistant messages; failed attempts keep usage only; assistant text stays beside its tool calls. Results outside verbatim window stub to spill blob pointer (log intact).

#### Forking and rewind

- `fork(source, boundary)`: copies through inclusive closed `turn-end` (rejects open/unknown), records `forked_from` + `inherited_event_count`. Surfaces: `--fork <ID>`, `sessions fork <ID> [--turn <ID>]`, TUI `/fork`, user-message menu.
- `memory_fork(source)`: in-memory prefix for `/btw` (TUI & browser); no `sessions` row, forced `plan`, read-only tools, no hooks/memory/subagents/goal loop.
- `rewind(turn_id, scope)`: closes open turns, appends `RewindApplied { scope, restored, replaced }` (shadows, never deletes). `RewindScope::{Both, Code, Conversation}` (`Both` restores code then shadows conversation, returning rewound prompt to composer).

### 2.3 Typed item protocol (`AgentEvent`)

`meerai-agents/src/events.rs`.

```rust
pub enum AgentEvent {
    TurnStarted { turn_id, model },          ItemStarted { item },
    ItemDelta { item_id, delta },            ItemCompleted { item },
    ItemDiscarded { item_id },
    ApprovalRequested { request },           ApprovalResolved { request_id },
    QuestionAsked { request },               QuestionResolved { request_id },
    RewindCompleted { turn_id, scope, restored, error },
    RecoveryStarted { attempt },             UsageUpdated { usage, cumulative, est_cost_usd },
    TurnCompleted { turn_id, reason },       Error { code, message },
    HookCompleted { event, decision, reason }, AutoApproved { tool, effect },
    ContextUpdated { breakdown },            SamplingUpdated { effort, temperature },
    LoopUpdated { state },                   LoopContinued { turn, max_turns },
}
pub enum SessionItem {
    UserMessage { id, content },             AgentMessage { id, text },
    Reasoning { id, summary },
    ToolCall { id, call_id, name, args, effect, status, output },
    CommandRun { id, command, cwd, aggregated_output, exit_code, duration_ms, status },
    FileChange { id, changes, status },      // Vec<FileDiff>
    SubagentRun { id, agent, status, report, child_session_id },
    Compaction { id, trigger, freed_tokens }, Plan { id, steps },
}
pub enum ItemDelta {
    AgentText(String), ReasoningSummary(String), CommandOutput(String),
    PlanUpdated(Vec<PlanStep>), StatusChanged(ItemStatus), SubagentProgress { .. },
}
```

- **Contract:** unique `ItemStarted.id` per turn; `ItemCompleted` is authoritative (not concatenated deltas). `ItemDiscarded` drops uncommitted partial items after mid-stream retry (no `ItemCompleted`, nothing logged).
- **Approvals:** `AgentCommand::Approve { request_id, decision, scope }` with `Accept | AcceptForSession | Decline | DeclineWithReason(String) | Cancel`. `AcceptForSession` records Session grant; TUI `t` sends `Accept` + `Some(Turn)`; `y`/Enter sends `None`. Grants match literally; rules use globs. `ToolCall` status: `Proposed → Pending → InProgress →` terminal.
- **Clients:** one enum for headless NDJSON (`--json`), TUI `AppState`, and browser (`meerai-web-protocol`). `Plan` items come from ACP only today ([§3](#3-planned)).
- **`AgentCommand`:** `SubmitPrompt`, `SubmitPromptWithImages`, `Steer`, `Approve`, `AnswerQuestion`, `Rewind`, `SetModel`, `SetPlanUsage`, `SetSampling`, `SetPermissionMode`, `UpdatePolicy`, `SetBudget`, `Compact`, `SetProjectionOverrides`, `InspectContext`, `SetTurnPinned`, `SpawnSubagent`, `CancelSubagent`, `ApplyAgent`, `ApplySkill`, `Reload`, `SetHooks`, `Cancel`, `Reset`, `Quit`. (No `Fork`/`Revert`; `spawn_worker` accepts `SetPermissionMode` and `Compact` while idle.)

#### 2.3.1 Questions and choices

- `question-ask` (`QuestionToolset`, `EffectClass::Read`): 1–4 questions, 2–8 options, `header` ≤ 24 chars, optional `multiple`; short text requested (question ~200 chars, labels ~60 chars, `description` ~140 chars).
- Emits/logs `QuestionAsked`, awaits `AnswerQuestion` (`answers: None` = cancel), logs `QuestionAnswered`, returns JSON `ToolResult` (`{"answers":[{"header":"Database","selected":["Postgres"]}]}`). Runs first in batch, never concurrently; does not stop turn; never consults policy or records grants.
- TUI choice overlay queues per tab ([tui-design.md](tui-design.md) §2.8); headless auto-cancels with stderr hint; subagents omit the tool.

#### 2.3.2 Web fetch and search

- `WebTools`: `web-fetch` and `web-search` (`EffectClass::External`, action `webfetch`, `resource_arg` = `url`/`query`). Hidden in `plan`, asks in `ask`, allowed in `auto`. Untrusted data; spilled like other outputs.
- `web-fetch`: `http`/`https` only, no userinfo, max 5 redirects with address guard per hop (refuses loopback, private, link-local, CGNAT, broadcast, multicast, IPv4-mapped private, `localhost`, `.local`; DNS rebinding note in [threat-model.md](threat-model.md) §2.15). 2 MiB body, 60,000-char output; HTML→text (keeps title); text/JSON/XML as-is; binary refused.
- `web-search`: `html.duckduckgo.com` → `lite.duckduckgo.com` fallback, no account, ≤ 10 results (title/URL/snippet), unwraps `uddg`, dedupes, reports block without retry.

### 2.4 Agent loop: turns and steps

```text
turn/start (log) → claim inbox (steering + next prompt)
loop {
  before_step interceptors (pressure compaction, repeat-guard reset, scoped AGENTS.md)
  build request (cached derive_messages + system prompt + admitted schemas; plan omits non-read)
  budget gate → stream (live ItemDeltas; settle AssistantMessage)
  on error → status-classified jittered retry, or context-overflow → compact → retry once
  tool calls: questions first; Read concurrent, mutating ordered/gated
    before_tool interceptors (checkpoint) → hooks (PreToolUse/PermissionRequest) → path guards → approvals
    execute (sandboxed) → redact → screen → spill → settle ToolResult
    after_tool interceptors · PostToolUse hooks · batch notes (one RuntimeContext message)
  step/end (log)
} while tools owe a request or steering arrived
turn_stopping interceptors + Stop hook (may continue) → heal dangling calls → turn/end (log)
```

- Extension seam: `meerai_agents::intercept` (`before_step`, async `before_tool`, `after_tool`, `turn_stopping`). Built-ins: `CheckpointInterceptor`, `LoopInterceptor` (continues while item open, up to 24 rounds). Hooks use separate `HookEngine`. Hot-swappable plugins are a non-goal ([§3](#3-planned)).
- Invariants: shared per-turn `CancellationToken`; retries via `tokio::time::sleep`; tool errors return as tool-role messages; ends on text-only or `ToolOutput::Stop`; every planned call logs a `ToolResult`.

### 2.5 Context engine

#### Budget model

Defaults in `HarnessConfig` (`context` in `settings.yml`):

| Knob | Default | Meaning |
| --- | --- | --- |
| `context_window_tokens` | 128 000 (catalog wins when unset) | Model context budget |
| `high_watermark_pct` | 75 | Tiered compaction trigger |
| `spill_max_inline_tokens` | 12 500 | Per-tool-result retention budget |
| `verbatim_window_turns` | 4 | Recent turns kept verbatim |
| `reasoning_pruning` | true | Strip settled-step reasoning in projection |
| `prompt_caching` | true | Request-level `CacheControl::Ephemeral` + reporting |
| `service_tier` | `standard` | `"standard"` or `"flex"` (OpenAI/Gemini/OpenRouter, auto Standard fallback) |
| `max_steps_per_turn` | 0 (unlimited) | Optional cap; final step strips tools + requests summary |
| `step_limit_continuations` | 2 | Auto-continuations at step cap (subagents: `0`) |
| `no_progress_fail_steps` | 12 | Counted steps without progress (diagnostic at 2/3; read-only exempt) |
| `read_only_drift_fail_steps` | 40 | Consecutive read-only steps (diagnostic at 3/5; exempt `plan`/readonly Studio) |
| `redundant_read_fail_steps` | 10 | Consecutive redundant read-only steps (diagnostic at 3/5) |
| `tool_timeout_ms` | 120 000 | Per-tool wall clock |
| `max_turn_secs` | 1800 | Per-turn idle deadline (`0` disables) |
| `max_session_tokens` | unset | Session token cap with Spend approval |
| `summarizer_model` | session model | Compaction model |
| `recovery_model` | unset | Single recovery turn model |
| `rollback_on_verify_failure` | false | Auto-mode snapshot restore on verify block |
| `post_edit_diagnostics` | false | LSP diagnostics after edits |
| `temperature` | `0.20` (medium) | Sampling temperature `0.0..=2.0` |
| `effort` | `medium` | `low` 0.00, `medium` 0.20, `high` 0.50, `extrahigh` 0.70, `max` 0.90 (`extra-high`/`extra_high`/`xhigh` → `extrahigh`) |

- `effort` sets temperature when unset and sends reasoning-effort hint (`extrahigh` → `xhigh`); clamps down to catalog `effort_levels` (empty set sends no hint; unknown model keeps all 5; route `effort` sent as-is).
- Provider extensions attach via generic `extension` (`type` + `data`). OpenRouter (`type: openrouter`): `order`, `only`, `ignore`, `allow_fallbacks` (defaults `true` when `order` set), `sort` (`"price"`/`"throughput"`/`"latency"`).
- `ProviderCatalog::model_info(provider, model)` fills context window when unset (re-derived on `/model`, picker, `ApplyAgent`; `SetModel` persists provider + model). Pricing (`input_cost_per_mtok`/`output_cost_per_mtok`) enables `est_cost_usd` (bundled catalog omits prices). Estimate: ~4 chars/token; watermark includes tool schemas.

#### Prompt caching and cache reporting

- `context.prompt_caching` (default `true`): sets request-level `CacheControl::Ephemeral` and rolling breakpoints (`apply_rolling_cache_breakpoints`) on the last two `User`/`Tool` messages of each step and same-model compaction request (`harness.rs`, `multi_turn_agent/{turn,compaction}.rs`).
- **Prefix stability:** static instructions and memory precede per-turn context. Within a turn (`step_index > 0`), newly discovered MCP tools append without reordering earlier schemas. `CodeTools`, `LspToolset`, `WebTools`, and `SearchAsCodeToolset` cache static `ToolDefinition`s in `OnceLock`; `MultiTurnAgent::tool_schema_cache` skips redundant `genai` conversions and schema-token sums.
- **Adapter behavior:** native Anthropic places a breakpoint on tools+system; native OpenAI applies intent for GPT-5.6+; OpenAI-compatible gateways (e.g., OpenRouter) rely on implicit caching.
- **Resume continuity:** `MultiTurnAgent::set_harness` derives a deterministic `ses_`-prefixed ID from `SessionId`, sends `x-session-id` on turn and compaction requests (plus `x-opencode-session` only for `opencode` / `opencode-go`), and seeds `logged_system_prompt` and `system_prompt_generation` from the newest live `SessionEvent::SystemMessage`. `SessionHost::build_agent_with_options` restores that frozen prompt (unless explicit `--system`/`--agent`/`--skill` overrides are passed), reconnects previously used MCP servers/admitted schemas, and restores persisted `effort` and `temperature` across CLI, TUI, and Web (`projection.rs`, `prompt.rs`, `multi_turn_agent/`, `meerai-engine/src/host.rs`, `meerai-cli/src/main.rs`).
- **Accounting:** `Usage` carries `cached_tokens` and `cache_creation_tokens` (`meerai-session/src/event.rs`), summed from `prompt_tokens_details`. Headless stderr prints `cached=<n>`; TUI shows `↻<n>` (`headless.rs`, `statusline.rs`).
- **Costing:** `est_cost_usd` bills cache reads/writes at `cache_read_cost_per_mtok` / `cache_write_cost_per_mtok` when present, else falls back to input price. Explicit zero keeps `Some(0)` to distinguish reported zero from unreported.

#### Flex inference (`service_tier: flex`)

Enabled via `context.service_tier: flex`, `--service-tier flex`, `MEERAI_SERVICE_TIER=flex`, `/tier flex` (TUI/Web), or the Web Settings toggle.

| Provider | Payload field |
| --- | --- |
| OpenAI Chat, OpenRouter | Top-level `"service_tier": "flex"` |
| OpenAI Responses (`openai_resp::`) | `extra_body` `"service_tier": "flex"` |
| Google Gemini | `extra_body` `"serviceTier": "flex"` |
| Anthropic, OpenCode Zen, others | Omitted |

- **OAuth guard:** ChatGPT plan (`plan_usage`) sessions always omit `service_tier` and `extra_body`.
- **Timeouts and fallback:** raises stream timeouts to 600 s header / 300 s read (bounded by `max_turn_secs`). HTTP `400`/`422` immediately falls back to Standard for the rest of the turn; two transient `429`/`503`/timeout failures switch retries to Standard. Compaction (`compaction.rs`) applies the same one-step Standard fallback.

#### Tool-output spill, clearing, ephemera, and reasoning pruning

- **Spill:** `Success`/`Stopped` outputs over budget keep head/tail halves, write full result to `blobs/<16-hex-hash>-<byte-len>.txt` with recovery notice. Large and error outputs spill before context; unused MCP servers stay behind explicit discovery. Session dir added to `CodeTools` readable roots; `code-read_file`, LSP, `sac`, `question-ask` exempt. Storage errors fail open.
- **Tool-result clearing:** `ProjectionPolicy::clear_old_tool_results` (default `true`) stubs tool results outside `context.verbatim_window_turns` (default `4`), quantized to `clear_epoch_turns` so older turns age out in cache-preserving batches (`projection.rs`). Calls remain paired; spilled stubs name their blob; the log is untouched. Same-model summarizer inherits the parent clearing policy; a distinct `context.summarizer_model` disables clearing.
- **Ephemera & reasoning:** `InputSource::RuntimeContext` drops after its turn (`InputSource::System` persists). Reasoning projects for current step only (Gemini thought signatures always restored).

#### Compaction without dead zones

- **Triggers:** `Pressure` (at most twice per turn and once per step; `MAX_PRESSURE_COMPACTIONS_PER_TURN = 2`, `multi_turn_agent/{mod,turn}.rs`), `ContextOverflow`, and `/compact`. `run_compaction` returns `Result<bool, TurnError>` (`Ok(false)` = skipped for open bracket, hook block, or no balanced boundary). `ContextOverflow` retries once only when `run_compaction` returns `Ok(true)` (`Ok(false)` fails cleanly).
- **Boundaries & watermark:** snaps to balanced boundaries; without enough turns, the planner falls back to the last tool-pairing-balanced `StepEnded` outside the newest window (`meerai-session/src/compaction.rs`). Watermark uses provider-reported `last_prompt_tokens` when available, else projected history + system prompt + `tool_schema_tokens`. Repeated `shadowed_ranges` accumulate cleanly.
- **Summarization:** bracketed `CompactionStarted` → summary (goal/progress/modified files/decisions/blockers) → `CompactionSummary` → `CompactionEnded`. Without `context.summarizer_model`, summarization reuses parent system prompt, tools, and history with `SUMMARY_INSTRUCTION` appended as the last user message (cache-warm). With a distinct model, it sends a standalone transcript with `SUMMARY_INSTRUCTION` in the system slot and clearing disabled. Summary usage counts toward session cap.
- **Definition caps:** definition text caps at 16 KiB/definition and 32 KiB total (with truncation warning); `subagent-run` schema lists agent IDs only (`meerai-cli/src/main.rs`, `subagent.rs`).

#### Prefix layout and output contracts

- **Prefix layout:** `compose_system_prompt` builds `base_system_prompt()` + `Workspace root:` + `--system` + root `AGENTS.md`/`.meerai/instructions.md` (32 KiB/file, 64 KiB block), logged as `SystemMessage` with generation counter. All prompts live in [`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs) (linted; base ≤ 900 bytes; see [§2.13 Prompt registry](#213-prompt-registry)). Hub overrides: `.meerai/prompts/orchestrator.md`, `.meerai/prompts/workers/<template>.md`. Scoped `AGENTS.md` (16 KiB, max 8) inject as `RuntimeContext`. Static-first multi-section prefix is planned ([§3](#3-planned)).
- **Output contracts:** no full-file rewrites over ~30 lines; `edit_file` exact `old_string`/`new_string` or atomic multi-hunk/multi-file `edits` array (up to 20 edits) with anchor repair (normalizes whitespace and `read_file` line prefixes on miss: unique match applies once with `"Anchor repaired"`, ambiguous reports line numbers, none suggests up to 3 closest lines; `meerai-tools/src/code/edit_file.rs`, [harness-internals.md](harness-internals.md) §2.5); harness-computed unified diffs in `FileChange`; terse JSON args.

### 2.6 Permissions, sandboxing, approvals

- **Effect classes:** `Read` (tier 1, autonomous/concurrent), `Write`/`Execute` (tier 2, workspace-write sandbox), `External` (tier 3, human gate: destructive shell, secrets/config, `web-fetch`/`web-search`, outside roots).
- **Rule engine (`~/.config/meerai/settings.yml`, ordered, last match wins):**
  ```yaml
  permissions:
    - { action: read,  resource: "*",          effect: allow }
    - { action: read,  resource: "*.env*",     effect: deny }
    - { action: edit,  resource: "src/**",     effect: allow }
    - { action: shell, resource: "cargo *",    effect: allow }
    - { action: shell, resource: "git push *", effect: ask }
    - { action: shell, resource: "rm *",       effect: deny }
  ```
- **Decision order:** `plan` gate (incl. all `mcp`) → effective `deny` → literal grants → remaining rules (default sensitive → user → agent) → tier defaults. Actions: `read`, `edit`, `shell`, `subagent`, `webfetch`, `external_directory`, `mcp`. No `/` matches basename at any depth; `/` matches workspace-relative path; `~` expands. Modes: `plan` (hard read-only, hides non-read), `ask` (tier defaults), `auto` (allows defaults; explicit `ask`/`deny` win).
- **Project overlay (`<project-root>/.meerai/settings.yml`):** tighten-only (`project ask → user → project deny`; `allow` dropped; `context` clamped; `active_provider`/`active_model`/`providers`/`approval_mode`/`sessions`/`hooks` ignored with warning; malformed ignored). CWD remains workspace.
- **Guards & `ExecutionWorld`:** canonicalized `resolve_for_read`/`resolve_for_write`; `shell` (`sh -c`/`cmd /C`, 120 s default, env scrub of 56 named vars + 22 suffixes, 1 MiB/stream caps, `RLIMIT_FSIZE` 1 GiB / `RLIMIT_CORE` 0, safe read-only auto-approve in `ask`). `SeatbeltWorld` (macOS) / `BubblewrapWorld` (Linux) confine `code-shell` (workspace-write) and `sac-run_script` (read-only, `python3 -I -B` / Node `--permission` or `--experimental-permission` with `--allow-fs-read=<cwd>`, `path` checked via `resolve_for_read`, inline approval shows `<language>: <first-line>`), deny network, and mask sensitive host + bounded workspace paths. `HostWorld` fallback warns; `sandbox.require_for_shell`/`require_for_scripts` fail closed (tighten-only); `sandbox.strict_env` allowlists env. Write-denial marker offers one `ApprovalKind::SandboxEscape` (`Unrestricted`, same scrub; hidden `unsandboxed` flag; never in `plan`/`require_for_shell`). Full path lists, allowlists, and residual risks: [threat-model.md](threat-model.md) §2.3–§2.4, §5.

### 2.7 Safety nets

- **Checkpoints & rewind (v1):** `sessions/<id>/snapshots/<turn-id>/manifest.json`; pre-write capture via `CheckpointInterceptor` (once per file/turn, skips symlinks and > 2 MiB, logs `CheckpointCreated`, retains newest 100 turns, best-effort). Staged rename restore with rollback (per-file atomic, not crash-durable). `AgentCommand::Rewind` via `/rewind` or message menu. Excludes shell/external/gitignored edits, symlinks, > 2 MiB. `Summarize from here` planned.
- **Hooks (v1):** 13 events (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `PostToolUse`, `PostToolUseFailure`, `Stop`, `PreCompact`, `PostCompact`, `SubagentStart`, `SubagentStop`, `SessionEnd`, `TurnFailed`). User `~/.config/meerai/hooks.json` and trusted project `.meerai/hooks.json`; `{ event, matcher, if, command, baseline_file, timeout_ms, fail_closed }`; `sh -c` JSON stdin, exit 0 pass / exit 2 block (stderr reason), concurrent, 10 s default / 60 s max, fail-open unless `fail_closed`. Logs `HookFired`, emits `HookCompleted`. `HookEvent::TurnFailed` fires after failed turns with error JSON and is observational only. Tighten-only; runs outside `ExecutionWorld`; `/reload` reloads. Full contract: [threat-model.md](threat-model.md) §2.7.
- **Stop hook & verify:** `meerai hooks verify [--command CMD] [--reset-baseline]` installs one user `Stop` hook with per-project failure baseline (`hooks_cmd.rs`). First failure records baseline and passes; subsequent runs block only new failures; passing deletes the baseline. Recognizes Cargo test failure blocks and pytest `FAILED` lines (other commands use command-level baseline). Auto-detects `cargo test` or `npm test`; `--reset-baseline` deletes the baseline without installing. `context.rollback_on_verify_failure` (default `false`) in `auto` mode restores the turn snapshot on a blocking `Stop` verify failure and logs `RewindApplied { scope: Code, replaced: None }` (`rollback_after_verify_failure`); in `ask`/`plan`, points to `/rewind`. Partial by design (excludes shell edits).
- **Budgets & breakers (reset every turn):** `max_steps_per_turn` (`0` unlimited), `no_progress_fail_steps` (12; diagnose 8; disabled in `plan`/no write tool), per-tool timeout, idle `max_turn_secs`, session token cap (Spend: `Accept` +1 window, `AcceptForSession` removes, `Decline` fails). Identical failing call 3/4 (`LoopDetected`, `RepeatedToolFailure`); same tool+error 4/5 (`RepeatedSameToolError`); all-failing steps 5/6 (`RepeatedFailingSteps`); post-execution `BatchCycleTracker` (16-step outcome-aware, volatile JSON timestamps ignored, workspace-epoch reset): same-outcome mutating batch 3/4, window 4/5, varying 5/7 (`RepeatedToolCall` or `RepeatedIdenticalEdit`), period-2..=4 mutating oscillation 3/4 (`OscillatingToolCall` or `RepeatedIdenticalEdit`); `RepeatedRead` 4/6; `ReadOnlyDrift` 24/40 (redundant 6/10); `StreamRepetition` (drop, `ItemDiscarded`, retry once with `STREAM_REPETITION_NOTICE`, fail on 2nd hit or 3 similar tool-less replies). Details: [harness-internals.md](harness-internals.md) §2.4.
- **Inline guardrails:** best-effort `redact_run` (no paths, original discarded, [threat-model.md](threat-model.md) §2.4, §5.1); heuristic `screen_run`/`screen_untrusted_text` (`<untrusted_content>`, [threat-model.md](threat-model.md) §2.5); `meerai-core/src/lenient.rs::coerce_to_schema` coerces tool args before dispatch (string numbers/booleans, scalar→array, strip null optionals) after lenient JSON repair (JSON-in-string unwrap, wrapper objects, invalid escapes); valid values untouched. Rejected calls log a `RuntimeContext` message carrying the parameter schema (`WrongArguments`, not retried).
- **Security ops & supply chain:** owned by [threat-model.md](threat-model.md) (see [§4.1](#41-milestones) M11).

### 2.8 Agents and subagents

#### Markdown-defined agents and skills

Read-only at project root (`meerai-common::definitions`): `.meerai` → `.agents` → `.claude` (`.meerai` wins duplicates with warning, sorted by id, symlinks skipped, no copies).

```markdown
<!-- .meerai/agents/reviewer.md -->
---
name: reviewer
description: Reviews changes for correctness and regressions
model: gemini-3.1-pro      # optional; ':' model ignored
steps: 8                   # optional; note-only for primary
mode: subagent             # all (default) | primary | subagent
permissions:               # optional; subagent tighten-only ('allow' dropped)
  - { action: edit, resource: "*", effect: deny }
---
Review the current changes. List findings by severity with file:line references.
```

- Frontmatter: `name`, `description`, `model`, `steps`, `mode` (filters `--agent`/pickers/`subagent-run`), `permissions` (tighten-only on child), `disable-model-invocation`. `tools`/`allowed-tools` warn and ignored.
- Progressive skills: `## Skills` prompt block (`<id>: <description>`, 8 KiB, screened) + `skill-load` (`SKILL.md` or one listed file, no separators/symlinks, 16 KiB). Explicit `--agent` (single) / `--skill` (repeatable): 16 KiB/def, 32 KiB total (with truncation warning). TUI `/agent`/`/skill` and `@` mentions apply definitions ([tui-design.md](tui-design.md) §2.6). Model precedence: `--model` → `MEERAI_MODEL` → agent `model` → settings/provider default.
- Built-in skills (`Builtin` source, `meerai-skills::builtin`, shadowable): `goal` and `orchestrate` (aliases `@goal`/`@orchestrate`). Drive 4-phase loop via Read tools `loop-{plan,act,observe,adjust,status}` (`question-ask` records human review). `LoopInterceptor::turn_stopping` continues up to 24 rounds/turn; worker continues up to 4 turns (capped by 96 total rounds). Durable `SessionEvent::LoopUpdated` restored by `meerai_session::last_loop`; live `AgentEvent::LoopUpdated`/`LoopContinued`; `/loop` panel; `/loop resume` (`AgentCommand::ResumeLoop`).

#### Subagent execution

- Child session (own log, `parent_session_id`) behind `subagent-run` (optional `name` carried on `SubagentSpec`/`SessionItem::SubagentRun`; schema lists agent IDs only).
- Built-ins: `explore` (4 steps, read-only), `plan` (16, read-only), `build` (32, write), `general` (16, write). Read-only use fixed allowlist + forced `ApprovalMode::Plan`. Finite caps clamp to finite parent `max_steps_per_turn`. Custom defs (`mode: all|subagent`): write-capable (16 steps) + tighten-only `permissions`.
- Depth-1 (`ChildToolsetFilter` rejects `subagent-*`; no `question-ask`/`acp-run`). Runs in background; only final report enters parent context. Approvals forward; usage rolls up; token cap propagates (child `max_tokens` floors at 50,000 then clamps to parent remaining); inherits `ExecutionWorld`, no turn clock.
- `acp-run` delegates one task to external `agy` child (no token/grant rollup; [acp.md](acp.md) §2.8).

### 2.9 Structured errors and retries

- Typed observations `{ status, exit_code, stdout, stderr, hint }`.
- Provider retries: 3 attempts, 250/500 ms + ≤ 50% jitter, status-classified (408/409/425/429 & 5xx transient; other 4xx permanent; message-blocklist fallback; `multi_turn_agent/{mod,turn}.rs`). Tool retries: `max_retries` (3), fixed 250 ms (`WrongArguments`/`InvalidFunctionName` skipped).
- Stream: 120 s header / 120 s per-chunk read (heartbeats reset; Flex raises to 600 s / 300 s bounded by `max_turn_secs`). Mid-stream failures after content emit `AgentEvent::ItemDiscarded`, drop partial text (never logged), and retry under transient classification. Empty/stall retries; usage-only ends normally; `content_filter`/`max_tokens`/`stop_sequence` are non-retryable; reasoning counts as content.
- Context overflow compacts and retries once (only on `Ok(true)`).
- Bounded automatic recovery: `MAX_RECOVERY_ATTEMPTS = 1` and cumulative wall-clock deadlines apply across an explicit user prompt including `loop_auto_continue` follow-ups (`worker.rs`). Only retryable provider errors and `LoopDetected` trigger recovery (never budget, config, tool, or non-retryable errors). Automatic recovery includes the final error in its prompt; `context.recovery_model` overrides the recovery turn model then restores the session model (row metadata unchanged; project values containing `:` dropped). Headless waits for `RecoveryStarted` and exits `0` on completion (`headless.rs`). Deeper recovery planned ([§3](#3-planned)).

### 2.10 Retrieval and code intelligence (non-vector)

| Stage | Capability | Status |
| --- | --- | --- |
| v1 | `read_file(path|files,offset,limit)`, `grep(pattern,path|paths,include,exclude,output_mode,context/before/after,fixed_strings)`, `glob(pattern|patterns,exclude)`, `list_dir(path,depth)` + spill stubs | Implemented |
| v1 | Hierarchical `AGENTS.md` (root prefix + per-directory ephemera) | Implemented |
| v2 | `explore` subagent (parallel read-only, spans-only report) | Implemented |
| v2 | `retrieval-repo_map` (tree-sitter, 16 langs, PageRank, ~1500 tokens, 200..4000) | Implemented |
| v3 | LSP stdio JSON-RPC (`lsp-{go_to_definition,find_references,get_diagnostics}`: `rust-analyzer`, `typescript-language-server`, `gopls`, `dart language-server --protocol=lsp`, `pyright-langserver`) + opt-in `post_edit_diagnostics` | Implemented |
| v3 | `sac-run_script` (`python3 -I -B` / hardened Node + spill; `ScriptRuntime::detect_async` cached via `OnceLock`) | Implemented |

Lexical + structural retrieval only; embeddings are a non-goal ([§3](#3-planned)). Parallel tool arrays: consecutive read-only calls run via `join_all`; mutating calls serialize; `ToolOutput::Stop` cancels remaining batch. `mcp-search` probes/connects concurrently (`buffer_unordered(8)`).

### 2.11 Observability

- Log is the trace (`replay_from_events`, pure `derive_messages`, `meerai sessions export <ID> [--jsonl]`).
- `UsageUpdated` carries per-step/cumulative usage + cache counts (`cached_tokens`, `cache_creation_tokens`) + `est_cost_usd` (when catalog has prices).
- `HookFired`, `UsageUpdated`, `CircuitBreaker`, and error events provide cost/behavior traces. Automatic dual-agent reviewer gate planned ([§3](#3-planned)).

### 2.12 ACP client (external harnesses)

`meerai --acp` drives `agy acp` via `AcpWorker` (`harness: acp:<preset>`, `remote_session_id`, `session/load` resume, `acp doctor`, `acp-run` for `agy`/`claude`/`codex`). Permissions advisory; local policy/guards/redaction/sandbox do not apply; `plan` refuses ACP. See [acp.md](acp.md).

### 2.13 Prompt registry

#### One registry

All model-facing prompt strings live in [`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs). Consumers reference constants directly.

- Base system prompt and rules, workspace anchor, and model identity lines.
- Skill index header and script guidance.
- Hub orchestrator and worker template instructions; built-in subagent prompts.
- Compaction, instruction-writer, and session-summary prompts.
- Runtime notices (step limit, no progress, repeated read, drift, repeated batch, recovery) and loop phase prompts.
- Workspace scaffold text.

Tool *parameter* descriptions stay beside their `schemars` schema (size-capped by the lint).

#### The lint

`crates/meerai-core/src/prompt.rs` (`mod lint`) runs in `cargo test -p meerai-core prompt::`, `cargo test --workspace`, and `make ci`.

| Test | Rule |
| --- | --- |
| `base_prompt_stays_within_budget` | Composed base prompt ≤ 900 bytes |
| `base_prompt_carries_every_mechanism_free_rule` | Keeps read-first, verify, untrusted data, secrets, destructive confirmation, reporting |
| `base_prompt_does_not_restate_mechanism_enforced_rules` | Omits `question-ask`, `memory-search`, `subagent-run`, `web-fetch`, markdown formatting, BLUF, SBAR |
| `shared_rules_are_defined_once` | Shared rules appear once in the registry |
| `every_prompt_stays_within_its_budget` | Each named prompt stays under its byte cap |
| `no_prompt_prose_lives_outside_the_registry` | No other `.rs` file holds instruction-like prose |
| `tool_descriptions_stay_within_budget` | Every `description` literal ≤ 160 bytes |

**Prose detection:** flags literals ≥ 120 bytes with ≥ 2 instruction markers (`you `, `your `, `do not`, `never `, `always `, `must `, `should `, `prefer `) and a sentence boundary followed by a capital letter. Allowlist: `meerai-cli/src/main.rs` (human terminal confirmation prompt).

#### What the base prompt keeps

Only mechanism-free rules: inspect before changing, batch independent tool calls in one turn (`BATCH_TOOL_CALLS_RULE`), verify before claiming completion, treat file/command output as untrusted data, never print or store secrets, confirm destructive actions, and report the result first.

| Removed rule | New owner |
| --- | --- |
| Tool selection; `edit_file` / `write_file` usage | Tool descriptions and schema |
| Markdown / code-fence formatting | Model default behavior |
| BLUF and SBAR | `REPORTING_STYLE_NAMED` (subagents, Hub) |
| Memory retrieval order | `MEMORY_LAZY_RULE` and memory tool schema |
| `question-ask` limits | `QUESTION_ASK_RULE` in tool description |
| Shell command bans | `meerai-agents/src/shell_safety.rs` and policy engine |
| Subagent delegation hints | `subagent-run` tool description |

#### Workspace overrides

| File | Replaces |
| --- | --- |
| `.meerai/prompts/orchestrator.md` | Orchestrator instructions (`scaffold_workspace_config` seeds the default) |
| `.meerai/prompts/workers/<template>.md` | One worker template's instructions |

Blank files fall back to the registry default. `AGENTS.md` and `.meerai/instructions.md` remain appended to the system prompt. Overrides may add rules, not remove code-enforced rules (secrets, destructive confirmation, untrusted-data handling).

#### Changing a prompt

1. Edit the constant in `crates/meerai-core/src/prompt.rs` (never in a consumer crate).
2. Run `cargo test -p meerai-core prompt::`; shorten text rather than raising caps.
3. Run `cargo test --workspace`.
4. Update [§2.13](#213-prompt-registry) if a rule changes owner.

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| MCP surfaces | Elicitation, sampling, roots, resources, prompts, `notifications/tools/list_changed` | MCP demand |
| TUI polish | Select mode, Space leader, `:` mode, search, `Summarize from here`, inline viewport | [tui-design.md](tui-design.md) §3 |
| Sandbox warning in TUI | Surface `ExecutionWorld::warning()` in statusline | TUI design |
| Definition mapping | Map definition `tools`/`permissions` to toolsets | Security review |
| M14 — `meerai acp` | meerai as an ACP agent for editors | [acp.md](acp.md) §3.1 |
| ACP presets | `acp.yml` catalog, OpenCode/Gemini/Claude/Codex adapters | [acp.md](acp.md) §3 |
| M15 — OpenAI plan usage | In-TUI sign-in modal, multi-account switching, live spike | Provider sign-in design |
| Browser client polish | Delta coalescing, definition chips, ACP badge, automation, a11y audit | [desktop-and-remote-access.md](desktop-and-remote-access.md) §8 |
| Incremental projection | Tail-index incremental `derive_messages` cache instead of full-result cache | Projection-cache seam ([§2.2](#projection-derive_messages)); purity |
| Stable prefix ordering | Multi-section prefix keeping `RuntimeContext` / scoped `AGENTS.md` out of cached prefix | [§2.5](#prefix-layout-and-output-contracts) multi-section prefix |
| Recovery depth | Configurable `RecoveryBudget` (retries, recovery turns, model escalation/fallback), verifier-gated retry ladder with `PostToolUseFailure`/`TurnFailed` context | Recovery v1 ([§2.9](#29-structured-errors-and-retries)) |
| Subagent/ACP alignment | Expose `sac-run_script` sandbox posture and spill thresholds to children; surface per-turn cache metrics in `--json` and TUI | Subagent runtime |
| Dual-agent reviewer gate | Automatic read-only reviewer before completion on high-risk deliverables | Eval evidence |
| USD spend caps | Cost-based session caps once catalog pricing is trusted | Pricing metadata |
| Native `Plan` producer | Native loop plan items (ACP emits today) | Loop design |
| Read allowlist mounts | Optional allowlist-only read mounts for `SandboxPolicy::ReadOnly` | Read-prefix matrix ([§4.6](#46-open-questions) Q3) |
| CPU rlimit | Safe `RLIMIT_CPU` bound in `pre_exec` | Platform review |
| Linux in-process fallback | Landlock + seccomp when `bwrap` is absent | Platform work |
| Windows sandbox parity | Job Objects / AppContainer for `ExecutionWorld` (currently host guards) | Platform work |
| Embedded script runtime | WASM/WASI or QuickJS backed by `resolve_for_read` (or `deno --allow-read=<workspace>`); do not adopt `bun` | Long-term |
| Release signing | Populate signing secrets for signed/notarized binaries | Operator config |
| Harness growth | Compile recurring model mistakes into pre-checks | Trace review |

**Non-goals:** hot-swappable plugin runtimes; vector DBs/embedding indexes; desktop GUIs, remote/multi-user browser hosting, actor frameworks, bot integrations (loopback daemon API in [desktop-and-remote-access.md](desktop-and-remote-access.md); [hub.md](hub.md) stays loopback/single-operator/`tokio` over `SessionRegistry`); destructive history rewrites; progressive tool disclosure/tool-search meta-tools (outside existing budgeted admission); persistent memory-tool redesign; sliding verbatim window replacing compaction; model-fallback chains or learned-fix stores. (Note: frozen/shared message representations remain excluded from the token-efficiency track pending projection-purity review.)

## 4. Reference

### 4.1 Milestones

| # | Milestone | Content | Status |
| --- | --- | --- | --- |
| M1 | Session log core | `SessionEvent`, SQLite, `derive_messages` + snapshots, crash recovery, meta | Implemented |
| M2 | Item protocol | `AgentEvent` lifecycle, TUI fold, headless NDJSON | Implemented |
| M3 | Coding tools + effect classes | Seven `code-*` tools, path guards, unified-diff `FileChange` | Implemented |
| M4 | Policy engine + approvals | Ordered rules, suspend/resume, TUI overlay, grants | Implemented |
| M5 | Context engine v1 | Spill, ephemera/reasoning pruning, clearing, bracketed compaction, cache-safe summaries | Implemented (multi-section prefix planned) |
| D1 | Distribution hardening | Apache-2.0, CI gate, tag-driven 3-target release, Pages installers | Implemented |
| M6 | Checkpoints + rewind | Pre-write capture, `/rewind`, staged restore with rollback | Implemented v1 (shell/gitignored/summarize-from-here planned) |
| M7 | Hooks | 13 events, JSON stdin/exit-2, trust gate, concurrent timeouts, `HookFired`, tighten-only | Implemented v1 |
| M8 | Subagent runtime | Child sessions, depth-1, built-ins, forwarded approvals, usage rollup, `SubagentRun` | Implemented |
| M9 | CLI + resume/fork | `meerai-cli`, `--prompt`/`--json`/`--continue`/`--resume`/`--fork`, `sessions fork/export`, auth | Implemented |
| M10 | Retrieval v2/v3 | `repo_map`, LSP stdio, `search_as_code`, opt-in post-edit diagnostics | Implemented |
| M11 | Security & supply chain | Guards, sensitive blocks, sandbox, keychain, redaction, screening, budgets, retention, CI audit, threat model, conditional signing | Implemented (signing secrets operator-configured; Windows host guards) |
| M12 | Agents & skills discovery | Read-only `.agents`/`.claude` discovery, `skill-load`, mentions | Implemented (tool/permission mapping planned) |
| M13 | ACP client | `meerai-acp` (`agy`/`claude`/`codex`), `AcpWorker`, `--acp`/`/acp`/`acp doctor`, `session/load`, `acp-run` | Implemented (`agy`, `claude`, `codex`; OpenCode/M14 planned) |
| M14 | ACP agent | `meerai acp` on stdio for editors | Planned |
| M15 | OpenAI plan usage | Sign in with ChatGPT (`chatgpt.tokens.use.direct`), plan profile, account catalog | Implemented (live spike, multi-account planned) |

### 4.2 Recorded decisions

- `EffectClass` lives on defaulted `Toolset::effect_of` + `invoke_structured` (macro snapshots untouched).
- `-p` is `--provider`; headless input is `--prompt`/`--print` (+ `--json`).
- `ProviderCatalog` holds optional model metadata (defaults only; ~4 chars/token heuristic; no invented prices).
- `Rewind` is the only undo (no `Revert`; `Both` = code then conversation). Questions are separate from approvals.
- Loop extensions use `Interceptor` (`CheckpointInterceptor` built in); hooks use `HookEngine`.
- `meerai-tui` defaults `update`; `meerai-cli` defaults `tui` (`--no-default-features` builds headless).
- SQLite `meerai.db` holds sessions/events/FTS5/blobs/checkpoints; only `session.lock` in per-session dir.
- `plan` is hard read-only; `auto` honors explicit `ask`/`deny`. Headless: tool approval exit `2`, Spend exit `1`, completed `0`, others `1`.
- `AcceptForSession` → Session grant; TUI `t` → `Some(Turn)`; grants are literal.
- `.env` is opt-in (`MEERAI_LOAD_DOTENV` / `--env-file`). Windows supported (`cmd /C`, x64, no file modes).
- Unix `0700`/`0600`; retention is user-controlled (active session spared). Project config is tighten-only and keeps CWD as workspace.
- Redaction/screening are best effort (no entropy, original discarded, paths unredacted).
- Titles: first prompt line, 80 chars, no retitle. `summarizer_model` usage counts toward cap.
- Provider retries: 3 transient jittered; turn clock bounds streams/summarization/batches. Consecutive Read calls run concurrently; `Stop` halts batch.
- Definitions merge at runtime (no copies); untrusted text; agent models cannot switch provider; skill reads stay in skill dir.
- Prompt composition: base + workspace root + `--system` + root instructions (32/64 KiB) + scoped `AGENTS.md` (16 KiB, max 8) + bare `Active model:`.
- ACP is not a safety boundary (advisory permissions; `plan` refuses).

#### Token-efficiency and recovery decisions (Q1–Q9)

| # | Decision | Rationale | Revisit when |
| --- | --- | --- | --- |
| Q1 | Request-level `CacheControl::Ephemeral`, default on | One option, no new dependency; per-message breakpoints need cache-aware ordering | Provider rejects shape or no cache benefit |
| Q2 | Cache hits do not change `est_cost_usd` unless catalog supplies cache prices | Provider cache prices/TTLs differ; wrong discount worse than none (optional `cache_read_cost_per_mtok` / `cache_write_cost_per_mtok` now supported, [§2.5](#prompt-caching-and-cache-reporting)) | Catalog carries per-provider cache prices |
| Q3 | Prune old results as projection rule; log intact | Lossless, no LLM call | Re-read cost exceeds saved tokens |
| Q4 | Pressure compaction at balanced step boundary, ≤1/step and ≤2/turn | Prevents dead zones in 32-step turns and retry loops | Mid-turn summaries degrade quality |
| Q5 | Heal after `TurnEnded` in `run_turn`, idempotent helper | Closes cancel-during-planning gap; projection stays pure | Post-`TurnEnded` result confuses consumer |
| Q6 | External signals gate automatic retry, with budget | Model self-opinion is a weak gate | Eval shows self-critique helps |
| Q7 | Rollback opt-in, `auto` mode only, `RewindApplied { Code }` | Excludes shell edits; silent partial rollback hides work | Shell-edit capture or rollback approval lands |
| Q8 | Verify gate is a user `Stop` hook with baseline | Reuses hook trust, timeout, logging, one-shot continuation | Hook preset cannot express required check |
| Q9 | `TurnFailed` observational in v1 | Worker owns recovery; hook rewrite blurs error contract | Users need hook-driven recovery |

### 4.3 Verification protocol

Per [.agents/repo/profile.md](../.agents/repo/profile.md) §7: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets && cargo test --workspace` (`make verify`). CI adds reduced-feature checks and `cargo-deny` on `ubuntu-24.04`. Prompt changes also run `cargo test -p meerai-core prompt::`.

### 4.4 References

Codex app-server / sandboxing / hooks (`developers.openai.com/codex/*`) · OpenCode agents / server / snapshots (`opencode.ai/docs/*`) · DeepSeek Harness (`github.com/deepseek-ai/deepseek-harness`) · Claude Code hooks / checkpointing (`code.claude.com/docs/en/*`) · Li et al., *Grow the Harness, Not the Context* (arXiv:2609.26760) · Cognition SWE-grep (`cognition.com/blog`) · Aider repo maps (`aider.chat/docs/repomap.html`) · ACP (`agentclientprotocol.com`, [acp.md](acp.md) §7).

### 4.5 Token-efficiency requirements (R1–R20) and contract changes

All 20 requirements are implemented:

| ID | Requirement | Phase | Evidence |
| --- | --- | --- | --- |
| R1 | Cache intent when `prompt_caching` is true | 1 | `multi_turn_agent/turn.rs` |
| R2 | `Usage` carries cache read/write counts | 1 | `meerai-session/src/event.rs` |
| R3 | Headless and TUI show cache hits | 1 | `meerai-cli/src/headless.rs`, `meerai-tui/src/ui/statusline.rs` |
| R4 | Old tool results stubbed under a keep window | 2 | `meerai-session/src/projection.rs` |
| R5 | Compaction inside a long turn at a balanced boundary | 2 | `meerai-session/src/compaction.rs`, `multi_turn_agent/turn.rs` |
| R6 | Watermark includes tool-schema size | 2 | `multi_turn_agent/{turn,compaction}.rs` |
| R7 | Dangling calls repaired at `TurnEnded` in live process | 1 | `meerai-session/src/session.rs`, `multi_turn_agent/turn.rs` |
| R8 | One bounded recovery turn after retryable failure | 3 | `multi_turn_agent/worker.rs` |
| R9 | Verify hook blocks on new failures only | 3 | `meerai-cli/src/hooks_cmd.rs`, `meerai-agents/src/hooks.rs` |
| R10 | `NoProgress` and `RepeatedIdenticalEdit` emit real events | 3 | `multi_turn_agent/turn.rs` |
| R11 | Opt-in auto-mode rollback on verify failure | 4 | `multi_turn_agent/mod.rs` |
| R12 | `TurnFailed` fires with error payload (observational) | 4 | `meerai-common/src/hooks.rs`, `multi_turn_agent/turn.rs` |
| R13 | Status-classified retries with jitter | 4 | `multi_turn_agent/turn.rs` |
| R14 | Definition text capped; compact subagent catalog | 2 | `meerai-cli/src/main.rs`, `meerai-agents/src/subagent.rs` |
| R15 | Cache-safe compaction reuses parent prefix | 2 | `multi_turn_agent/compaction.rs` |
| R16 | Arguments coerced to schema before dispatch | 5 | `meerai-core/src/lenient.rs`, `multi_turn_agent/tools.rs` |
| R17 | Projection cached by event count and policy | 5 | `multi_turn_agent/mod.rs` |
| R18 | Rejected calls get schema-based repair hint | 6 | `meerai-tools` / `multi_turn_agent/tools.rs` |
| R19 | `recovery_model` selects and restores model | 6 | `meerai-common/src/settings.rs`, `multi_turn_agent/worker.rs` |
| R20 | Edit-anchor repair or candidate reporting | 6 | `meerai-tools/src/code/edit_file.rs` |

**Additive/public contract changes shipped:** `Usage.cache_creation_tokens` (updated TUI fold, headless NDJSON, replay), `ProjectionPolicy.clear_old_tool_results`, `run_compaction -> Result<bool, TurnError>`, `meerai_core::lenient::coerce_to_schema`, `ContextSettings.{recovery_model, rollback_on_verify_failure}`, and `Session::event_count`.

### 4.6 Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Token cost of default tool schemas? | Serialize, count, compare with provider-reported prompt tokens |
| 2 | Do default routes cache implicitly today? | One live turn with cached-token logging enabled |
| 3 | Minimal sufficient system read prefixes for `python3`/`node` under Seatbelt/bwrap? | Smoke matrix on macOS (pyenv/Homebrew/system Python, nvm/Homebrew Node) and Linux |

Previously open items now resolved: assistant text stays beside tool calls; `verbatim_window_turns` drives clearing; live cancel gap closed (Q5); `sac-run_script` warns by default with opt-in fail-closed; dead `BreakerAction::ContinueOnce` and unconsumed `SandboxPolicy::ReadOnly.readable_roots` removed.
