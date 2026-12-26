# Studio (Idea-to-Product Multi-Project AI Studio Platform)

Specifies **Studio** (`RuntimeProfile::Studio`, `DesktopAppMode.studio`) — the third isolated runtime mode alongside **Agent** and **Hub**: a local-first, multi-project **Idea-to-Product AI Studio Platform** built inside `meerai-desktop` and `meerai daemon`. Operators take a product from an initial idea to shipped assets, code, and builds across five flagship studios (**Game**, **Video & NLE**, **Audio & DAW**, **Design**, and **Dev**) plus extensible blueprints (**Motion Graphics**, **3D Product / Spatial**, **Comic / Story**, **Courses / Docs**, and **Custom / Composable Hybrid**).

| | |
| --- | --- |
| **Status** | Implemented (Kernel Phases 1–9 + Studio v2 Platform Phases 1–4 complete; verified on 2026-12-25) |
| **Audience** | Maintainers of `meerai-host`, `meerai-policy`, `meerai-engine`, `meerai-store`, `meerai-protocol`, `meerai-mcp`, `meerai-studio-core`, `meerai-studio-render`, `meerai-studio-physics`, `meerai-studio`, `meerai-daemon`, `meerai-cli`, `meerai-desktop`, and security reviewers |
| **Scope** | `crates/meerai-host`, `crates/meerai-policy`, `crates/meerai-engine`, `crates/meerai-store`, `crates/meerai-protocol`, `crates/meerai-mcp`, `crates/meerai-studio-core`, `crates/meerai-studio-render`, `crates/meerai-studio-physics`, `crates/meerai-studio`, `crates/meerai-daemon`, `meerai-cli`, `meerai-desktop/`, `scripts/check-crate-boundaries.py`, `docs/` |
| **Related** | [studio-workers.md](studio-workers.md) · [architecture.md](architecture.md) · [hub.md](hub.md) · [agent-vs-hub.md](agent-vs-hub.md) · [threat-model.md](threat-model.md) · [harness-spec.md](harness-spec.md) · [prompt-registry.md](prompt-registry.md) · [design-tokens.md](design-tokens.md) · [../meerai-desktop/DESIGNS.md](../meerai-desktop/DESIGNS.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Overview

Creators, designers, game developers, and AI engineers routinely switch between disconnected AI generators, video editors, DAWs, design tools, 3D DCCs, prompt playgrounds, eval dashboards, and code editors. Every handoff breaks style consistency, asset provenance, cost visibility, and code traceability. **Studio** unifies interactive product creation under one **Multi-Project Kernel**, **five shared super-engines**, enforced multi-LLM worker governance, durable multi-thread collaboration, and lightweight project management.

### Strict Profile & Crate Isolation

- **Agent** (`Cmd+1` / `Alt+1`): *"Code & chat in one workspace"*
- **Hub** (`Cmd+2` / `Alt+2`): *"Automate teams, schedules & channels"* ([hub.md](hub.md))
- **Studio** (`Cmd+3` / `Alt+3`): *"Orchestrate games, video, audio, design & dev"*

`RuntimeProfile::Studio` keeps separate config (`<config_dir>/meerai/studio/`), data and SQLite DB (`<data_dir>/meerai/studio/meerai.db`, `MEERAI_STUDIO_DB_PATH`), and vault passphrase env (`MEERAI_STUDIO_VAULT_PASSPHRASE`). `scripts/check-crate-boundaries.py` enforces mutual `FORBID` edges between `meerai-hub` and `meerai-studio*`, and forbids `meerai-studio*` in `meerai-tui`. Shared plumbing (shadow-git checkpoints, isolated git worktrees, diffing, and session policy enforcement) lives in neutral lower crates (`meerai-host`, `meerai-engine`).

### Five Shared Super-Engines

1. **Universal Non-Linear Timeline & Sequencer (`meerai-studio-core::timeline`)** — powers Video NLE, Audio DAW, Animation/Spine/Cutscene timelines, and programmatic Motion Graphics (`Motion Canvas` / `Remotion`).
2. **Universal Spatial Canvas & Preview Stage (`meerai-studio-render` + Preview Web App)** — pure-Rust z-buffered GLB/OBJ mesh turntable rasterizer, `.glb`/`.obj`/`.ply`/`.spz` inspection, `naga`-backed WGSL/GLSL validation, plus the offline WebGL2 browser Preview Web App with PBR shading, GLTF hierarchy/material/animation inspection, and progressive Monte Carlo path-tracing preview.
3. **Universal Node Graph Engine (`meerai-studio-core::graph`)** — powers AI Dev Agent/RAG/A2A workflows, Game Animation State Machines, `dotLottie v2` state machines, Narrative/Dialogue/Quest graphs, and Screen flows.
4. **Universal Multimodal Review, Visual Diff & Evaluation Lab** — 11 anchored review pin kinds, RGBA8 Pixel-Diff Heatmap, K-weighted ITU-R BS.1770-4 Audio LUFS + oversampled true-peak analysis, OpenTelemetry GenAI traces, and Promptfoo-compatible eval matrices.
5. **Universal Exporter, Renderer & Codegen Bridge** — Three.js WebGPU/TSL/Rapier/Canvas-UI, real opt-in `.meerai/bin/ffmpeg` filtergraph builder/runner + OpenTimelineIO (`.otio`), offline stereo WAV bounce + per-track stems (zero GPL linking), W3C DTCG `2025.10` tokens + multi-target UI codegen, and typed AI SDK exports.

## 2. Implemented Architecture & Contracts

### 2.1 System Architecture

```mermaid
flowchart LR
    Desktop["meerai-desktop (Split Chat + Stage, Board, Changes, Project Settings, PTY)"]
    Daemon["meerai daemon (/api/studio/* + SSE events)"]
    Studio["crates/meerai-studio (Threads, Collaboration, CRs, Milestones, Watcher, StudioToolset)"]
    Engine["crates/meerai-engine (RuntimeProfile::Studio + StudioToolsetSlot + Workspace Reload)"]
    Host["crates/meerai-host (checkpoints, worktree, diff, SessionOpener, SessionRegistry)"]
    Store["crates/meerai-store (SQLite v22: Registry + Threads + Jobs + Index + Policies)"]
    StudioCore["crates/meerai-studio-core (Kernel, Timeline, Graph, Diff, Game, Video, Audio, Design, AI Dev)"]
    Physics["crates/meerai-studio-physics (rapier3d / rapier2d)"]
    Render["crates/meerai-studio-render (wgpu PBR + 3DGS + vello, opt-in)"]
    PtyHost["Local PTY / Host Process (Playtest & Terminal, non-sandboxed)"]

    Desktop -->|"HTTP/SSE"| Daemon
    Daemon --> Studio
    Studio --> StudioCore
    Studio --> Physics
    Studio --> Engine
    Studio --> Host
    Studio --> Store
    Studio -.->|"optional"| Render
    Engine --> Host
    Desktop -.->|"explicit confirm"| PtyHost
```

### 2.2 Crate Topology & Neutral Sharing

| Crate | Responsibility |
| --- | --- |
| `crates/meerai-studio-core` | Kernel (`studio.jsonc`, blueprints, `CONSTITUTION.md`, limits, JSONC stripper), `timeline`, `graph`, `diff`, `game` (clean-room Spine 4.2 with animation keyframes/Bezier/stepped + 2-bone IK, sprite, atlas, screens, real-asset Three.js codegen), `video` (`nle`, `otio`, `subtitles`, `lut`, `motion` with spring/Bezier keyframes & SVG renderer), `audio` (`wav`, `daw` with fades, ripple-cut crossfades, 3-band EQ, limiter, stem bounce, K-weighted LUFS + oversampled dBTP `analysis`), `design` (`tokens` DTCG `2025.10`, `audit`, `codegen`), `ai_dev` (`prompt`, `eval`, `otel`, `a2a`, `mcp_apps`, `sdk`), and `extended` (`comic`, `course`, pixel diff). |
| `crates/meerai-studio-physics` | Pure-Rust deterministic rigid-body solver (`.physics.json` parity with `@dimforge/rapier*-compat`): quaternion rotation, all 6 Box/Sphere/Capsule collision pairs, sequential impulse restitution/friction, collision layer masks, Fixed/Distance/Revolute/Spring joints, and exact shape raycasts. |
| `crates/meerai-studio-render` | Pure-Rust GLB/OBJ mesh geometry extraction, z-buffered 6-angle turntable rasterizer, `.glb`/`.obj`/`.ply`/`.spz` metadata inspection, and `naga`-backed WGSL/GLSL shader validator (out of default CLI and `meerai-tui`). |
| `crates/meerai-studio` | Multi-project registry, `chat.rs` (durable threads & Needs Review), `workers.rs` (governance, Constitution prompt diff/apply, custom roles/tools/skills, background jobs), `toolset.rs` (module-filtered `LazyToolset` + 8 Director/handoff tools), `change_requests.rs` (Milestones, CRs, Pin-to-CR, hybrid checkpoint/worktree execution), `watcher.rs` (debounced watcher + `manifest.budgets`), `git_changes.rs`, `checkpoints.rs`, `mcp.rs` (global/project + custom `.meerai/mcp.json`), `indexer.rs`, `links.rs`, `reviews.rs`, `ai_dev.rs`, `game.rs`, `video.rs`, `audio.rs`, `design.rs`. |
| `crates/meerai-host` | Neutral shared `checkpoints.rs` (shadow-git create/list/diff/restore), `worktree.rs` (isolated git worktrees with conflict detection and safety checkpoints), `diff.rs` (Git status/diff/stage/unstage/scoped commit), and `SessionOpener` (`create_studio_session`, `open_studio_session`, `complete_prompt`). |
| `crates/meerai-engine` | `boot_studio_runtime`, `StudioToolsetSlot`, `EngineStudioPolicy` / `EngineStudioToolProfile` enforced in `PolicyEngine` (with `Deny */*` placed before allowlisted `Ask <server>/*` for `last_matching_rule` semantics), workspace `.meerai/skills/`, `.meerai/tools/*.yml`, and trust-gated `.meerai/hooks.json` reload for Studio sessions. |
| `crates/meerai-protocol` | Serde-only (`no serde_json` prod dep) DTOs and `StudioSseEvent` variants in `src/studio.rs` and shared `src/checkpoints.rs`. |
| `crates/meerai-mcp` | Reserves `"studio"` in `RESERVED_SERVER_NAMES` so external MCP servers cannot collide with `studio-*`. |

### 2.3 SQLite Schema (`v22`) & Git-Tracked Working State

- **SQLite `v22` (machine-local registry, runtime & derived index, `crates/meerai-store/src/migrations/v22.sql`):**
  - `studio_projects` (includes `project_max_cost_usd`, `role_tier_models_json`, `constitution_version`, operator-owned `network_policy_json`: `deny`, `allowlist`, or `allow_all`, and operator-owned `automation_policy_json`: `autonomous` / `review_only` / `manual`, `auto_commit`, `max_review_rounds` 1–10, `reviewer_role`), `studio_project_links`, `studio_worker_configs`, `studio_assets`, `studio_asset_edges`, `studio_generation_jobs` (with boot-time `running` -> `interrupted` recovery), `studio_eval_runs`, `studio_snapshots` (with `checkpoint_id`), `studio_playtest_runs`, `studio_threads` (`director`, `direct_worker`, `change_request` with durable `session_id` and lazy reopen), and `studio_permission_requests` (deduplicated pending worker requests for `network`, `binary`, and `mcp`).
- **Git-Tracked Project State (`crates/meerai-studio/src/board_store.rs`):**
  - `studio/plan.json` is the authoritative store for milestones, Change Requests/tickets, `sort_order`, and embedded subtasks/progress (`output_paths`, `handoff_note`, `cost_usd`, `kind`, `review_outcome`, statuses, `review_round`, `last_review_verdict`, `last_review_summary`). Machine-local IDs (`projectId`, `worktreePath`, `baseCheckpointId`, `headCheckpointId`, `threadId`, `jobId`, `commitSha`) are omitted so repositories stay portable across machines and saving `commitSha` never re-dirties `studio/plan.json`.
  - `studio/reviews.json` is the authoritative store for anchored review pins and embedded comments (omitting `projectId` and `sessionId`).
  - `.meerai/board-runtime.json` (gitignored) stores machine-local runtime pointers (`worktreePath`, `baseCheckpointId`, `headCheckpointId`, `threadId`, `jobId`) and is pruned automatically when tickets/subtasks are deleted or reverted.
  - The workspace watcher ignores `.meerai/board-runtime.json` and emits `MilestoneUpdated`, `ChangeRequestUpdated`, or `ReviewUpdated` SSE events when `studio/plan.json` or `studio/reviews.json` changes on disk (for example after `git pull`).
- **Visible Project Layout:** Projects use clean top-level directories (`studio.jsonc`, `CONSTITUTION.md`, `src/`, `assets/`, `studio/roles/`, `studio/prompts/`, `studio/renders/`, `studio/plan.json`, `studio/reviews.json`, `docs/`, including generated `docs/WORKERS_GUIDE.md`). `threejs_webgpu` projects scaffold a runnable Vite + Three.js starter (`package.json`, `index.html`, `src/main.ts`). Newly scaffolded projects write `.gitignore` (ignoring `.meerai/bin/`, `.meerai/tmp/`, `.meerai/board-runtime.json`, `.meerai/checkpoints/`, `.meerai/notifications.jsonc`, and `studio/proxies/`), add `.gitkeep` to empty directories, and initialize a Git repository in-process via `git2` (using optional Git author name/email or global Git config defaults, with no external `git` binary required) with an initial commit when not already inside a Git repository. Hub and Studio share the same `git2`-backed initialization, checkpoint, and worktree helpers in `meerai-host`, plus the shared `GitAuthorFields` Desktop widget.

### 2.4 Governance, Collaboration & Extensibility

- **Agentic Studio Operating Mode (Blender-Optional, Three.js-Native):** Studio workers run autonomously with `approval_mode = "auto"` by default and `STUDIO_AGENTIC_CHARTER` (registered in `crates/meerai-core/src/prompt.rs`) instructing them to use code, shell (`code-shell`, `sac-*`, `custom-*` allowed in both `Creative` and `Full` profiles), procedural Three.js/GLTFExporter geometry, SVG/Canvas 2D assets, WGSL/TSL shaders, audio/DSP scripts, and `studio_*` tools. External DCC MCPs (`blender`, `aseprite`, `comfyui`, etc.) are strictly optional and are never pre-selected or required to ship deliverables. Explicit `ask`/`plan` overrides, `tool_profile` denies, path guards, sensitive-file rules, and per-worker / `project_max_cost_usd` budget caps remain enforced.
- **Persistent Multi-Thread Chat & Needs Review:** Switching roles on an empty unstarted thread updates the thread in place (`PATCH /api/studio/projects/:id/threads/:tid`); switching roles on a thread with an active session opens a new thread. Restarting `meerai daemon` preserves threads. The Studio composer displays live Approval Mode (`Auto` / `Ask` / `Plan`) and Worker Role chips; switching approval mode persists to the worker config and syncs live open sessions. `AgentEvent::ApprovalRequested` and `AgentEvent::QuestionAsked` from both chat threads and background jobs emit `StudioSseEvent` frames and surface in inline thread cards plus the right **Needs Review** drawer.
- **Automated Reviewer Loop & Scoped Auto-Commit:** When all implementation/fix subtasks finish on a Change Request, Studio checks the operator-owned `automation_policy_json` (default: `autonomous`, `auto_commit = true`, `max_review_rounds = 3`, `reviewer_role = "critic-qa"`). In `autonomous` and `review_only` modes, Studio dispatches a `review` subtask using `studio_diff_change_request` and `studio_submit_cr_review` (both allowed in `readonly`). `request_changes` dispatches a `fix` subtask up to `max_review_rounds`, then escalates to human Needs Review (`escalated`). `approve` in `autonomous` mode applies the ticket and commits only the files touched by that ticket (plus `studio/plan.json`) using an isolated in-memory Git index in `meerai-host::diff::commit_workspace_changes`, leaving unrelated staged or unstaged edits untouched, and stores `commitSha` in `.meerai/board-runtime.json`. Reviewer failures, unparseable verdicts, and apply conflicts escalate safely to human Needs Review. On daemon boot (`boot_studio_runtime`) and project open (`POST /api/studio/projects/open`), `resume_active_change_requests` auto-resumes interrupted `in_progress` subtasks from their prior session and modified files, auto-resumes or starts AI review for unreviewed `in_review` tickets (never retrying `escalated` tickets), auto-applies `approved` tickets in `autonomous` mode, and drains ready `queued` tickets.
- **`StudioToolset` (Lazy-wrapped, module-filtered):** Includes `studio_read_constitution`, `studio_checkpoint_*`, creative/build tools (`studio_generate_media` with OpenAI-compatible/generic provider execution or procedural fallback guidance, `studio_inspect_3d` for `.glb`/`.obj`/`.ply`/`.spz`, `studio_validate_shader` for `naga`-backed WGSL/GLSL and `.vfx.json` validation, `studio_migrate_project` for safe versioned project upgrades with checkpoints and LLM merge guidance (Director runs a read-only preliminary migration check on the first interactive turn of a session and auto-runs `studio_migrate_project` when an upgrade is pending, with zero overhead on up-to-date projects), `studio_browser_probe` for loopback-only native Rust Chrome CDP screenshots/diagnostics/state probing, `studio_list_snapshots`, `studio_capture_turntable` for 6-angle 3D turntable renders under `studio/renders/`, `studio_apply_codegen` generating real asset-backed Three.js modules, `studio_pack_atlas`), Board/Product Manager tools (`studio_list_board`, `studio_create_milestone`, `studio_update_milestone`, `studio_update_change_request`), `studio_diff_change_request` / `studio_submit_cr_review` (allowed in `readonly`), and 8 Director/handoff tools: `studio_plan_change_request`, `studio_assign_worker` (passes `worktree_path`), `studio_check_worker`, `studio_message_worker`, `studio_request_qa`, `studio_publish_deliverable`, `studio_handoff`, and `studio_escalate` (creates a Blocker review pin). `readonly` QA roles can emit `studio_create_review` pins and `studio_submit_cr_review` verdicts without mutating project files.
- **Prompt-Driven Constitution:** `POST /api/studio/projects/:id/constitution/propose` uses `propose_constitution_update_with_llm` (via `SessionOpener::complete_prompt` with structured fallback) to return a unified diff and `base_sha256`. Applying takes an automatic pre-constitution checkpoint, writes atomically, returns `409 Conflict` on stale SHA, increments `constitution_version`, and emits `ConstitutionUpdated`.
- **Extensibility:**
  - Studio provider vault mirrors Hub: `llama-cpp` server/config/HF download, `resetVault`, `ProvidersUpdated` SSE forwarding, and encrypted Creative Media Providers CRUD (`/api/studio/media-providers`).
  - Global and project MCP scopes; custom-named `.meerai/mcp.json` servers merged into `list_mcp_catalog`; config delete and reconnect routes.
  - Project role prompt overrides (`studio/prompts/<role_id>.md`), custom roles (`studio/roles/<role_id>.yml`), custom workspace tools (`.meerai/tools/<id>.yml`), unified read-only workspace skills discovery (`.meerai/skills`, `.agents/skills`, `.claude/skills`, symlinks skipped, screened `skill_index` injected into Studio system prompts with 8 KiB cap), and 16 module-filtered built-in progressive-disclosure Studio craft skills with embedded references (`studio-world-direction`, `studio-shader-craft`, `studio-cinematic-threejs`, `studio-pixel-lighting`, `studio-explainer-video`, `studio-gameplay-systems`, `studio-3d-modeling`, `studio-physics-sim`, `studio-character-animation`, `studio-motion-graphics`, `studio-path-tracing`, `studio-video-editing`, `studio-sound-mixing`, `studio-game-ui`, `studio-3d-debug-profiler`, `studio-qa-release`, shadowable under `.meerai/skills/<id>/SKILL.md`).
  - Studio chat slash commands and skill invocation: `/new [prompt]`, `/compact [focus]`, `/cancel`, `/reset` (confirmed), `/delete` (confirmed), `/mode <ask|auto|plan>`, `/role <role_id>`, `/model`, `/skill <id> [prompt]`, `/skills`, and `/help`, plus cursor-aware `/` and `@` autocomplete (`@skill/<id>` and project files/assets). Inline `@skill/<id>` mentions apply the skill before sending and preserve the raw message as `display`.

### 2.5 Hybrid Execution, Watcher, Git Diff & Real Domain Execution

- **Hybrid CR Execution:** Single-worker edits, creative edits, and non-Git folders use `checkpoint_direct` (shadow-git checkpoints via `meerai-host::checkpoints`). Git-backed parallel CRs use `git_worktree` (`<studio_data_dir>/worktrees/<cr_id>` via `meerai-host::worktree`), diffing independently and applying with pre/post safety checkpoints and `409 Conflict` on overlapping uncommitted workspace edits.
- **Pin-to-CR Loop:** `POST /api/studio/projects/:id/change-requests/from-review/:rid` converts an anchored review pin into a Change Request carrying asset ID, anchor kind, severity, and review ID.
- **Debounced File Watcher & Budgets:** Pure-`tokio` debounced project watcher detects added/modified/removed files, reindexes assets, validates `manifest.budgets` (`max_asset_bytes` and `max_texture_px`) recording structured warning diagnostics on `studio_assets.diagnostics_json`, and emits `StudioEvent::WorkspaceChanged`.
- **Working Tree Git `Changes`:** `GET /changes`, `GET /changes/diff`, `POST /changes/stage`, and `POST /changes/commit` wrap neutral `meerai_host::diff` with path traversal guards (shared with Hub). Visual media captures (`studio_snapshots`) remain Studio-only and link to shared `checkpoint_id` values.
- **Real Prompt Arena & Eval Runner:** `SessionOpener::complete_prompt` calls `ProviderStreamer` directly when explicit `mock_output` is not supplied, recording real TTFT, latency, token counts, cache reads, and cost (failing cleanly instead of echoing mock text when no provider is configured).
- **Real Supervised Playtest Process:** Operator-confirmed `POST /playtest/start` spawns a real OS child process in `project.root_path` with a 500-line stdout/stderr ring buffer exposed at `GET /playtest/:run_id/logs`, explicitly labeled non-sandboxed, and killed on stop or project deletion.

### 2.6 `/api/studio/*` Route Groups

| Group | Endpoints |
| --- | --- |
| **Projects & Files** | `GET /templates`, `GET/POST /projects`, `POST /projects/open`, `GET/PATCH/DELETE /projects/:id`, `GET/PUT /projects/:id/manifest`, `PUT /projects/:id/modules`, `PUT /projects/:id/defaults`, `GET /projects/:id/files`, `GET /projects/:id/files/read`, `POST /projects/:id/reindex`, `GET /projects/:id/assets`, `GET /projects/:id/assets/:aid/file`, `GET /projects/:id/shaders/:aid/validate`, `GET /projects/:id/preview`, `GET /projects/:id/graph` |
| **Threads & Needs Review** | `GET/POST /projects/:id/threads`, `GET/PATCH/DELETE /projects/:id/threads/:tid`, `POST .../prompt` (supports `display`), `POST .../apply-skill`, `POST .../cancel`, `POST .../approve`, `POST .../answer`, `POST /projects/:id/chat/apply-skill`, `GET /projects/:id/needs-review`, `POST /projects/:id/sessions/:sid/{approve,answer}` |
| **Milestones & CRs** | `GET/POST /projects/:id/milestones`, `PATCH/DELETE /projects/:id/milestones/:mid`, `GET/POST /projects/:id/change-requests`, `GET/PATCH/DELETE /projects/:id/change-requests/:cr_id`, `POST .../from-review/:rid`, `POST .../execute`, `GET .../diff`, `POST .../review`, `POST .../apply` (optional `{ "commit": true }`), `POST .../request-changes` |
| **Checkpoints & Changes** | `GET/POST /projects/:id/checkpoints`, `GET .../checkpoints/:cid/diff`, `POST .../checkpoints/:cid/restore`, `GET /projects/:id/changes`, `GET /projects/:id/changes/diff`, `POST /projects/:id/changes/stage`, `POST /projects/:id/changes/commit` |
| **Governance, Roles, Tools, Network & Binaries** | `GET/PUT /projects/:id/constitution`, `POST /projects/:id/constitution/propose`, `PUT /projects/:id/governance`, `GET/PUT /projects/:id/automation`, `GET/PUT /projects/:id/workers/:role_id/instructions`, `POST/DELETE /projects/:id/roles`, `GET/POST/DELETE /projects/:id/tools`, `GET /projects/:id/skills`, `GET/PUT /projects/:id/network`, `GET /projects/:id/binaries`, `POST /projects/:id/binaries/:binary_id/install`, `DELETE /projects/:id/binaries/:binary_id`, `GET /projects/:id/permissions`, `POST /projects/:id/permissions/:req_id/decide` |
| **Providers & MCP** | `/providers/*` (incl. `llama-cpp`, `hf`, `copy-from-agent`, `reset-vault`), `GET/POST/DELETE /media-providers`, `GET /mcp/catalog`, `PUT/DELETE /mcp/:server/config`, `POST /mcp/:server/reconnect` |
| **Playtest & Domain** | `GET /browser/status`, `POST /browser/install`, `POST /projects/:id/browser/probe`, `POST /projects/:id/playtest/{start,stop}`, `GET /projects/:id/playtest/:run_id/logs`, plus `/ai-dev/*`, `/design/*`, `/audio/*`, `/timeline/*`, `/game/*`, `/snapshots/*`, `/reviews/*`, `/links/*` |
| **SSE Stream** | `GET /api/studio/events` (`ThreadUpdated`, `ChatDelta`, `ChatToolCall`, `ApprovalRequested`, `QuestionRequested`, `PermissionRequested`, `PermissionUpdated`, `ConstitutionUpdated`, `ChangeRequestUpdated`, `MilestoneUpdated`, `CheckpointCreated`, `WorkspaceChanged`, `ProvidersUpdated`, `JobUpdated`, `AssetIndexed`, `AssetRemoved`, `ReviewCreated`, `ReviewUpdated`) |

## 3. Desktop UI/UX Architecture (`meerai-desktop/`)

Aligned with [`../meerai-desktop/DESIGNS.md`](../meerai-desktop/DESIGNS.md):

- **Hub-Aligned Left Rail:** Shows `New project` at the top, then `Projects` (with `+` menu for New / Open folder). Project-scoped controls sit **below `Projects`** under the active project name: `Chat`, `Board`, `Git Changes` (each with a `+` button and scoped session list), `Project Settings` (App-Settings-aligned `SplitModalShell` with search, grouped nav, `SettingsPageHeader`, and `SettingsGroup` cards), and the `Files` / `Assets` / `Tools` explorer segmented control (flat Title Case module groups with no `STUDIO LAB` wrapper or duplicate Workspace rows).
- **Full-Width Stage with Resizable Multi-Session Chat:** `Board`, `Git Changes`, and other stage views open full-width without Chat by default. Users can toggle Chat on via the header button (`studio-split-desk-toggle`), docking Stage on the left and a drag-resizable Chat pane (`ResizablePane`) on the right by default with a swap button (`studio-chat-side-toggle`) to place Chat on the left (`>= 900px` split / `< 900px` `Stage` / `Chat` toggle). Sessions for `Chat`, `Board`, and `Git Changes` are scoped and managed in the left sidebar.
- **Idea-First Onboarding:** Empty Studio state (`IdeaOnboardingView`) provides **Start from an Idea** (1–3 sentence pitch, studio preset, folder picker, optional Kickoff seeding `constitution.md` and starter `Foundation` / `Playable Slice` milestones), **Open Existing Folder**, and **Browse Templates**.
- **Agent-Style Tabbed Right Drawer:** Uses the shared `DrawerTabBar` (`lib/ui/widgets/drawer_tab_bar.dart`) with openable/closeable tabs (`Review`, `Files` using the shared `WorkspaceFilesPanel`, `Workers & Models` toggled from the chat composer, `Project`, `Terminal`, plus `+` New Tab launcher and `More` menu). Terminals stay mounted across tab switches and support multiple tabs. Quoted files and directories in chat transcripts open directly in the `Files` drawer tab (with line highlighting for `:line` / `#Lline` links). The `Files` stage view also uses `WorkspaceFilesPanel` for local project paths.
- **Honest Domain Workbenches:** `PromptArenaView` and `EvalMatrixView` select real models from the Studio provider catalog and fail clearly when no provider is configured. `CodeWiringView` (`Exports`) adapts honestly per `studioKind`. `ReviewDiffView` includes one-click **Create CR** (`Pin-to-CR`).
- **Shell Parity:** Studio asset search (`Cmd+Option+F`), `ProviderVaultAdapter.studio`, `HfModelsAdapter.studio`, shared `lib/ui/shared/{workspace_checkpoints_panel, workspace_changes_panel, prompt_diff_apply_dialog}.dart`, macOS `PlatformMenuBar` Studio menu, `ShortcutsHelpDialog` Studio entries, `NotificationsCenterDialog` Studio review count, and `hasActiveWork` exit/restart guard.

## 4. Recorded Decisions

| ID | Decision | Rationale |
| --- | --- | --- |
| **D1** | Single `Studio` mode (`RuntimeProfile::Studio`, `Cmd+3`/`Alt+3`) | Matches sibling `Agent`/`Hub` modes and enables composable multi-discipline projects. |
| **D2** | Strict mutual `FORBID` between `meerai-hub` and `meerai-studio*` | Prevents cross-profile coupling; shared git/checkpoint/diff plumbing lives in `meerai-host`. |
| **D3** | Desktop + daemon + headless CLI; zero `meerai-studio*` in `meerai-tui` | Visual creative/review workflows belong in desktop; CI uses headless CLI. |
| **D4** | Lightweight built-in Milestones & Change Requests (`studio/plan.json`, `studio/reviews.json`) | Tracks tickets, subtasks, progress, and review pins in Git with zero DB lock-in or Jira bloat; local runtime pointers stay in gitignored `.meerai/board-runtime.json`. |
| **D5** | Hybrid execution (`checkpoint_direct` vs `git_worktree`) | Zero friction on solo/non-Git folders; collision-free parallel execution on Git repos. |
| **D6** | Persistent `studio_threads` + Director-mediated DAG delegation | Eliminates lost context across role switches/restarts and keeps handoffs auditable. |
| **D7** | Unified non-blocking Needs Review queue for all Studio sessions | Eliminates silent background worker deadlocks on `approval_mode = "ask"`. |
| **D8** | Prompt-driven Constitution updates via diff preview + auto-checkpoint | Safe natural-language product steering with `base_sha256` optimistic locking. |
| **D9** | Clean-room Apache-2.0 Spine 4.2 + permissive-only deps (zero GPL FFmpeg linking) | Preserves workspace license policy; official Spine Runtimes notice displayed in UI. |
| **D10** | Split Chat-and-Stage desk + collapsible **Studio Lab** | Keeps conversation and visual proof together while hiding unfinished raw-JSON sidecars. |
| **D11** | Honest real execution (`SessionOpener::complete_prompt`, real PTY Playtest) | Replaces simulated mock echoes and DB-only playtest stubs with real outputs or clear errors. |

## 5. Requirements & Acceptance Criteria Summary

All **Kernel Phases 1–9** and **Studio v2 Platform Phases 1–4** (`R1`–`R24`, `AC-1`–`AC-20`) are implemented and verified:

- **Phase 1 — Core Wiring, Governance, Providers & MCP (`AC-1`–`AC-6`):** `StudioToolset` live via `StudioToolsetSlot`; `tool_profile` + `mcp_servers` allowlist enforced in `PolicyEngine`; chat/job budget caps enforced; `.meerai/skills/`, `.meerai/tools/*.yml`, and trust-gated `.meerai/hooks.json` loaded; `StudioMcpVaultPanel` with Global/Project scope & custom `.meerai/mcp.json` servers; `ProviderVaultAdapter.studio` + `HfModelsAdapter.studio` + Media Providers CRUD; `Cmd+Option+F` search & `AssetPreviewTabs.initState` load fixed.
- **Phase 2 — Multi-Thread Chat, Collaboration, Needs Review & Constitution (`AC-7`–`AC-11`):** Consolidated SQLite `v21` schema; Git-tracked `studio/plan.json` & `studio/reviews.json`; durable `studio_threads`; SSE streaming events; inline question cards & `Needs Review` approvals; 8 Director/handoff tools; prompt-driven Constitution diff/apply with auto-checkpoint and `409 Conflict` on stale SHA; role overrides, custom roles, custom tools, and 4 role-tier model slots.
- **Phase 3 — Checkpoints, Worktrees, Watcher, Git Diff & CRs (`AC-12`–`AC-16`):** Neutral `meerai-host::{checkpoints, worktree}` shared with Hub; shadow-git checkpoint create/diff/restore with safety checkpoints; parallel CR isolation in Git worktrees + conflict detection (`409`); debounced project file watcher with `manifest.budgets` validation (`max_asset_bytes`, `max_texture_px`); Git `Changes` diff/stage endpoints; Board view, Changes & Snapshots view, and Pin-to-CR (`Create CR` button).
- **Phase 4 — Split Chat-and-Stage UI, Onboarding & Real Execution (`AC-17`–`AC-20`):** Real `SessionOpener::complete_prompt` in Prompt Arena & Eval Runner; real supervised Playtest OS process + log ring buffer; 5-section left rail + collapsible **Studio Lab** + 7-tab `SplitModalShell` Project Settings; responsive Split Chat-and-Stage desk (`>= 900px` split / `< 900px` toggle); Idea-First Onboarding with Kickoff seeding; 4-tab right drawer with embedded PTY terminal and non-sandboxed disclosure; shell parity (macOS menu, shortcuts, notifications, `hasActiveWork`).

## 6. Security Posture, Trust Boundaries & Non-Goals

### Security Invariants
- **Strict profile isolation:** Agent, Hub, and Studio keep separate config dirs, data dirs, SQLite DBs, and vault passphrase env vars.
- **Zero Hub↔Studio cross-imports:** Enforced by [`../scripts/check-crate-boundaries.py`](../scripts/check-crate-boundaries.py).
- **Tighten-only project inputs:** `studio.jsonc`, `.meerai/mcp.json`, `.meerai/tools/*.yml`, and `.meerai/hooks.json` can never declare their own trust or widen policy ceilings.
- **Honest process boundaries:** External playtest/preview processes and the embedded local PTY inherit host OS user policy and are explicitly **not** a sandbox (see [threat-model.md](threat-model.md)).
- **Safe asset serving & writes:** Canonical path containment, symlink escape rejection, sensitive-file denial, `CSP: default-src 'none'`, `base_sha256` optimistic locking, atomic temp-file writes, and parser resource limits.
- **No silent approval deadlocks:** Every `Ask` approval or question from any Studio session surfaces in Needs Review.
- **Loopback-only CDP browser probe:** `studio_browser_probe` accepts only `http://127.0.0.1:<port>`, `http://localhost:<port>`, or `http://[::1]:<port>` URLs, rejects credentials and remote/file schemes, keeps CDP bound to `127.0.0.1`, uses a disposable temp profile killed on drop, and blocks `save_snapshots=true` in `readonly` roles. Managed `chrome-headless-shell` downloads are explicit opt-in over HTTPS with archive path-escape checks.

### Non-Goals
- Multi-user hosted SaaS, cloud sync, or role-based team accounts.
- Enterprise Jira/Linear sprint management or duplicating Hub's recurring schedules, webhooks, connectors, or inbox inside Studio.
- Rendering Studio visual workbenches inside `meerai-tui`.
- Statically linking GPL/LGPL FFmpeg libraries or vendoring official Esoteric Software Spine Runtimes.
