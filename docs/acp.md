# ACP Integration

Covers the Agent Client Protocol integration: the implemented `agy` client (M13), delegated `acp-run`, Studio worker ACP pinning, the trust boundary, and planned presets / `meerai acp` (M14).

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-11-17 |
| **Audience** | External-agent users, `meerai-acp` contributors, security reviewers |
| **Scope** | `meerai-acp`, ACP wiring in `meerai-cli` and `meerai-tui`, `meerai-agents::acp_subagent` |
| **Related** | [harness-spec.md](harness-spec.md) (§4.1 M13/M14) · [threat-model.md](threat-model.md) · [harness-internals.md](harness-internals.md) · [studio.md](studio.md) |

## 1. Overview

ACP is a vendor-neutral JSON-RPC/stdio seam so meerai can drive external coding agents (`agy`, `claude`, `codex`; planned `opencode`, `gemini`, and others) and eventually serve editors via `meerai acp` (M14).

**ACP is a transport and vocabulary, not a sandbox and not a policy engine.** It does not enforce meerai's rules on an external process. See §5.

## 2. Implemented

### 2.1 Crate and public surface

Only `meerai-cli` depends on `meerai-acp` directly; `meerai-tui` reaches ACP through `Backend::Acp` and `SessionOpener::create_acp_session` with zero SDK types leaking into `meerai-tui`, `meerai-agents`, or `meerai-session`. `meerai-acp` owns every `agent_client_protocol` type and enables no `unstable_*` SDK features.

Public surface (`meerai-acp/src/{lib,client,events,worker}.rs`):

- `AcpPreset { id, command, args, npx_package }`: `AGY` (`agy acp`), `CLAUDE` (`claude-agent-acp`, `npx -y @agentclientprotocol/claude-agent-acp`), `CODEX` (`codex-acp`, `npx -y @agentclientprotocol/codex-acp`); lookup via `presets()`, `find_preset`, `preset_for_harness`.
- `connect(preset, cwd)` / `connect_with`: spawns via `AcpAgent::from_args` under tokio, runs `initialize` (`ProtocolVersion::V1`) then `session/new` or `session/load`. Handshake timeout 120 s; prompts have no fixed timeout (cancel via `cancel`). Returns `AcpSession` + `AcpHandshake`.
- `AcpSession`: `prompt`, `cancel`, `reply_permission`, `cancel_permission`, `shutdown`, `handshake`, `stderr_tail`, and `AcpEvent` stream (`Connected` with optional `model`, `ModelChanged`, `TextDelta`, `ThoughtDelta`, `ToolCall`, `ToolCallUpdate`, `Plan`, `Usage`, `PermissionRequest`, `Finished`, `Error`).
- `AcpWorker` (`spawn_acp_worker`): maps `AcpEvent` → `AgentEvent` and mirrors turns into the session log. Persists model from `configOptions` (`category`/`id == "model"`) on `SessionMeta.model`; surfaces `usage_update` as `AgentEvent::ContextUpdated` (headless prints `usage: context=<used>/<size> (reported by <model>)`).

### 2.2 Adapter spawn and environment

- Adapter inherits meerai's environment **including provider credentials** (shell secret scrub is not applied, so adapters can authenticate).
- SDK cannot set child CWD: adapter runs in meerai's process CWD; workspace goes only into `session/new`/`session/load`.
- `initialize` advertises **no** `fs` or `terminal` capability.
- Stderr enters a bounded 200-line in-memory tail (`stderr_tail`, printed by `acp doctor`; no log file or redaction yet). Stdout is protocol traffic only.
- One adapter process per session; killed on exit.

### 2.3 Worker and session record

- `SessionMeta` records `harness: "acp:<preset>"` and `remote_session_id` (`Session::set_remote_session`).
- Logs `TurnStarted`/`UserMessage`/`AssistantMessage`/`TurnEnded`, tool calls/results, and `ApprovalRequested`/`ApprovalDecided`.
- Pre-`Connected` replay updates from `session/load` are drained so the local transcript stays authoritative.
- **Handled `AgentCommand`s:** `SubmitPrompt`, `Cancel`, `Approve`, `Quit`. **Ignored:** `Steer`, `SetModel`, `SetPermissionMode`, `Compact`, `Rewind`, `ApplyAgent`, `ApplySkill`, `Reload`, `SetHooks`, `AnswerQuestion`, `Reset`.

### 2.4 Event mapping (ACP → meerai)

| ACP | meerai |
| --- | --- |
| `agent_message_chunk` | `ItemStarted` / `ItemDelta` text on `AgentMessage` |
| `agent_thought_chunk` | Reasoning item deltas |
| `tool_call` | `ItemStarted { ToolCall }` |
| `tool_call_update` | `ItemCompleted { ToolCall }` (no intermediate `StatusChanged`) |
| `tool_call.content` | Observation text |
| `plan` | `SessionItem::Plan` (started + completed) |
| `session/request_permission` | `ApprovalRequested` (`ApprovalKind::ExternalAgent`) |
| Permission answer | `ApprovalResolved` |
| `usage_update` | `AgentEvent::ContextUpdated` (used/window tokens) |
| `config_option_update` | `AcpEvent::ModelChanged` → `SessionMeta.model` |
| `PromptResponse.stop_reason` | `TurnCompleted` |

Stop reasons: `end_turn` → `Completed`; `cancelled` → `Aborted { User }`; `max_tokens` → `MaxTokens`; `max_turn_requests` → `Completed`; `refusal` → `Failed` ("agent refused"). Every tool call is classified `EffectClass::External`.

### 2.5 Permissions

`session/request_permission` uses the standard approval overlay labeled "external agent permission". Decisions map by option **kind** (`worker.rs`):

| Decision | Option chosen |
| --- | --- |
| `Accept` (`y`/Enter) | `allow_once`; fallback `allow_always` |
| `AcceptForSession` (`a`) | `allow_always`; fallback `allow_once` |
| `Decline` / `DeclineWithReason` (`n`/`r`) | `reject_once`; fallback `reject_always` |
| `Cancel` (Esc) | Cancelled (no option) |

Overlay appears in every mode (`/mode` has no effect). Headless runs decline permission requests. `meerai-acp` has no `meerai-policy` dependency; decisions are advisory in both directions.

### 2.6 CLI, TUI, and Desktop surfaces

| Surface | Behavior |
| --- | --- |
| `meerai --acp` | TUI bound to `agy` (no preset flag). Conflicts with `--agent`/`--skill`; `--mode` ignored with warning |
| `meerai --acp --prompt "..."` | Headless turn through `agy` |
| `meerai acp doctor` | Spawn, `initialize`, print preset, command, protocol, agent, model, `loadSession`, auth, modes, session id, stderr tail |
| TUI `/acp [preset]` | New ACP tab (`agy`, `claude`, `codex`; default `agy`) |
| Desktop `/acp [preset]` & rail menu | New ACP session via `POST /api/sessions` (operator auth + `cwd`) |
| Statusline / Header | `ACP:<preset>` badge; `<preset> (acp[ · <model>])` + `external agent · policy not applied` |
| `plan` mode | Refuses to start ("ACP cannot run in plan mode; the external agent cannot be made read-only") |

### 2.7 Resume and fork

- `--continue`/`--resume <ID>` calls `session/load` if advertised; otherwise silently starts a fresh remote session (local transcript still replays).
- Resuming a non-ACP session with `--acp` fails with a clear error.
- Forking always starts a new remote session (`AcpStart::New`); `Session::fork` does not copy `harness`/`remote_session_id`.

### 2.8 Delegated `acp-run` and Studio pinning

- `acp-run` (`meerai-agents/src/acp_subagent.rs`) accepts `{"agent":"agy"|"claude"|"codex","task":"..."}` plus optional `name` and `dir`/`cwd` (workspace or granted external dir). Registered on top-level native sessions and Hub `implementer` workers (or `HubToolProfile::Full` with `acp-*`/`acp-run` grant); never mounted on native subagents or ACP children. Policy tier: `External` (`plan` denies, `ask` asks, `auto` allows).
- Creates a child session (`parent_session_id`, `harness: acp:<preset>`, `remote_session_id`), emits `SubagentRun` items, returns report + `child_session_id`.
- In `Auto` mode (or after `Allow session`), auto-approves permission requests whose paths stay inside workspace/granted dirs; forwards out-of-root or `Ask`-mode requests to parent overlay as `ApprovalKind::ExternalAgent`.
- Exempt from 120 s `tool_timeout_ms`; enforces its own cap (default 600 s, clamped 30..=3600; cancels, drains 2 s, quits on timeout). No token, grant, or budget rollup.
- **Studio pinning:** specialist workers can be pinned to `agy`/`claude`/`codex` (`studio_worker_configs.acp_preset`, SQLite v24) via **Project Settings → Workers → Configure**. Rejected for `director`, `readonly`, `plan`, and automated `review` subtasks. Studio native sessions do not implicitly mount `acp-run`. See [studio.md](studio.md).

### 2.9 Tests

Unit tests cover presets, pure mappings, and the worker. Live tests require `agy` installed and authenticated:

```sh
cargo test -p meerai-acp --test live_agy -- --ignored
cargo test -p meerai-acp --test live_worker -- --ignored
```

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| User preset catalog (`acp.yml`) | `~/.config/meerai/acp.yml` (user-only; project `acp` ignored) with `command`, `args`, `label`, `env` (`${VAR\|default}`) | Config design |
| More presets | `opencode acp`, `gemini --experimental-acp`, later Cursor/Copilot/Qwen/Kimi/Kiro/Goose/Augment/OpenHands | Preset catalog |
| Resume recap | Labeled recap prompt when adapter lacks `loadSession` | Prompt design |
| Stderr log file | `<session-dir>/acp-stderr.log` via `redact_text` | Redaction seam |
| Tool status deltas | Intermediate `ItemDelta::StatusChanged` on `tool_call_update` | Wire-contract review |
| `fs` capability | Route `fs/read_text_file` through `CodeTools` path guards if ever advertised | Security review |
| M14 — `meerai acp` | Serve meerai as an ACP agent on stdio for editors (§3.1) | ACP kit + Zed smoke |

Non-goals: SDK `Proxy`, MCP-over-ACP, `Conductor`, remote session forks, USD cost accounting, streaming terminal widgets, or claiming meerai policy governs an external process.

### 3.1 M14 (`meerai acp`) planned mapping

| Method | Behavior |
| --- | --- |
| `initialize` | Advertise `loadSession`; no image/audio/embedded context or MCP |
| `session/new` / `session/load` | Create/open session with client `cwd`; replay `replay_from_events` |
| `session/prompt` / `cancel` | Run `MultiTurnAgent`, stream `session/update`, cancel token |
| `session/set_mode` | Map ACP modes to `ApprovalMode` (unknown keeps current + notice) |

Mappings (meerai → ACP): text → `agent_message_chunk`; reasoning → `agent_thought_chunk`; `ToolCall` → `tool_call`/`tool_call_update`; `FileChange` → `diff`; `ApprovalRequested` → `session/request_permission` (turn grant maps to `allow_once`); `UsageUpdated` → `usage_update` (no cost); `TurnCompleted` → stop reason.

## 4. Reference: protocol summary

Checked against ACP v1 and `agent-client-protocol` 5.3.0 (Apache-2.0; meerai pins Rust 1.100): JSON-RPC 2.0 UTF-8 over stdio (ndjson; logs on stderr only); absolute paths, 1-based lines, `camelCase` keys, `snake_case` discriminators, `_meta` / `_`-prefixed extensions.

- **Client → agent:** `initialize`, `session/new`, `session/load`, `session/prompt`, `session/set_mode`, `session/cancel`.
- **Agent → client:** `session/update` (`agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update`, `plan`, `current_mode_update`, `usage_update`), `session/request_permission` (`allow_once`/`allow_always`/`reject_once`/`reject_always`, advisory), optional `fs/*`, `terminal/*`, `elicitation/create`.
- **Stop reasons:** `end_turn`, `max_tokens`, `max_turn_requests`, `refusal`, `cancelled`.

## 5. Trust boundary

- **Guaranteed:** well-formed message stream + version handshake, UI-visible permission request signal, cancellation.
- **Not guaranteed:** denial obedience (advisory), meerai `permissions`/`plan`/path guards/redaction/`ExecutionWorld`, workspace confinement (inherits CWD and credentials), truthfulness of reported tools, or any OS sandbox.
- **Enforced rules:** badge + header warning, no `fs`/`terminal` capabilities advertised, `plan` mode hard-refused, credential inheritance documented, `acp-run` treated as external delegation. Residual risks: [threat-model.md](threat-model.md) §5.

## 6. Open questions & references

Open: (1) surface `AcpEvent::Usage` or drop unused paths; (2) silent fresh remote session vs recap prompt on non-`loadSession` resume; (3) multi-adapter-per-session map if demand appears.

- ACP spec: <https://agentclientprotocol.com/protocol/v1/overview> · [prompt-turn](https://agentclientprotocol.com/protocol/v1/prompt-turn) · [tool-calls](https://agentclientprotocol.com/protocol/v1/tool-calls) · [security](https://agentclientprotocol.com/protocol/v1/security) · [transports](https://agentclientprotocol.com/protocol/v1/transports) · [agents](https://agentclientprotocol.com/get-started/agents)
- Rust SDK: <https://github.com/agentclientprotocol/rust-sdk>
- Adapters: [Antigravity CLI ACP](https://antigravity.google/docs/cli/acp) · [OpenCode ACP](https://opencode.ai/docs/cli/acp/)
