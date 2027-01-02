# Studio ACP Coordinators (Phase 2 Plan)

| | |
| --- | --- |
| **Status** | Proposed (Phase 2 follow-up after Phase 1 native `Coordinator` profile) |
| **Scope** | `crates/meerai-acp`, `crates/meerai-daemon`, `crates/meerai-studio`, `meerai-desktop/` |
| **Related** | [studio.md](studio.md) · [acp.md](acp.md) · [threat-model.md](threat-model.md) |

## 1. Objective

Enable external ACP agent presets (`agy`, `claude`, `codex`) as an opt-in backend for Studio's non-coding **Coordinator** roles (`director` and `product-manager`) while preserving:

1. Access to Studio Board and read-only inspection tools (`studio-*`).
2. Access to Option C read-only subagents (`explore`, `research`, `plan`, `review`, and `studio:<role_id>` specialist consultations).
3. Defense-in-depth non-coding guardrails with visible workspace mutation detection and rollback.

## 2. Why Raw ACP + `git diff` Alone Is Insufficient

Phase 1 keeps `director`, `product-manager`, and `StudioToolProfile::Coordinator` on the native MeerAI engine because raw ACP sessions have four gaps:

- **No `studio-*` tools:** `crates/meerai-acp/src/client.rs` sends no `mcpServers` in `session/new`. External ACP agents cannot create Initiatives, Epics, Change Requests, handoffs, or orchestrate workers.
- **No Option C Studio subagents:** ACP agents run their own internal subagents, not MeerAI's `SubagentToolset`. They cannot consult active Studio roles with `CONSTITUTION.md`, `studio/prompts/<role_id>.md`, Studio tier routing, or Studio budget tracking.
- **Late and partial mutation detection:** `git diff` runs after a turn completes and misses shell side effects (network calls, package installs, out-of-repo writes, or gitignored file edits).
- **Ignored interactive commands:** As documented in [acp.md](acp.md), `AcpWorker` ignores `AnswerQuestion` (`question-ask`), `ApplySkill`, `Compact`, and `Steer`.

## 3. Target Architecture

```mermaid
flowchart LR
    Operator["Operator (meerai-desktop)"] -->|"HTTP / SSE"| Daemon["meerai daemon"]
    Daemon -->|"pre-turn snapshot & post-turn diff"| Studio["meerai-studio"]
    Daemon -->|"per-session loopback MCP<br/>(bearer token, role-scoped)"| AcpMcp["Studio Coordinator MCP Bridge"]
    Studio --> Acp["meerai-acp (session/new mcpServers)"]
    Acp --> External["External ACP Process<br/>(agy / claude / codex)"]
    External -->|"MCP JSON-RPC (loopback)"| AcpMcp
    AcpMcp -->|"Board / read-only inspectors /<br/>Option C subagent proxy"| Studio
    External -.->|"session/request_permission<br/>(write/shell auto-denied)"| Acp
```

### 3.1 Scoped Loopback Studio MCP Bridge
- On Coordinator ACP session start, `meerai-daemon` exposes a short-lived loopback MCP endpoint authenticated with a per-session random bearer token.
- The exposed tool list mirrors the exact `StudioToolset` filter for the caller's role (`director` or `product-manager` under `Coordinator` profile):
  - **Director:** Initiatives, `CONSTITUTION.md` reads, `studio-migrate_project`, `studio-handoff_to_pm`, Board read, read-only inspectors.
  - **Product Manager:** Epics, CRs, subtasks, execution orchestration, Board read, read-only inspectors.
  - **Both:** A `studio_consult_subagent` proxy tool that invokes MeerAI's read-only Option C subagents (`explore`, `research`, `plan`, `review`, `studio:<role_id>`) inside the daemon, enforcing Studio tier routing, read-only `StudioToolset`, and role/project cost caps.
- Pass the loopback MCP server descriptor in `meerai-acp` `session/new` (`mcpServers`). Destroy the token and route when the session ends.

### 3.2 Defense-in-Depth Non-Coding Guardrails
1. **Permission auto-deny (`session/request_permission`):**
   - In Coordinator ACP mode, attach a permission filter hook in `meerai-acp` that automatically selects `reject_once` / `reject_always` for external write, edit, delete, and shell permission requests while allowing read requests and calls to the loopback Studio MCP server.
   - Surface denied attempts in the Studio chat transcript so the operator sees when the external agent tried to edit or run shell commands.
2. **Pre/post-turn workspace diff guard:**
   - Before each Coordinator ACP turn, capture a baseline snapshot using `git status --porcelain=v1 -uall` and a shadow-git checkpoint (via `meerai-host::checkpoints`).
   - Exclude Studio-managed metadata updates made through the MCP bridge (`studio/plan.json`, `studio/reviews.json`, `studio/history/**`).
   - After the turn completes, diff working-tree state against the pre-turn baseline.
   - If unexpected tracked or untracked workspace files were created or modified:
     - Mark the turn outcome with a `coordinator_mutation_detected` warning.
     - List the changed paths in Studio chat and emit an alert event.
     - Offer one-click rollback to the pre-turn shadow-git checkpoint (requires explicit operator confirmation).

## 4. Security & Trust Boundary

Per [threat-model.md](threat-model.md) and [acp.md](acp.md):

- **External ACP processes keep their own policy.** They are **not** a sandbox.
- Auto-denying `session/request_permission` and validating post-turn diffs are **best-effort guardrails**, not hard isolation. An external ACP binary may execute actions without asking for permission or modify files outside the workspace.
- Because of this residual risk, ACP Coordinator mode must be strictly **opt-in** per role, display an explicit non-sandbox disclosure in Project Settings and chat headers, and never inherit `allow` rules from project files.
- Do not enable `allow_all` network or expose credentials unrelated to the ACP adapter.

## 5. Planned Crate & UI Rollout

| Step | Crate / Layer | Changes |
| --- | --- | --- |
| 1 | `crates/meerai-acp` | Forward `mcpServers` in `session/new` / `session/load`. Add an optional permission-policy hook (`Allow`, `Deny`, `Prompt`) evaluated before forwarding `ApprovalRequested`. |
| 2 | `crates/meerai-daemon` | Host a per-session loopback Studio Coordinator MCP endpoint (`/api/studio/internal/mcp/:token`) reusing `StudioToolset` filtering and `SubagentToolset` execution. Tear down token on session exit or daemon shutdown. |
| 3 | `crates/meerai-studio` | Add an opt-in operator setting for Coordinator ACP (`validate_worker_acp_config` gated behind explicit flag). Wrap ACP Coordinator turns with pre-turn shadow-git checkpoint + post-turn diff validation + rollback endpoint. |
| 4 | `meerai-desktop/` | Re-enable ACP selector for `director` / `product-manager` only behind the explicit opt-in toggle. Display the non-sandbox warning badge, denied-permission notices, and a one-click rollback banner on `coordinator_mutation_detected`. |

## 6. Verification Criteria

- Unit/integration test confirming the loopback MCP bridge rejects missing/expired tokens and enforces identical tool denial rules as native `StudioToolset` for `director` and `product-manager`.
- Unit test confirming `studio_consult_subagent` blocks `build`/`general` and records subagent cost against Studio's budget ledger.
- Unit test confirming the permission hook auto-rejects write/edit/shell permission requests in Coordinator ACP mode.
- Integration test confirming the pre/post-turn diff guard ignores changes to `studio/plan.json` via MCP, detects unexpected writes to `src/`, surfaces the modified path list, and restores cleanly from the pre-turn checkpoint.
- Manual live test with `agy`, `claude`, and `codex` presets verifying Initiative creation, `studio-handoff_to_pm`, Epic/CR planning, and denied edit attempts.
