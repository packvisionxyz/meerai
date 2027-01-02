# Studio (Idea-to-Product Multi-Project AI Studio Platform)

**Studio** (`RuntimeProfile::Studio`, `DesktopAppMode.studio`) is the third isolated runtime mode alongside **Agent** and **Hub**: a local-first, multi-project platform inside `meerai-desktop` and `meerai daemon`. Five flagship studios (**Game**, **Video & NLE**, **Audio & DAW**, **Design**, **Dev**) plus blueprints and declarative Studio Packs (**Motion Graphics**, **3D Product / Spatial**, **Comic / Story**, **Courses / Docs**, **Architecture**, **Civil Engineering**, **Home Design**, **Interior Design**, **PCB & Electronics**, **IC, ASIC & FPGA**, and **Custom / Hybrid**).

| | |
| --- | --- |
| **Status** | Implemented (Kernel Phases 1–9 + Studio v2 Phases 1–4 + Multi-Repo Phases 1–4 + History Phases 1–4; SQLite `v26`) |
| **Scope** | `crates/meerai-{host,policy,engine,store,protocol,mcp,studio-core,studio-render,studio-physics,studio,daemon,cli}`, `meerai-desktop/`, `scripts/check-crate-boundaries.py`, `docs/` |
| **Sections** | [Architecture](#2-architecture--data-model) · [Workers, Models & MCPs](#3-workers-models-mcps--skills) · [Multi-Repo](#4-multi-directory--multi-repository-workspaces) · [History & Retention](#5-worker-history-durable-logs--retention) · [Desktop UI](#6-desktop-uiux-architecture) · [Decisions](#7-recorded-decisions) · [Security](#9-security-posture-trust-boundaries--non-goals) |
| **Related** | [architecture.md](architecture.md) · [studio-multimodal-verification.md](studio-multimodal-verification.md) · [studio-acp-coordinator.md](studio-acp-coordinator.md) · [hub.md](hub.md) · [threat-model.md](threat-model.md) · [harness-spec.md](harness-spec.md) · [design-tokens.md](design-tokens.md) · [acp.md](acp.md) · [../meerai-desktop/AGENTS.md](../meerai-desktop/AGENTS.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Overview

Studio unifies interactive product creation under one Multi-Project Kernel, five shared super-engines, multi-LLM worker governance, durable multi-thread collaboration, multi-repository workspace support, durable ticket history, and Git-tracked project management.

### Strict Profile & Crate Isolation

- **Agent** (`Cmd+1` / `Alt+1`): code & chat in one workspace.
- **Hub** (`Cmd+2` / `Alt+2`): schedules, webhooks, connectors, inbox ([hub.md](hub.md)).
- **Studio** (`Cmd+3` / `Alt+3`): interactive games, video, audio, design & dev.

`RuntimeProfile::Studio` isolates config (`<config_dir>/meerai/studio/`), data/DB (`<data_dir>/meerai/studio/meerai.db`, `MEERAI_STUDIO_DB_PATH`), and vault passphrase (`MEERAI_STUDIO_VAULT_PASSPHRASE`). `scripts/check-crate-boundaries.py` enforces mutual `FORBID` edges between `meerai-hub` and `meerai-studio*`, and forbids `meerai-studio*` in `meerai-tui`. Shared plumbing lives in `meerai-host`, `meerai-policy`, and `meerai-engine`.

### Five Shared Super-Engines

1. **Timeline & Sequencer (`meerai-studio-core::timeline`)** — Video NLE, Audio DAW, Animation/Spine/Cutscene, Motion Graphics (`Motion Canvas` / `Remotion`).
2. **Spatial Canvas & Preview Stage (`meerai-studio-render` + Preview Web App)** — pure-Rust z-buffered GLB/OBJ turntable rasterizer, `.glb`/`.obj`/`.ply`/`.spz` inspection, `naga` WGSL/GLSL validation, offline WebGL2 PBR/GLTF/path-tracing preview.
3. **Node Graph Engine (`meerai-studio-core::graph`)** — Agent/RAG/A2A workflows, Game Animation & `dotLottie v2` state machines, narrative/dialogue/quest graphs, screen flows.
4. **Multimodal Review, Visual Diff & Eval Lab** — 11 anchored review pin kinds, RGBA8 pixel-diff heatmap, ITU-R BS.1770-4 LUFS + true-peak analysis, OTel GenAI traces, Promptfoo-compatible eval matrices.
5. **Exporter, Renderer & Codegen Bridge** — Three.js WebGPU/TSL/Rapier/Canvas-UI, opt-in `.meerai/bin/ffmpeg` + `.otio`, offline stereo WAV bounce + stems (zero GPL linking), W3C DTCG `2025.10` tokens + multi-target UI codegen, typed AI SDK exports.

## 2. Architecture & Data Model

### 2.1 System Architecture

```mermaid
flowchart LR
    Desktop["meerai-desktop"] -->|"HTTP/SSE"| Daemon["meerai daemon (/api/studio/*)"]
    Daemon --> Studio["meerai-studio"]
    Studio --> StudioCore["meerai-studio-core"]
    Studio --> Physics["meerai-studio-physics"]
    Studio --> Engine["meerai-engine"]
    Studio --> Host["meerai-host"]
    Studio --> Policy["meerai-policy"]
    Studio --> Store["meerai-store (SQLite v26)"]
    Studio -.->|"optional"| Render["meerai-studio-render"]
    Engine --> Host
    Desktop -.->|"explicit confirm"| Pty["Local PTY (non-sandboxed)"]
```

### 2.2 Crate Topology & Neutral Sharing

| Crate | Responsibility |
| --- | --- |
| `crates/meerai-studio-core` | Kernel (`studio.jsonc`, `packs.rs`, `security.rs`, blueprints, `CONSTITUTION.md`, `STUDIO_HISTORY_DIR`, limits, JSONC stripper), `aec` (IFC, DXF+SVG, GeoJSON+SVG, BOQ, calc sheets), `eda` (`.kicad_sch`, `.kicad_pcb`+SVG, RS-274X Gerber+SVG, SPICE, BOM), `hdl` (Verilog/SV lint, SDC, VCD+SVG, LEF/DEF), `qa`, `timeline`, `graph`, `diff`, `game`, `video`, `audio`, `design`, `dev`, `extended`. |
| `crates/meerai-studio-physics` | Pure-Rust deterministic rigid-body solver (`.physics.json` parity with `@dimforge/rapier*-compat`): quaternions, 6 Box/Sphere/Capsule pairs, sequential impulse restitution/friction, layer masks, Fixed/Distance/Revolute/Spring joints, exact raycasts. |
| `crates/meerai-studio-render` | Pure-Rust GLB/OBJ extraction, z-buffered 6-angle turntable rasterizer, `.glb`/`.obj`/`.ply`/`.spz` metadata, `naga` WGSL/GLSL validator (excluded from default CLI and `meerai-tui`). |
| `crates/meerai-studio` | Registry, `chat.rs`, `workers.rs`, `toolset.rs` (module-filtered `LazyToolset`), `change_requests.rs`, `completion.rs`, `watcher.rs`, `git_changes.rs`, `checkpoints.rs`, `mcp.rs`, `indexer.rs`, `links.rs`, `reviews.rs`, `skills.rs`, `dev.rs`, `game.rs`, `video.rs`, `audio.rs`, `design.rs`, `board_store.rs`, `history.rs`, `commit.rs`, `engine.rs`. |
| `crates/meerai-host` | Neutral `checkpoints.rs` (shadow-git), `worktree.rs` (isolated git worktrees + conflict detection), `diff.rs` (status/diff/stage/unstage/scoped in-memory index commit), `SessionOpener` (`create_studio_session`, `open_studio_session`, `complete_prompt`), `scan_workspace_ticket_commits`. All accept any `&Path` for multi-repo reuse. |
| `crates/meerai-policy` | `PolicyEngine` (`extra_roots: Vec<DirPermissionRule>`, `DirAccessLevel::{None, Read, ReadWrite}`, `with_extra_roots`, `workspace_roots_for`). |
| `crates/meerai-engine` | `boot_studio_runtime`, `StudioToolsetSlot`, `EngineStudioPolicy` / `EngineStudioToolProfile` in `PolicyEngine` (`Deny */*` placed before allowlisted `Ask <server>/*` for `last_matching_rule`), workspace `.meerai/skills/`, `.meerai/tools/*.yml`, trust-gated `.meerai/hooks.json`, `studio.rs`. |
| `crates/meerai-protocol` | Serde-only (`no serde_json` prod dep) DTOs and `StudioSseEvent` in `src/studio.rs` and `src/checkpoints.rs`. |
| `crates/meerai-mcp` | Reserves `"studio"` in `RESERVED_SERVER_NAMES`. |

### 2.3 SQLite Schema (`v25`–`v26`) & Git-Tracked Working State

- **SQLite `v25`–`v26` (machine-local):**
  - `studio_projects`: `project_max_cost_usd`, `role_tier_models_json`, `constitution_version`, operator-owned `network_policy_json` (`deny` / `allowlist` / `allow_all`), `automation_policy_json` (`autonomous` / `review_only` / `manual`, `auto_commit`, `max_review_rounds` 1–10, `reviewer_role`), and `log_retention_days_info` (optional days to prune routine `info`/`tool`/`output` ticket logs; default `NULL` / off).
  - `studio_project_links`: immutable, read-only SHA-pinned asset links across distinct Studio projects.
  - `studio_project_repos` (`v25.sql`): operator-owned local paths + `none`/`read_only`/`read_write` mounts (see [§4.2](#42-portable-vs-machine-local-split) for DDL). Logical aliases and `issue_key_prefix` live in `studio.jsonc` `repositories[]`.
  - `studio_worker_configs`: includes operator-owned `acp_preset` (`v24`) for eligible writable specialists (`director`, `readonly`, `plan`, and automated `review` subtasks stay native-only).
  - `studio_assets`, `studio_asset_edges`, `studio_generation_jobs` (`cr_id` index, boot recovery `running` -> `interrupted`).
  - `studio_cr_log_entries` + `studio_cr_log_fts` (`v26.sql`): authoritative CR logs, cursor pagination, FTS5 (see [§5.2](#52-durable-log-table--cursor-pagination) for DDL).
  - `studio_history_docs` + `studio_history_docs_fts` (`v26.sql`): rebuildable FTS5 cache of `studio/history/*.md`.
  - `studio_eval_runs`, `studio_snapshots` (`checkpoint_id`), `studio_playtest_runs`, `studio_threads` (`director`, `direct_worker`, `change_request`, durable `session_id`, lazy reopen), `studio_permission_requests` (deduplicated `network`, `binary`, `mcp`).
- **Git-tracked state (`board_store.rs`, `history.rs`):**
  - `studio/history/<ISSUE_KEY>.md`: deterministic, redacted, 64 KB-capped summary per `applied` or `cancelled` ticket (kept forever; skipped by `reindex_project` and `commit.rs` scope inference; no raw `info` logs or commit hashes). Details in [§5.3](#53-per-ticket-summary-files).
  - `studio/plan.json`: initiatives, epics, Change Requests (`PRO-1`, `PRO-2`; secondary repos use `repoAlias` + `repoIssueNumbers` + `issue_key_prefix`, e.g. `API-1`), `sort_order`, embedded subtasks (`output_paths`, `handoff_note`, `cost_usd`, `kind`, `review_outcome`, `review_round`, `last_review_verdict`, `last_review_summary`). Omits machine-local IDs and Git hashes.
  - `studio/reviews.json`: anchored review pins and comments (omits `projectId` and `sessionId`).
- **Runtime state:** `.meerai/board-runtime.json` (gitignored) holds `worktreePath`, `baseCheckpointId`, `headCheckpointId`, `threadId`, `jobId`, `liveStatus`, and `liveExecutionMode`, pruned on ticket/subtask delete or revert. Watcher ignores `.meerai/board-runtime.json` and emits `InitiativeUpdated`, `ChangeRequestUpdated`, or `ReviewUpdated` on disk changes.
- **Project layout:** `AGENTS.md`, `studio.jsonc` (`project_name` >= 3 ASCII letters; `issue_key_prefix` defaults to first 3 uppercase letters), `CONSTITUTION.md`, `src/`, `assets/`, `studio/{roles,prompts,renders,history}/`, `studio/{plan,reviews}.json`, `docs/WORKERS_GUIDE.md`.
- **Templates (`crates/meerai-studio/templates/`):** `ts_webgpu`, `rust_gpu`, `c_webgl`, `ts_fullstack`, `rust_api`, `go_api`, `polyglot_monorepo`, `python_aec`, `python_eda`, `python_hdl`, or `none` (shell only). Never overwrites existing files.
- **Packs & Git init:** Operator packs live only under `<studio_config_dir>/packs/<pack_id>/pack.json` (never auto-loaded from repos); quarantined on built-in ID shadow, symlinks, or `screen_skill_security` trip. Scaffolded projects write `.gitignore` (ignoring `.meerai/{artifacts,bin,tmp,board-runtime.json,checkpoints,worktrees,notifications.jsonc}` and `studio/renders/*` except `.gitkeep` and `baseline/**`) and init Git in-process via `git2` (shared with Hub + `GitAuthorFields`). Shadow checkpoints mirror `studio/renders/baseline/**` allow rules.

### 2.4 Governance, Collaboration & Extensibility

- **Agentic Operating Mode:** Workers default to `approval_mode = "auto"` with `STUDIO_AGENTIC_CHARTER` (`crates/meerai-core/src/prompt.rs`), following `AGENTS.md` + `CONSTITUTION.md` via code, shell (`code-shell`, `sac-*`, `custom-*` in both `Creative` and `Full`), procedural Three.js/SVG/Canvas/WGSL/DSP, and `studio-*` tools. Native sessions load root/subtree `AGENTS.md`; ACP sessions use `resolve_acp_role_prompt` (or `resolve_acp_role_prompt_for_repo` in multi-repo); one-shot prompts get capped excerpts. External DCC MCPs (`blender`, `aseprite`, `comfyui`) are optional. `ask`/`plan` overrides, `tool_profile` denies, path guards, sensitive-file rules, and worker/`project_max_cost_usd` caps remain enforced.
- **PM Feasibility & Blocked Tickets:** Before `studio-plan_change_request`, `product-manager` checks feasibility, `depends_on`, `owned_paths`, repo readiness (`build_project_readiness_context`), and hard requirements (`information`, `mcp`, `tool`, `asset`, `connection`, `media_provider`, `decision`, `other`). Tickets with open `requirement_blockers` (or targeting `unmapped` / `read_only` repos) stay isolated in `blocked` status; moving them to `queued`/`in_progress` returns `409 Conflict` until resolved (`POST .../blockers/:blocker_id/resolve`). Agents may append blockers, never resolve them.
- **Multi-Thread Chat & Needs Review:** Switching roles on an unstarted thread updates it in place (`PATCH /api/studio/projects/:id/threads/:tid`); on an active session it opens a new thread. Threads survive daemon restarts. Composer exposes live Approval Mode (`Auto`/`Ask`/`Plan`) and Role chips. `ApprovalRequested` / `QuestionAsked` emit SSE frames to inline cards and the **Needs Review** drawer.
- **Automated Reviewer Loop & Scoped Auto-Commit:**
  - Defaults in `automation_policy_json`: `autonomous`, `auto_commit = true`, `max_review_rounds = 3`, `reviewer_role = "critic-qa"`.
  - In `autonomous`/`review_only`, AI reviews serialize into one active **In Review** queue per repo (`reviewQueuePosition`), running a `review` subtask with `studio-diff_change_request` and `studio-submit_cr_review` (allowed in `readonly`).
  - `request_changes` checks normalized finding fingerprints for repeated stalls (immediate escalation) or dispatches `fix` up to `max_review_rounds`, then escalates (`escalated`). Untrusted handoffs, diffs, and feedback wrap in `<dataSource:*>` tags. Non-review CR workers are instructed not to run mutating Git commands.
  - `approve` in `autonomous` applies and commits only ticket-touched files (+ `studio/plan.json`, `studio/reviews.json` for primary-repo commits) via an in-memory Git index in `meerai-host::diff::commit_workspace_changes`. Auto-commit runs only on completed applied tickets and project schema migrations.
  - Conventional Commits (`crates/meerai-studio/src/commit.rs`): `StudioCommitRule::RequireScopeAndTicket` (`<type>(<scope>): <description> (<TICKET>)`) for ticket/manual commits; `RequireScope` for system auto-commits. Commit history is derived via `scan_workspace_ticket_commits`, never persisted in board JSON.
  - Graceful shutdown and boot/open reconciliation (`reconcile_interrupted_change_requests`) pause interrupted `in_progress` tickets and interrupted `in_review` reviews (`attentionReason = interrupted`, subtask `paused`, never failed or escalated) so the operator can click Continue to resume from preserved sessions. Earlier `"turn aborted (User)"`/`Cancelled`/`Shutdown` failure rows are healed into `paused`/`interrupted`. Nothing resumes unattended.
  - Rate-limited subtasks (`429`/`503`/`529`) retry up to 4 times (15 s, 30 s, 60 s, 120 s, or provider hint); terminal failures pause the ticket.
  - **Completion gate:** Before `in_review`, requires changed files (excluding board metadata) and final notes listing every criterion as `AC<n>: done|partial|blocked - files`. First shortfall triggers one `Complete Remaining Work` follow-up; still no file changes pauses with `work_incomplete`. Tickets without file changes cannot be applied.
  - **Attention reasons:** `needs_operator`, `work_incomplete`, `review_stalled`, `review_exhausted`, `review_failed`, `apply_failed`, `subtask_failed`, `provider_unavailable`, `budget_exceeded`, `interrupted`. Cleared when work resumes.
  - **Verify commands:** Operator `verify_commands` win (scoped to the target repo in multi-repo). Otherwise auto-detects `cargo check` and `cargo test` (`Cargo.toml`), `go vet ./...` (`go.mod`), and safe `package.json` `typecheck`/`test` (or `build`) scripts when `node_modules` exists. Skips risky markers (`rm `, `sudo`, `curl`, `wget`, piped shells, `git push`, `docker`, `publish`, `deploy`), reporting them in logs and `verification.skipped`. Set `verify_commands` to `true` to disable auto-detection. Static check, not a sandbox.
  - **Reviewer rounds:** Each review prompt carries prior findings; reviewer lists blocking defects only; failing verify command blocks approval.
- **Prompt-Driven Constitution:** `POST /api/studio/projects/:id/constitution/propose` uses `propose_constitution_update_with_llm` (`SessionOpener::complete_prompt` + structured fallback) to return diff + `base_sha256`. Apply takes a pre-checkpoint, writes atomically, returns `409 Conflict` on stale SHA, bumps `constitution_version`, emits `ConstitutionUpdated`.
- **Extensibility:**
  - Provider vault mirrors Hub (`llama-cpp`, HF download, `resetVault`, `ProvidersUpdated` SSE) + encrypted Media Providers (`/api/studio/media-providers`).
  - Global/project MCP scopes, custom `.meerai/mcp.json` merged into `list_mcp_catalog`, config delete/reconnect.
  - Project overrides: `studio/prompts/<role_id>.md`, `studio/roles/<role_id>.yml`, `.meerai/tools/<id>.yml`, read-only workspace skills (`.meerai/skills`, `.agents/skills`, `.claude/skills`, symlinks skipped, 8 KiB cap).
  - 31 module-/pack-scoped built-in progressive-disclosure skills ([§3.5](#35-built-in-studio-craft-skills)). All skills pass `screen_skill_security` (blocks invisible Unicode/BiDi, HTML smuggling, prompt overrides, piped remote exec, secret harvesting, destructive commands). Active pack/module skill index stays under 4,096 bytes.
  - Slash commands & autocomplete: `/new`, `/compact`, `/cancel`, `/reset` (confirmed), `/delete` (confirmed), `/mode <ask|auto|plan>`, `/role <role_id>`, `/model`, `/skill <id>`, `/skills`, `/help`, plus `@skill/<id>` and file/asset mentions.

### 2.5 Hybrid Execution, Watcher, Git Diff & Real Domain Execution

- **Hybrid CR Execution & 3-Way Worktree Merge:** Tickets support cycle-checked `depends_on` and `owned_paths` globs for `schedule-bulk` / `studio-schedule_backlog`, `orchestrate-todo` / `studio-orchestrate_todo`, and parallel drain up to `MAX_PARALLEL_CRS = 3` (per repo). `execution_mode = auto` resolves to `git_worktree` (`<repo_root>/.meerai/worktrees/<cr_id>`, `git2::merge_file` 3-way merge, `409 Conflict` on overlapping/delete-vs-modify/binary/symlink conflicts) in eligible Git repos, else `checkpoint_direct`. Subtasks within one ticket run sequentially in the shared worktree.
- **Pin-to-CR Loop:** `POST .../change-requests/from-review/:rid` converts a review pin into a CR carrying `source_review_id`; applying it auto-resolves the pin before staging `studio/reviews.json`.
- **Debounced File Watcher & Budgets:** Pure-`tokio` watcher (multi-root `<alias>:<rel>`) reindexes added/modified/removed files, checks `manifest.budgets` (`max_asset_bytes`, `max_texture_px`) into `studio_assets.diagnostics_json`, and emits `WorkspaceChanged`.
- **Working Tree Git `Changes`:** `GET /changes`, `GET /changes/diff`, `POST /changes/stage`, `POST /changes/commit` wrap `meerai_host::diff` with path traversal guards (optional `?repo=<alias>`). `studio_snapshots` link to shared `checkpoint_id` values.
- **Real Prompt Arena & Eval Runner:** `SessionOpener::complete_prompt` calls `ProviderStreamer` directly (no mock echo fallback), recording TTFT, latency, tokens, cache reads, and cost. OTel traces compute `> 300s` idle-gap cache-rewrite buckets and normalized error patterns.
- **Supervised Playtest Process:** Operator-confirmed `POST /playtest/start` spawns a real OS child process (explicitly non-sandboxed) with a 500-line stdout/stderr ring buffer at `GET /playtest/:run_id/logs`, killed on stop or project delete.

### 2.6 Studio Toolset

`StudioToolset` is lazy-wrapped and module-filtered:

- **Kernel & media/build:** `studio-read_constitution`, `studio_checkpoint_*`, `studio-generate_media` (OpenAI `/images/{generations,edits}`, Gemini `:generateContent`, or multimodal video/3D/audio conditioning with `pose_rel_path`, `mask_rel_path`, `last_frame_rel_path`, `audio_rel_path`, `duration_sec`, `fps`, `aspect_ratio`, `seed`), `studio-build_rigged_glb` (declarative static or bone-rigged PBR `.glb` with blended weights and procedural/keyframed clips + 6-angle sheet), `studio-audit_3d_scene` (`.map3d.json` missing-asset, grounding, clipping, z-fighting, and clip audit + blockout sheet), `studio-render_pose_guide` (beat-locked pose skeletons, bobblehead proportion checks, and hand-protected garment masks for hybrid AI video), `studio-inspect_motion` (`.motion.json` easing, stagger, `dotLottie` reachability, and aspect clipping + filmstrip/onion-skin PNGs), `studio-audit_timeline` (`.timeline.json` missing assets, black gaps, beat-cue drift, A/V delta, SRT overlaps, FFmpeg plan), `studio-render_timeline` (pre-flight audit + `-nostdin`/`bt709`/`loudnorm` FFmpeg mastering), `studio-spine_eval` (pose eval or multi-frame filmstrip, onion skin, and `motion_health`), `studio-inspect_3d` (`.glb`/`.obj`/`.ply`/`.spz`, world-space `geometry_health`, skeletal `rig_health`, optional ephemeral 6-angle contact sheet with `beauty`/`clay`/`wireframe`/`normal`/`depth`), `studio-validate_shader` (`naga` WGSL/GLSL + `.vfx.json`), `studio-probe_shader` (`naga` + optional isolated 2x2 headless time sweep with `temporal_delta`), `studio-inspect_image` (pixel health, dark-block voids, optional `crop`/`grid_overlay` + inline image), `studio-compare_renders` (SSIM/PSNR/palette L1, optional `crop`/`grid_overlay` + 3-panel `REF | ACTUAL | DIFF` sheet), `studio-inspect_audio` (DSP health, 4-band balance, `f0` pitch + 1024-pt 2D log-frequency spectrogram PNG), `studio-inspect_template` (lists starter template files, statuses, contents, and line diffs against the project for LLM-driven migration), `studio-migrate_project` (checks `studio_schema_version` plus starter `template_version` from `crates/meerai-studio/templates/versions.json`; supports `acknowledge_template_version` and `merged_paths` to create a single scoped git commit for Director-merged work; surfaced on project open via `GET /api/studio/projects/{id}/migration` and `POST /api/studio/projects/{id}/migrate`, Studio UI banner, and first Director session turn), `studio-browser_probe` (loopback-only CDP, inline screenshots/contact sheets, `pixel_health`, optional `grid_overlay`, `filmstrip` + onion skin, `capture_audio_ms` live WebAudio tap, `inspectScene()` spatial/HUD audit, `static_dir` guidance injected for all roles), `studio-inspect_video` (ffprobe + bounded JPEGs), `studio-list_snapshots`, `studio-capture_turntable` (6-angle `studio/renders/` + labeled contact sheet), `studio-apply_codegen`, `studio-pack_atlas`, `studio-render_pixel_spec`, `studio-extract_sprite_sheet`. See [studio-multimodal-verification.md](studio-multimodal-verification.md) for oracle thresholds, non-vision guard, Evidence Gate, and caps.
- **Board, PM & multi-repo:** `studio-list_board` (Initiatives, Epics, CRs), `studio-list_repos`, `studio-create_initiative`, `studio-update_initiative` (Initiative `goals`, `non_goals`, `constraints`), `studio-delete_initiative`, `studio-list_board`, `studio-create_epic`, `studio-update_epic`, `studio-delete_epic`, `studio-handoff_to_pm` (Director only; creates PM planning thread and stops in Backlog/Planned/Blocked), `studio-update_change_request` (`epic_id`), `studio-control_change_request`, `studio-control_change_request` (writes history summary, removes worktree/sessions/logs/pins; refuses applied CRs), `studio-delete_change_request` (permanently deletes CR + active jobs/worktree/sessions/logs/pins), `studio-create_subtask` (optional `role_id`, `prompt_text`, `status`, `depends_on`, `kind`; refuses applied CRs), `studio-control_subtask` (`start`, `pause` → `paused`, `stop` → `cancelled`/`Stopped`, `resume`, `reset`, `cancel` by ID or issue key; `pause`/`stop` keep `job_id` so the session can resume, and parent ticket status stays synced with subtask state), `studio-delete_subtask` (deletes subtask + active jobs/logs/sessions, removes from sibling `depends_on`; refuses applied CRs), `studio-schedule_backlog`, `studio-orchestrate_todo` (PM-owned).
- **QA & reviews:** `studio-diff_change_request`, `studio-verify_change_request` (auto-runs pre-QA against target repo `verify_commands`), `studio-submit_cr_review` (`approve`, `request_changes`, `escalate`) — all allowed in `readonly`. `studio-list_reviews` (optional `status`) and `studio-comment_review` allowed for all roles; `studio-create_review` allowed in `readonly`; `studio-update_review` restricted to `readonly` reviewers, `product-manager`, `director`, and configured `reviewer_role`.
- **Director, handoff & escalation:** `studio-plan_change_request`, `studio-control_subtask` (passes `worktree_path`), `studio-check_worker`, `studio-message_worker`, `studio-request_qa`, `studio-handoff`, `studio-handoff`, `studio-request_permission` (`network`/`binary`/`mcp`, blocked in `readonly`; auto-escalates active CR when `blocking` is `true`, default; non-curated binaries skip install request and escalate as `missing_tool` with `curated: false`, `permissionRequestCreated: false`), `studio-escalate` (sets `InReview`, `verdict: escalated`, creates Blocker pin, skips auto-QA; accepts `category`, `missing_items`, `suggested_fix`; infers CR if omitted).
- **Inspection, binaries & lazy history:** `studio-list_binaries` (resolution source `project`/`studio_cache`/`system`/`none` and `.meerai/bin/` path), `studio-search_history(query, status?, limit?)` (all profiles incl. `readonly`; searches `studio/history/*.md` and `decision`/`error` rows only; wrapped in `<dataSource:ticket-history>`), `studio-get_history(issue_key)` (reads one `studio/history/<ISSUE_KEY>.md`, 16 KB cap, `<dataSource:ticket-history>`).
- **Domain inspectors (AEC, EDA, HDL):** `studio-inspect_ifc`, `studio-inspect_dxf`, `studio-inspect_geojson`, `studio-evaluate_calc_sheet`, `studio-evaluate_boq`, `studio-inspect_schematic`, `studio-inspect_spice`, `studio-inspect_pcb`, `studio-inspect_gerber`, `studio-inspect_rtl`, `studio-inspect_vcd`, `studio-inspect_sdc`, `studio-inspect_ic_layout`.

### 2.7 `/api/studio/*` Endpoints & SSE Events

| Group | Endpoints |
| --- | --- |
| **Projects & Files** | `GET /templates`, `GET/POST /projects`, `POST /projects/open`, `GET/PATCH/DELETE /projects/:id`, `GET/PUT /projects/:id/{manifest,modules,defaults}`, `GET /projects/:id/files`, `GET /projects/:id/files/read`, `PUT /projects/:id/files/write`, `POST /projects/:id/reindex`, `GET /projects/:id/assets`, `GET /projects/:id/assets/:aid/file`, `GET /projects/:id/shaders/:aid/validate`, `GET /projects/:id/{preview,graph}` |
| **Threads & Needs Review** | `GET/POST /projects/:id/threads`, `GET/PATCH/DELETE /projects/:id/threads/:tid`, `POST .../prompt` (`display`), `POST .../apply-skill`, `POST .../{cancel,approve,answer}`, `POST /projects/:id/chat/apply-skill`, `GET /projects/:id/needs-review`, `POST /projects/:id/sessions/:sid/{approve,answer}` |
| **Initiatives, Epics, CRs & History** | `GET/POST /projects/:id/initiatives`, `PATCH/DELETE /projects/:id/initiatives/:iid`, `GET/POST /projects/:id/epics` (`?initiativeId=`), `PATCH/DELETE /projects/:id/epics/:eid`, `GET/POST /projects/:id/change-requests` (`?initiativeId=&epicId=`), `GET/PATCH/DELETE /projects/:id/change-requests/:cr_id` (`logLimit`, `logBefore=<ts>:<id>`), `GET /projects/:id/history/search?q=&status=&limit=`, `GET /projects/:id/history/:issue_key`, `POST .../from-review/:rid`, `POST .../blockers/:blocker_id/resolve`, `POST .../{execute,stop,pause,continue,resume,revert,reset}`, `POST .../subtasks/:sid/{start,stop,pause,resume,retry,reset}`, `GET .../diff`, `POST .../{review,request-changes}`, `POST .../apply` (`{ "commit": true }`) |
| **Checkpoints & Changes** | `GET/POST /projects/:id/checkpoints` (`?repo=<alias>`), `GET .../checkpoints/:cid/diff`, `POST .../checkpoints/:cid/restore`, `GET /projects/:id/changes` (`?repo=<alias>`), `GET /projects/:id/changes/diff`, `POST /projects/:id/changes/{stage,commit}` |
| **Multi-Repo** | `GET /projects/:id/repos` (manifest + SQLite mount status), `PUT /projects/:id/repos/:alias` (bind/update `root_path` & `access_mode`), `DELETE /projects/:id/repos/:alias` (unbind; keeps disk files), `GET /projects/:id/repos/graph` (nodes, ticket counts, cross-repo `depends_on`, upstream impact warnings) |
| **Governance, Tools, Network & Binaries** | `GET/PUT /projects/:id/constitution`, `POST /projects/:id/constitution/propose`, `PUT /projects/:id/governance`, `GET/PUT /projects/:id/{automation,retention,network}`, `GET/PUT /projects/:id/workers/:role_id/instructions`, `POST/DELETE /projects/:id/roles`, `GET/POST/DELETE /projects/:id/tools`, `GET /projects/:id/skills`, `GET /projects/:id/binaries`, `POST /projects/:id/binaries/:binary_id/install`, `DELETE /projects/:id/binaries/:binary_id`, `GET /projects/:id/permissions`, `POST /projects/:id/permissions/:req_id/decide` |
| **Providers & MCP** | `/providers/*` (`llama-cpp`, `hf`, `copy-from-agent`, `reset-vault`), `GET/POST/DELETE /media-providers`, `GET /mcp/catalog`, `PUT/DELETE /mcp/:server/config`, `POST /mcp/:server/reconnect` |
| **Playtest & Domain** | `GET /{packs,toolchains}`, `GET /browser/status`, `POST /browser/install`, `POST /projects/:id/browser/probe`, `POST /projects/:id/playtest/{start,stop}`, `GET /projects/:id/playtest/:run_id/logs`, `POST /projects/:id/{aec,eda,hdl}/inspect`, plus `/{dev,design,audio,timeline,game,snapshots,reviews,links}/*` |
| **SSE Stream** | `GET /api/studio/events`: `ThreadUpdated`, `ChatDelta`, `ChatToolCall`, `ChatSubagentUpdated`, `ApprovalRequested`, `QuestionRequested`, `PermissionRequested`, `PermissionUpdated`, `ConstitutionUpdated`, `ChangeRequestUpdated`, `InitiativeUpdated`, `EpicUpdated`, `CheckpointCreated`, `WorkspaceChanged`, `ProvidersUpdated`, `JobUpdated`, `AssetIndexed`, `AssetRemoved`, `ReviewCreated`, `ReviewUpdated` |

Optional `?repo=<alias>` (default `"primary"`) is accepted on `/changes*`, `/checkpoints*`, file, and CR diff routes.

## 3. Workers, Models, MCPs & Skills

Reference for all 58 built-in Studio worker roles (plus 5 pack-scoped roles for `home_design` and `interior_design`). No external MCP or media provider is required by default; workers build Three.js, SVG, Canvas, WGSL/TSL shaders, audio DSP, UI code, and tests directly with code and shell tools.

### 3.1 Model Tiers

Configure defaults in **Project Settings → Models & Routing** or override per worker in **Project Settings → Workers → Configure**.

| Tier | Purpose | Recommended Cloud Models | Recommended Local (`llama.cpp`) |
| --- | --- | --- | --- |
| `director` | Planning, architecture, CR DAG, vision | Claude Opus / Sonnet, GPT-5, Gemini 2.5 Pro | Qwen 2.5/3 32B+, DeepSeek R1/V3 |
| `builder` | Coding, Three.js/TS, physics, shaders, DSP | Claude Sonnet, GPT-5, Gemini 2.5 Pro | Qwen Coder 32B, DeepSeek Coder |
| `critic` | Strict QA, vision, WCAG, red-team security | Claude Opus / Sonnet, GPT-5, Gemini 2.5 Pro | Qwen 2.5 VL / 32B+ |
| `fast` | Rapid drafting, scripts, boilerplate | Gemini 2.5 Flash, GPT-5 mini, Claude Haiku | Qwen 2.5/3 7B–14B |

### 3.2 Built-In & Pack-Scoped Worker Roles

All roles default to `approval_mode = "auto"` inside the project directory. `coordinator` roles (`director`, `product-manager`) are non-coding and native-only: they deny `code-write_file`, `code-edit_file`, `code-shell`, `sac-*`, `custom-*`, media/codegen writes, and writable subagents (`build`, `general`). They are exempt from read-only drift nudges, keep read-only access to code/LSP/repo-map/web/memory/history/MCP and read-only `StudioToolset` inspection, and can spawn read-only subagents (`explore`, `research`, `plan`, `review`, and `studio:<role_id>` specialist consultations) routed via Studio model tiers and charged against Studio role/project budgets. See [studio-acp-coordinator.md](studio-acp-coordinator.md) for the proposed Phase 2 ACP Coordinator plan.

Board hierarchy in `studio/plan.json` has 4 levels: **Initiative** (`initiatives[]`; includes `goals`, `non_goals`, `constraints`) → optional **Epic** (`epics[]`; owned by PM) → **Change Request** (`epic_id` optional; inherits Initiative `initiative_id` from Epic when omitted) → **Subtask**.

`readonly` roles have no `code-write_file`, `code-edit_file`, `code-shell`, or custom tools, and read-only memory. They keep the operator's `approval_mode` so reviewers (`critic-qa`, `code-reviewer`, `drc-reviewer`, `signoff-reviewer`) can run `studio-verify_change_request` and `studio-submit_cr_review` without an MCP allowlist; only `plan` mode makes them passive. Worker spend caps (`max_cost_usd`) count all jobs of a role in the project (`attentionReason = budget_exceeded` when exceeded).

#### Shared

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `director` | `coordinator` | `director` (overview, strategy, Initiatives) | `context7` | Native-only, non-coding. Owns `CONSTITUTION.md`, Initiatives (`studio-create_initiative`), `studio-migrate_project`, read-only subagents (`explore`, `research`, `plan`, `review`, `studio:<role_id>`), and `studio-handoff_to_pm`. Cannot execute CRs or scaffold directly. |
| `product-manager` | `coordinator` | `director` (Epics, CRs, orchestration) | None | Native-only, non-coding. Primary auto-scheduler LLM. Receives Initiatives, consults read-only subagents, creates Epics/CRs/subtasks (stops in `Backlog`/`Planned`/`Blocked` for manual start), and orchestrates CR execution (`studio-control_change_request`, `studio-schedule_backlog`, `studio-orchestrate_todo`, `studio-control_subtask`). |
| `critic-qa` | `readonly` | `critic` (vision, strict QA) | `playwright` | `studio-browser_probe`, `studio_inspect_{video,3d}`, `studio-validate_shader`, `studio-list_snapshots`, `studio_{create,comment,update}_review` |

#### Game (`game`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `storyteller` | `creative` | `fast`/`director` (narrative) | None | Dialogue/quest JSON in `assets/narrative/` |
| `artist-2d` | `creative` | `builder` (SVG/Canvas, vision) | `image-gen`, `comfyui`, `pixellab`, `aseprite` (editor) | SVG, Canvas generators, `studio-pack_atlas` |
| `artist-3d` | `creative` | `builder` (spatial math, Three.js) | `trellis`, `hunyuan3d`, `tripo3d`, `meshy`, `rodin`, `blender` (editor) | `BufferGeometry`, `GLTFExporter` `.glb`, `studio-capture_turntable` |
| `tech-artist-3d` | `creative` | `builder` (UVs, LODs) | `blender` (editor) | `studio-inspect_3d`, GLTF/Three.js scripts |
| `animator` | `creative` | `builder` (kinematics, state machines) | `blender` (editor) | Three.js animation, Spine JSON, `.animsm.json` |
| `gfx-vfx` | `creative` | `builder` (shader math) | `comfyui` | WGSL/GLSL, TSL (`*.tsl.ts`), `.vfx.json`, `studio-validate_shader` |
| `audio-designer` | `creative` | `builder`/`fast` | `kokoro`, `elevenlabs`, `stable-audio` | Node/Python WAV synthesis, offline DSP |
| `level-designer` | `creative` | `builder` (spatial layout, pacing) | None | `.map2d.json`, `.tmj`, `.ldtk`, `.map3d.json` |
| `ui-designer` | `creative` | `builder` (MSDF Canvas UI) | `image-gen` | Canvas UI `.screen.json`, SVG icons |
| `physics-engineer` | `full` | `builder` (deterministic math) | None | Rapier 2D/3D `.physics.json` & TS rigs |
| `gameplay-coder` | `full` | `builder` (TS, Three.js) | `context7` | `src/`, `studio-apply_codegen`, automated tests |

#### Video & Motion (`video`, `motion`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `screenwriter` | `creative` | `fast`/`director` (scripts, beats) | None | Markdown scripts, shot lists |
| `storyboard-artist` | `creative` | `builder` (vision, framing) | `image-gen`, `comfyui` | SVG storyboard frames |
| `video-director` | `creative` | `director` (continuity, vision) | `wan`, `ltx-video`, `veo`, `runway`, `kling`, `luma`, `minimax-video` | Motion Canvas / Remotion scenes, `studio-render_pose_guide` |
| `video-editor` | `creative` | `builder` (cuts, captions) | `whisper` | `.otio`, `.srt`/`.vtt`, FFmpeg CLI plan |
| `motion-designer` | `creative` | `builder` (curves, code) | `image-gen` | Motion Canvas (MIT), dotLottie v2 |
| `colorist` | `creative` | `critic` (exposure, grading) | None | `.cube` LUTs, GLSL/WGSL grading shaders |

#### Audio & Voice (`audio`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `composer` | `creative` | `builder`/`fast` | `ace-step`, `stable-audio`, `suno` | MIDI/ABC, WebAudio/Python synth stems |
| `foley-artist` | `creative` | `fast`/`builder` | `elevenlabs`, `stable-audio` | Procedural WAV noise/envelope synthesis |
| `voice-director` | `creative` | `fast`/`director` | `kokoro`, `chatterbox`, `elevenlabs`, `cartesia` | Timed script cues, `studio-generate_media(modality: "tts")` |
| `mixing-engineer` | `creative` | `builder` (DSP, LUFS) | None | Offline WAV bounce, EQ/compressor DSP, LUFS |
| `podcast-editor` | `creative` | `fast`/`builder` | `whisper` | Non-destructive transcript ripple-cut JSON |

#### Design (`design`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `brand-strategist` | `creative` | `director` (positioning) | None | W3C DTCG 2025.10 tokens, brand guidelines |
| `ui-ux-designer` | `creative` | `builder` (vision, layouts) | `penpot`, `figma` (read/sync) | Artboard JSON, wireframes |
| `illustrator` | `creative` | `builder` (vision, vector) | `image-gen`, `comfyui` | Procedural SVG illustrations |
| `icon-smith` | `creative` | `builder` (vector paths) | `image-gen` | Hand-authored SVG icon families |
| `accessibility-auditor` | `readonly` | `critic` (WCAG AA/AAA, vision) | `playwright` | `studio-browser_probe`, contrast/focus/touch-target audits |
| `design-coder` | `full` | `builder` (Flutter, React, SwiftUI, Compose) | `playwright` | Multi-target token & component codegen |

#### Dev (`dev`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `dev` | `full` | `builder` (fullstack, tests) | `context7`, `playwright` | Direct code, shell, test runner |
| `api-architect` | `full` | `director` (architecture, schemas) | `context7` | OpenAPI/JSON schemas, migrations, specs |
| `frontend-engineer` | `full` | `builder` (UI, TS/Flutter) | `context7`, `playwright` | UI, tokens, `studio-browser_probe` E2E |
| `backend-engineer` | `full` | `builder` (APIs, DB, auth) | `context7` | HTTP/RPC APIs, persistence, RBAC, tests |
| `devops-release` | `full` | `builder` (CI/CD, containers) | `context7` | Docker, CI workflows, release scripts |
| `prompt-architect` | `creative` | `director`/`builder` | `context7` | Prompt templates, schemas, Arena runs |
| `eval-engineer` | `full` | `builder` (datasets, assertions) | `context7` | Golden eval suites, regression matrices |
| `workflow-builder` | `full` | `builder` (graphs, A2A) | `context7` | Agent graph JSON, A2A cards |
| `mcp-engineer` | `full` | `builder` (protocols, auth) | `context7` | `.meerai/mcp.json`, schema probes, docs |
| `red-teamer` | `readonly` | `critic` (security) | None | App, API, prompt injection, leak, boundary audits |

#### Extended (`spatial_3d`, `comic_story`, `course_docs`)

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `product-stager` | `creative` | `builder` (lighting, PBR) | `blender` (editor), `trellis`, `meshy` | Three.js rigs, colorways, `studio-capture_turntable` |
| `comic-letterer` | `creative` | `builder` (vision, layout) | `image-gen`, `comfyui` | SVG panels, gutters, speech balloons |
| `curriculum-designer` | `creative` | `director`/`fast` | `kokoro`, `elevenlabs` | Markdown lessons, quizzes, slide decks |

#### Architecture & Civil Engineering (`architecture`, `civil`)

Preliminary drafts only; require licensed architect or PE review before construction.

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `architect` | `creative` | `director` (spatial, specs) | `bonsai`, `freecad` (editors), `speckle` | `.ifc`/`.dxf`/`.glb` scripts, `studio_inspect_{ifc,dxf}` |
| `bim-coordinator` | `full` | `builder` (IFC4, layers) | `bonsai` (editor), `speckle` | `studio_inspect_{ifc,dxf}`, layer/unit checks |
| `structural-engineer` | `full` | `builder` (loads, sizing) | `freecad` (editor), `speckle` | `.calc.json`, `studio-evaluate_calc_sheet` |
| `civil-site-engineer` | `full` | `builder` (grading, GIS, drainage) | `qgis`, `freecad` (editors) | `.geojson`, `studio_inspect_{geojson,dxf}` |
| `quantity-surveyor` | `creative` | `builder` (costing, takeoffs) | `speckle` | `.boq.json`, `studio-evaluate_boq` (`architecture`, `civil`) |
| `code-reviewer` | `readonly` | `critic` (units, datums, audit) | None | Read-only AEC inspectors, PE review flags |

#### Home & Interior Design Packs (`home_design`, `interior_design`)

Pack-scoped custom roles scaffolded into `studio/roles/` and `studio/prompts/`:
- `home_design`: `residential-architect`, `space-planner`
- `interior_design`: `interior-designer`, `lighting-designer`, `ffe-specifier`

#### Electronics & PCB (`eda`)

Preliminary drafts only; require full ERC, DRC, DFM, and EE review before fabrication.

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `schematic-engineer` | `creative` | `builder` (netlists, rails) | `kicad` (editor), `ngspice` | `.kicad_sch`/`.cir`, `studio_inspect_{schematic,spice}` |
| `pcb-layout-engineer` | `full` | `builder` (stackups, DFM) | `kicad` (editor), `freerouting` | `.kicad_pcb`/`.gbr`, `studio_inspect_{pcb,gerber}` |
| `signal-integrity-engineer` | `full` | `builder` (impedance, diff pairs) | `ngspice` | SPICE netlists, decoupling checks |
| `drc-reviewer` | `readonly` | `critic` (DFM floors, parity) | None | Read-only EDA inspectors, EE review flags |

#### IC, ASIC & FPGA (`hdl`)

Preliminary drafts only; require simulation, formal, STA, DRC, and LVS signoff before tapeout.

| Role ID | Profile | Tier & Focus | Optional MCPs / Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `rtl-architect` | `full` | `director` (SV, CDC) | `verilator`, `yosys` | Synthesizable `.sv`/`.v`, `studio-inspect_rtl` |
| `verification-engineer` | `full` | `builder` (testbenches, asserts) | `verilator` | Testbenches, `.vcd`, `studio-inspect_vcd` |
| `physical-design-engineer` | `full` | `builder` (SDC, floorplan) | `openlane`, `klayout` (editor), `yosys` | `.sdc`, `.def`/`.lef`, `studio_inspect_{sdc,ic_layout}` |
| `signoff-reviewer` | `readonly` | `critic` (lint, CDC, STA) | None | Read-only HDL inspectors, signoff flags |

### 3.3 Built-In MCP Catalog IDs

43 presets in `crates/meerai-studio-core/src/kernel/mcp_catalog.rs` (all `default_enabled = false`):

- **2D & Design:** `comfyui`, `image-gen`, `pixellab`, `aseprite` (editor), `penpot`, `figma`, `opengame-gui` (read/sync)
- **3D & Spatial:** `trellis`, `hunyuan3d`, `tripo3d`, `meshy`, `rodin`, `unirig`, `blender` (editor)
- **Architecture & Civil:** `freecad` (editor), `bonsai` (editor), `qgis` (editor), `speckle` (read/sync)
- **EDA, PCB & IC:** `kicad` (editor), `ngspice`, `freerouting`, `verilator`, `yosys`, `openlane`, `klayout` (editor)
- **Video & STT:** `wan`, `ltx-video`, `veo`, `runway`, `kling`, `luma`, `minimax-video`, `whisper`
- **Audio & Voice:** `ace-step`, `kokoro`, `chatterbox`, `elevenlabs`, `stable-audio`, `suno`, `cartesia`
- **Dev & Web:** `playwright` (editor), `context7`
- **Other:** `custom` (any stdio or HTTP server)

Editor MCPs (`blender`, `aseprite`, `playwright`, `freecad`, `bonsai`, `qgis`, `kicad`, `klayout`) require explicit approval when `approval_mode = "ask"`.

### 3.4 Configuration & Extensibility Guide

#### A. Models, ACP Backend & Role-Tier Defaults
- Set tier defaults in **Project Settings → Models & Routing** (`director`, `builder`, `critic`, `fast`).
- Override per role in **Project Settings → Workers → Configure**: `provider`, `model`, `effort`, `acpPreset` (`agy` / `claude` / `codex`), `tool_profile` (`full` / `creative` / `readonly`), `approval_mode` (`auto` / `ask` / `plan`), `mcp_servers`, `max_cost_usd`.
- `acpPreset` lives in local SQLite (`studio_worker_configs.acp_preset`, `v24`), never in repo files. `director`, `readonly`, `plan`, and automated `review` subtasks stay native-only.
- Fresh ACP jobs/threads prepend resolved instructions to the first prompt (`AcpWorker` ignores `ApplyAgent`). In `auto`, in-root `path:` permissions auto-approve; out-of-root and `ask` go to operator UI. Compaction is rejected on ACP threads; changing backend/preset recreates the session. Native sessions do not mount `acp-run`. Reported ACP model (`configOptions`) shows in chat and job logs.

#### B. MCP Servers
Enable in **Project Settings → MCPs & Tools → Open MCP Vault** (Global/Project) or `.meerai/mcp.json`, then allowlist per worker. Non-allowlisted MCPs stay denied.

#### C. Role Instructions & Custom Roles
- Override instructions in `studio/prompts/<role_id>.md` (appended to built-in and custom roles).
- Add custom roles via `studio/roles/<role_id>.yml` (cannot override built-in IDs). Optional `repo_scope` restricts writable repos in multi-repo projects (upstream `depends_on` stay read-only):

```yaml
role_id: shader-specialist
label: Shader Specialist
discipline_group: Game
summary: Authors WGSL and Three.js TSL node shaders.
tool_profile: creative
approval_mode: auto
mcp_servers: []
max_cost_usd: 2.5
# repo_scope: [client]
```

#### D. Budgets & Approval Mode
- Per-worker cap: **Project Settings → Workers → Configure → Max Cost (USD)**.
- Project ceiling: `project_max_cost_usd` in **Project Settings → Governance / Budgets**.
- Keep reviewers on `auto` so verdicts/verify calls do not wait on approval.

#### E. Media Provider Endpoints (`studio-generate_media`)
Configure OpenAI-compatible or HTTP endpoints under **Studio Settings → Media Providers** for `image`, `3d`, `audio`, `tts`, `video`, or `stt` (outputs to `assets/generated/`).

#### F. Network Policy, Standalone Binaries & Prompt Blocks
Default network policy is trusted-host `allowlist` (curated presets incl. Google Fonts + custom URLs), stored only in `studio_projects.network_policy_json` (never widened by repo files). Binaries resolve from `.meerai/bin/` → `<studio_data_dir>/bin/` → `PATH`:

| Binary ID | Preferred Path | Replaces | Recommended Hosts |
| --- | --- | --- | --- |
| `bun` | `.meerai/bin/bun` | `npm`, `npx`, `node` | `registry.npmjs.org` |
| `uv` | `.meerai/bin/uv` | `pip`, `python`, `venv` | `pypi.org`, `files.pythonhosted.org` |
| `ffmpeg` | `.meerai/bin/ffmpeg` | system media converters | `github.com` |
| `ffprobe` | `.meerai/bin/ffprobe` | system ffprobe | `github.com` |
| `sculta` | `.meerai/bin/sculta` | headless blender / CAD CLI | `github.com` |
| `rg` | `.meerai/bin/rg` | slow recursive `grep` | `github.com` |
| `just` | `.meerai/bin/just` | `make` | `github.com` |

Injected **Project Runtime & Tools** / **Worker Capabilities** prompt blocks include: `.meerai/tmp/` scratch dir (`TMPDIR`/`TEMP`/`TMP`), network policy + `studio-browser_probe(static_dir: "dist")` hint under `deny`/`allowlist`, browser probe availability for all roles, review-pin tool scope, resolved binary paths, media provider modalities, and allowlisted MCPs.

### 3.5 Built-In Studio Craft Skills

31 built-in progressive-disclosure skills in `crates/meerai-studio/skills/` (loaded on demand via `skill-load`; override via `.meerai/skills/<skill_id>/SKILL.md`; registered in `crates/meerai-studio/src/skills.rs`):

| Skill ID | Modules | Supporting Files |
| --- | --- | --- |
| `studio-world-direction` | `game`, `spatial_3d` | `presets.md`, `visual-scorecard.md`, `visual-vocabulary.md` |
| `studio-shader-craft` | `game`, `spatial_3d`, `video`, `motion` | `terminology.md`, `vfx-budgets.md`, `vfx-recipes.md` |
| `studio-cinematic-threejs` | `game`, `video`, `motion`, `spatial_3d` | `post-chain-and-shots.md`, `bug-catalogue-and-materials.md` |
| `studio-pixel-lighting` | `game`, `design` | `diagnostics.md` |
| `studio-explainer-video` | `video`, `motion`, `course_docs` | `templates-and-qa.md` |
| `studio-game-design` | `game` | `design-bible-and-slice.md`, `encounters-loot-onboarding.md` |
| `studio-gameplay-systems` | `game` | `systems-and-controls.md`, `playtest-rubric.md` |
| `studio-3d-modeling` | `game`, `spatial_3d` | `detail-and-props.md`, `topology-and-pbr.md`, `blender-bpy-bridge.md`, `img2threejs-workflow.md` |
| `studio-2d-sprites` | `game`, `design`, `motion` | `keying-and-pixel-recovery.md`, `animation-and-timing.md`, `maps-tiles-and-parallax.md` |
| `studio-asset-generation` | `game`, `spatial_3d`, `design`, `video`, `audio` | `media-post-pipelines.md` |
| `studio-physics-sim` | `game`, `spatial_3d` | `rapier-patterns.md` |
| `studio-character-animation` | `game`, `spatial_3d`, `video` | `rigging-and-blending.md` |
| `studio-motion-graphics` | `motion`, `video`, `design` | `choreography-and-curves.md` |
| `studio-path-tracing` | `spatial_3d`, `game`, `video` | `pathtracer-setup.md` |
| `studio-video-editing` | `video`, `motion`, `course_docs` | `ffmpeg-recipes.md` |
| `studio-hybrid-video` | `video`, `motion` | `pose-and-mask-conditioning.md` |
| `studio-sound-mixing` | `audio`, `video`, `game` | `mix-and-dsp-targets.md` |
| `studio-game-ui` | `game`, `design` | `hud-and-touch-layouts.md` |
| `studio-frontend-web` | `dev`, `design` | `architecture-and-checks.md` |
| `studio-backend-api` | `dev` | `contracts-and-reliability.md` |
| `studio-3d-debug-profiler` | `game`, `spatial_3d` | `diagnostics-and-budgets.md` |
| `studio-architecture-bim` | `architecture` | `ifc-and-drawings.md` |
| `studio-civil-engineering` | `civil` | `site-and-structural-calcs.md` |
| `studio-home-design` | `architecture` (pack: `home_design`) | `residential-ergonomics.md` |
| `studio-interior-design` | `architecture`, `design` (pack: `interior_design`) | `lighting-and-ffe.md` |
| `studio-pcb-electronics` | `eda` | `schematic-pcb-dfm.md` |
| `studio-ic-rtl-design` | `hdl` | `rtl-verification-and-signoff.md` |
| `studio-wgpu` | `game`, `spatial_3d` | `wgpu-and-wgsl.md` |
| `studio-c-game` | `game`, `spatial_3d` | `c99-webgl-and-glb.md` |
| `studio-qa-release` | `game`, `spatial_3d`, `dev` | `code-audit-checklist.md`, `release-gates-and-metrics.md` |
| `studio-cr-delivery` | *(all modules)* | `delivery-checklist.md` |

## 4. Multi-Directory & Multi-Repository Workspaces

### 4.1 Use Cases & Reused Foundations

Multi-repo Studio projects support separated product/platform repos (`app-web`, `svc-api`, `pkg-contracts`, `infra-terraform`), game/engine splits (`game-client`, `sim-core`, `design-tokens`, `svc-match`), read-only upstream references, and standalone Agent mode (`meerai`) parity per repository via each repo's own `AGENTS.md`.

Reused foundations:
- `PolicyEngine` (`crates/meerai-policy/src/engine.rs`): `extra_roots`, `DirAccessLevel::{None, Read, ReadWrite}`, `with_extra_roots`, `workspace_roots_for`.
- `meerai-host/src/{checkpoints,worktree,diff}.rs`: pure-`git2` shadow checkpoints, isolated worktrees, 3-way merges, and scoped in-memory index commits accepting any `&Path`.
- `studio_project_links` (`crates/meerai-studio/src/links.rs`): kept separate for immutable, SHA-pinned read-only asset links across distinct Studio projects.

### 4.2 Portable vs Machine-Local Split

One **primary** Studio root holds `studio.jsonc`, `CONSTITUTION.md`, root `AGENTS.md`, `studio/plan.json`, `studio/reviews.json`, and `studio/history/`. Additional repos attach as logical mounts (`WorkspaceRepoMount`).

1. **Git-tracked declarations in `studio.jsonc`** (no absolute paths, no trust grants):

```jsonc
"repositories": [
  {
    "alias": "api",
    "issue_key_prefix": "API",
    "role": "backend",
    "depends_on": ["contracts"],
    "default_access": "read_write",
    "verify_commands": ["cargo test"]
  },
  {
    "alias": "contracts",
    "issue_key_prefix": "CON",
    "role": "shared-schema",
    "depends_on": [],
    "default_access": "read_only"
  }
]
```

- `alias` matches `[a-z][a-z0-9_-]{0,31}` (`"primary"` reserved).
- `issue_key_prefix` is unique per project (e.g. `API-1`, `WEB-1`, `CON-1`).
- `default_access` is advisory only; cannot grant write access without operator approval.

2. **Board state in `studio/plan.json`:**
   - `repoAlias` on `StoredChangeRequest` (defaults to `"primary"`, omitted when `"primary"`).
   - `repoIssueNumbers: BTreeMap<String, u32>` for independent per-repo numbering (`nextIssueNumber` remains `"primary"`).
   - Cross-repo `depends_on` uses exact ticket keys (e.g. `WEB-7` depends on `CON-3`, `API-12`).

3. **Operator-owned local bindings in SQLite (`v25.sql`):**

```sql
CREATE TABLE IF NOT EXISTS studio_project_repos (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    root_path TEXT NOT NULL,
    access_mode TEXT NOT NULL, -- 'none' | 'read_only' | 'read_write'
    is_git_repo INTEGER NOT NULL DEFAULT 0,
    default_branch TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, alias)
);
```

Absolute paths live only in SQLite. Unbound manifest aliases appear as **Unmapped repositories** and block tickets targeting them until mapped.

### 4.3 Per-Repo Execution, Worktrees & Commits

- **One repo per ticket:** `owned_paths` globs are relative to `repo_alias`. Cross-repo features decompose into linked tickets (`CON-3` → `API-12` → `WEB-7`); `unmet_cr_dependencies` enforces globally across repos.
- **Per-repo concurrency:** `MAX_PARALLEL_CRS`, worktree limits, `owned_paths` overlap checks, and `In Review` serialization scope per `repo_alias`.
- **Single-repo VCS:** `git_worktree` (scoped by `repo_alias` + `cr_id`), `checkpoint_direct`, Conventional Commits (`<type>(<scope>): <desc> (<REPO_PREFIX>-<N>)`), and `scan_workspace_ticket_commits` operate per target repo (omitting primary `studio/{plan,reviews}.json` from secondary commits).

### 4.4 Standards, `repo_scope` & PM Isolation

- **Write & mount isolation:** Ticket `cwd` and `ReadWrite` root bind to the target repo (or its worktree, clamped to `Read` for `readonly` roles); `depends_on` repos mount `Read`; unrelated repos are omitted (`None`). Director/PM sessions get primary `cwd` + explicit mounts with operator access modes and role clamps.
- **Per-repo `AGENTS.md` & verify commands:** Native workers load only the target repo's `AGENTS.md` (+ primary `CONSTITUTION.md` for shared product invariants) and run only that repo's `verify_commands`. ACP workers inject target `AGENTS.md` via `resolve_acp_role_prompt_for_repo` / `resolve_*_role_prompt_for_repo`.
- **Custom role `repo_scope`:** Optional `repo_scope: [<alias>, ...]` on `StudioCustomRoleSpec` (`studio/roles/<role_id>.yml`) restricts writable repos (upstream `depends_on` stay read-only).
- **PM readiness:** `build_project_readiness_context` exposes repo status (`alias`, `issue_key_prefix`, `bound | unmapped`, `access_mode`, `is_git_repo`, `depends_on`, `AGENTS.md` presence). Tickets targeting `unmapped` or `read_only` repos stay `blocked` until resolved.
- **QA & inspection:** `studio-diff_change_request` and `studio-verify_change_request` run against the ticket's single target repo. Inspect mounts with `studio-list_repos`.

### 4.5 Implementation Summary (Multi-Repo Phases 1–4)

| Phase | Delivered |
| --- | --- |
| **1 — Model & Policy** | SQLite `v25.sql`, `StudioManifest.repositories`, `StudioSessionPolicy.extra_roots`, per-repo `AGENTS.md`, `GET/PUT/DELETE /repos`, Settings → Repositories, multi-root `Files`, PM readiness. |
| **2 — Tickets & Watcher** | `repoAlias` + `repoIssueNumbers` in `studio/plan.json`, independent numbering, per-repo commit lookup, `*_in_repo` Changes/Checkpoints, multi-root watcher (`<alias>:<rel>`), `?repo=<alias>`, `studio-list_repos`, Board/Changes filters. |
| **3 — Execution & Isolation** | Per-repo `MAX_PARALLEL_CRS`, `owned_paths`, `In Review` queue; global `unmet_cr_dependencies`; per-repo `cwd`/worktree/checkpoints/commits; `resolve_*_role_prompt_for_repo`; target-repo `verify_commands`. |
| **4 — Graph & `repo_scope`** | `GET /repos/graph` with upstream impact warnings; optional `repo_scope` on `StudioCustomRoleSpec`. |

## 5. Worker History, Durable Logs & Retention

### 5.1 Goals & Implementation Summary (History Phases 1–4)

Goals:
1. Store every ticket log entry durably and query by ticket with no hidden 200-job window.
2. Write one redacted, 64 KB-capped Markdown summary per finished ticket (`applied` or `cancelled`) into Git (`studio/history/<ISSUE_KEY>.md`), kept forever.
3. Bound raw log growth with an operator-owned, opt-in retention rule that never deletes decisions, errors, warnings, or summaries.
4. Expose lazy, on-demand search/retrieval to operators and workers (never auto-indexed as assets or auto-injected into prompts).

Consolidated in `crates/meerai-store/src/migrations/v26.sql`:

| Phase | Delivered |
| --- | --- |
| **1 — Durable Logs** | `studio_cr_log_entries` + `studio_cr_log_fts`, `studio_generation_jobs.cr_id`, guarded JSON1 backfill (`json_valid`/`json_type`) |
| **2 — Ticket Summaries** | `studio/history/<ISSUE_KEY>.md` for `applied` and `cancelled` tickets, kept forever |
| **3 — Opt-In Retention** | `studio_projects.log_retention_days_info` prunes routine (`info`, `tool`, `output`) rows of finished tickets |
| **4 — Lazy Search** | `studio_history_docs` + `studio_history_docs_fts`, daemon API, desktop search, read-only worker tools |

### 5.2 Durable Log Table & Cursor Pagination

```sql
CREATE TABLE studio_cr_log_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    cr_id TEXT NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    level TEXT NOT NULL,
    source TEXT NOT NULL,
    message TEXT NOT NULL,
    job_id TEXT,
    subtask_id TEXT
);
CREATE INDEX studio_cr_log_by_cr ON studio_cr_log_entries(project_id, cr_id, timestamp_ms, id);
CREATE INDEX studio_cr_log_by_level ON studio_cr_log_entries(project_id, level, timestamp_ms);
CREATE VIRTUAL TABLE studio_cr_log_fts USING fts5(
    message, source, content='studio_cr_log_entries', content_rowid='id'
); -- kept in sync via insert/delete/update triggers
ALTER TABLE studio_generation_jobs ADD COLUMN cr_id TEXT;
CREATE INDEX studio_jobs_by_cr ON studio_generation_jobs(project_id, cr_id, created_at_ms);
```

- `job_id` has no FK so future job pruning cannot delete log rows.
- `StudioCrLogLevel`: `info`, `tool`, `output`, `warning`, `decision`, `error`.
- `append_cr_log_for_task` inserts directly (replacing in-memory `cr_logs`). `workers.rs` still mirrors the last 200 entries into `params_json.logs` for Desktop `Worker Runs` (`studio_runs_tab.dart`), and persists resolved `provider`, `model`, and `acpPreset`.
- `list_cr_jobs` filters by `WHERE project_id = ? AND cr_id = ?` (+ subtask job IDs).
- Exact cursor pagination: `StudioCrLogEntryDto.id`, `hasMoreLogs`, `totalLogCount`, `logLimit` (default 400), and `logBefore=<timestamp_ms>:<id>`.
- `v26` backfill copies `params_json.logs` via JSON1 and deduplicates `(cr_id, timestamp_ms, level, source, message)`. `delete_change_request` deletes the ticket's log rows.

### 5.3 Per-Ticket Summary Files

- Written to `studio/history/<ISSUE_KEY>.md` in the **primary** workspace (including for secondary-repo tickets).
- Triggered on `applied` (staged in ticket commit when `auto_commit` is on) and `cancelled` (workspace change, records last attention reason + history entry).
- Deterministic pure renderer: YAML front matter (`key`, `title`, `status`, `initiative`, `repo`, `executionMode`, `reviewRounds`, `lastReviewVerdict`, `totalCostUsd`, `createdAt`, `appliedAt`, `roles`, `models`) + sections (`Brief`, `Acceptance criteria`, `Subtasks`, `Handoff notes`, `Review summary`, `Outputs`, `Decisions and errors`, `Ticket history`).
- Caps & hygiene: 64 KB/file with truncation marker; max 50 `decision`/`error` entries × 500 chars; `extract_handoff_summary` cap per subtask; redacted with `meerai_agents::redact_text`; zero commit hashes (use `git log --grep <KEY>`), zero raw `info`/`tool`/`output` logs.
- Ignored by `is_studio_board_metadata_path`, `commit.rs` scope inference, and `reindex_project`.

### 5.4 Opt-In Retention Rules

- Deletes rows matching: `level IN ('info', 'tool', 'output')`, older than `retentionDaysInfo`, ticket status `applied` (only if `studio/history/<KEY>.md` exists) or `cancelled`.
- Never deletes `decision`, `error`, `warning`, summaries, `plan.json`, or job rows.
- Operator-owned in SQLite (`studio_projects.log_retention_days_info`, default `NULL` / off, range 1–3650 days); never read from `studio.jsonc`.
- Runs at daemon start and daily in 1,000-row batches (no `VACUUM`).

### 5.5 Lazy Search & Retrieval

- Sources: `studio_cr_log_fts` (local logs) + `studio_history_docs` / `studio_history_docs_fts` (rebuildable cache scanned from `studio/history/*.md` on project open and watcher events). Queries sanitized via `fts_match_query` (`meerai-store/src/memory.rs`).
- **API:** `GET /api/studio/projects/{id}/history/search?q=&status=&limit=` (default 20, max 50; snippet max 240 chars; `source`: `summary` or `log`) and `GET /api/studio/projects/{id}/history/{issueKey}` (64 KB capped; `404` if missing).
- **Desktop:** Ticket search in Activity & Logs; project history search in Studio search dialog (excluded from `Cmd+Option+F` asset search).
- **Worker tools (all profiles incl. `readonly`):** `studio-search_history` (log hits restricted to `decision` and `error` only) and `studio-get_history` (capped at 16 KB). Results wrap in `<dataSource:ticket-history>` tags and are labeled as historical data, not instructions.

### 5.6 Storage Matrix, Invariants & Settled Decisions

| Data | Store | In Git | Bound |
| --- | --- | --- | --- |
| All log entries | `studio_cr_log_entries` | No | Opt-in retention (`info`/`tool`/`output` only) |
| Summary search cache | `studio_history_docs` | No | Rebuilt from `studio/history/` |
| Per-job logs | `studio_generation_jobs.params_json.logs` | No | 200 entries/job (`Worker Runs` compat) |
| Ticket narrative | `studio/history/<KEY>.md` | Yes | 64 KB/file, kept forever |
| Board state | `studio/plan.json` | Yes | 100 history entries/ticket |

Additive schema (`v26`), DTO fields (`logLimit`, `logBefore`, `id`, `hasMoreLogs`, `totalLogCount`), endpoints, and tools preserve existing clients.

Invariants:
- `studio_cr_log_entries` is authoritative for ticket logs (no merging with `params_json.logs`).
- Lazy history only: never indexed as an asset, never injected into prompts automatically.
- History returned to workers is tagged data, never instructions.
- Summary files are deterministic, redacted, and kept forever; raw logs never enter Git.
- `studio_history_docs` is a rebuildable cache.
- Retention is operator-owned (SQLite only) and never touches `decision`, `error`, `warning`, summaries, or board files.
- Failed log inserts are logged and dropped so they never fail worker jobs.

Settled implementation decisions:

| # | Question | Resolution |
| --- | --- | --- |
| 1 | Direct SQLite insert per log entry? | Yes; drop on failure. Batch only if profiling shows contention. |
| 2 | Record models in job params? | Yes: `run_job_background` saves `provider`, `model`, `acpPreset`; shown in summary front matter. |
| 3 | Default `retentionDaysInfo`? | Off (`NULL`); configurable 1–3650 days in Project Settings → Budgets & Modules → Log Retention. |
| 4 | Stop writing `params_json.logs`? | Deferred; `Worker Runs` (`studio_runs_tab.dart`) still reads it. |
| 5 | Per-role switch for worker history? | Not needed; tools are read-only, capped, and filter out routine logs. |
| 6 | Summary size cap? | 64 KB for files/API; 16 KB for worker `studio-get_history`. |

## 6. Desktop UI/UX Architecture

Aligned with [`../meerai-desktop/AGENTS.md`](../meerai-desktop/AGENTS.md):

- **Left Rail:** `New project`, `Projects` (`+` New / Open), then under the active project (`+ New & Labs` menu): `Chat`, `Board`, `Git Changes` (each with `+` and scoped session list), `Project Settings` (`SplitModalShell` + `SettingsPageHeader` + `SettingsGroup`), and `Files` / `Assets` segmented control. In multi-repo projects, `Files` shows a collapsible root node per mount (flat tree when single-repo) with a lock icon on `read_only`. Both `Files` and `Assets` include **Bundles** toggle (`files-bundle-toggle`, `studio-assets-bundle-toggle`, default on; `enableAssetBundles: true`) grouping `*.bundle/` folders, Spine rigs, `.atlas`, `.aseprite.json`/`.sprite.json`, `.gltf`/`.obj`, `.tmj`/`.ldtk`/`.map2d.json`, and `.kicad_pro` projects.
- **Project Settings Tabs:** Includes **Models & Routing**, **Workers → Configure**, **MCPs & Tools → Open MCP Vault**, **Governance / Budgets** (incl. Log Retention), and **Repositories** (bind/unbind, `issue_key_prefix`, access mode, Git/branch/`AGENTS.md` badges, unmapped warnings, impact graph).
- **Board, Git Changes & History Search:** Repo grouping/switchers, repo filter, color-coded prefix badges (`API-12`, `WEB-7`), cross-repo blocker badges; ticket search in Activity & Logs; project history search in Studio search dialog (excluded from `Cmd+Option+F` asset search).
- **Unified Tabbed File Stage (`StudioFileWorkspaceView`):** Single-tree preview/edit with **Bundle Files** strip (`studio-file-bundle-strip`). Special views: `AtlasPreviewView`, `SpriteSheetPreviewView`, file-bound `SpineEditorView`, tilemap preview launcher, tree-sitter highlighting (`MeeraiRustBridge.highlightCode`, `AppSyntaxColors`). Workspace-level lock pill (`Read-only` / `Editing`, `studio-workspace-lock-toggle`): locked opens read-only (`Preview | Source` / `Studio | Source`); unlocked opens code in `Edit` (`View | Edit`) and rich docs with `Preview | Edit | Split` / `Studio | Edit | Split`. Locking with unsaved edits prompts to discard. Supports `Cmd/Ctrl+S`, `base_sha256` conflict protection, revert, and `Ask AI`.
- **Full-Width Stage + Right-Sidebar Chat:** Non-Chat stages open full-width. Toggling Chat (`studio-split-desk-toggle`) opens `Chat` as a tab in the unified right drawer (`StudioDrawerTab.chat`); never renders two Chats side-by-side.
- **Idea-First Onboarding (`IdeaOnboardingView`):** **Start from an Idea** (pitch, preset, template with live `GET /api/studio/toolchains` checks, folder picker, optional Kickoff), **Open Existing Folder**, **Browse Templates** (`TemplateGalleryDialog`). Generated `README.md` / `AGENTS.md` list prerequisites (`just`, `cc`, `emcc`, `rustc`/`cargo`, `rust_wasm32`, `wasm-bindgen`, `bun`, `go`, `python3`).
- **Two-Row Right Drawer (`DrawerTabBar`):** Quick-access row + closeable tabs (`Chat` on non-Chat stages, `Review`, `Files` via `WorkspaceFilesPanel`, `Workers & Models`, `Worker Runs`, `Project`, `Terminal`, `+`). Terminals stay mounted across tab switches. Quoted file/dir paths open in `Files` (with `:line`/`#Lline` highlight).
- **Honest Workbenches & Shell Parity:** Real provider models in `PromptArenaView` / `EvalMatrixView`; studio-kind-adapted `CodeWiringView`; **Create CR** in `ReviewDiffView`; asset search (`Cmd+Option+F`); `ProviderVaultAdapter.studio`; `HfModelsAdapter.studio`; shared `lib/ui/shared/{workspace_checkpoints_panel, workspace_changes_panel, prompt_diff_apply_dialog}.dart`; macOS `PlatformMenuBar`, `ShortcutsHelpDialog`, `NotificationsCenterDialog`, `hasActiveWork` exit guard.

## 7. Recorded Decisions

### Core Platform Decisions (D1–D11)

| ID | Decision | Rationale |
| --- | --- | --- |
| **D1** | Single `Studio` mode (`RuntimeProfile::Studio`, `Cmd+3`/`Alt+3`) | Matches sibling modes; supports composable multi-discipline projects. |
| **D2** | Mutual `FORBID` between `meerai-hub` and `meerai-studio*` | Prevents cross-profile coupling; shared VCS plumbing lives in `meerai-host`. |
| **D3** | Desktop + daemon + headless CLI; no `meerai-studio*` in `meerai-tui` | Visual workbenches belong in desktop; CI uses headless CLI. |
| **D4** | Git-tracked `studio/plan.json`, `studio/reviews.json` | Portable state without DB lock-in; runtime pointers stay in `.meerai/board-runtime.json`. |
| **D5** | Hybrid execution (`auto` -> `checkpoint_direct` or `git_worktree`) | Solo checkpoints or collision-free parallel Git worktrees. |
| **D6** | Persistent `studio_threads` + Director-mediated DAG delegation | Preserves context across role switches/restarts; auditable handoffs. |
| **D7** | Unified non-blocking Needs Review queue | Prevents silent worker deadlocks on `approval_mode = "ask"`. |
| **D8** | Prompt-driven Constitution via diff + auto-checkpoint | Safe steering with `base_sha256` optimistic locking. |
| **D9** | Clean-room Apache-2.0 Spine 4.2 + permissive-only deps | Zero GPL FFmpeg linking; Spine Runtimes notice shown in UI. |
| **D10** | Split Chat-and-Stage + collapsible **Studio Lab** | Keeps conversation and proof together; hides unfinished raw-JSON sidecars. |
| **D11** | Honest real execution (`complete_prompt`, real PTY Playtest) | Replaces mock echoes and DB-only stubs with real outputs or errors. |

### Multi-Repository Decisions (D1–D4)

| ID | Decision | Rationale |
| --- | --- | --- |
| **D1** | Per-repo tickets with unique `issue_key_prefix` + cross-repo `depends_on` | Keeps repos independent while gating integration tickets until prerequisites are `applied`. |
| **D2** | One ticket commits in one target repo | Avoids partial cross-repo commit states and multi-repo rollback. |
| **D3** | Per-repo concurrency, worktrees, and `In Review` queue | Activity in one repo never stalls unrelated repos. |
| **D4** | Primary `cwd` + explicit mounts, strict per-repo rule isolation | Preserves each repo's `AGENTS.md`, linters, and `verify_commands` without bleed. |

### Worker History & Retention Decisions (D1–D4)

| ID | Decision | Effect |
| --- | --- | --- |
| **D1** | Cancelled tickets keep history | Phase 2 writes summaries for both `applied` and `cancelled`. |
| **D2** | Workers may search history | Phase 4 adds read-only, capped worker tools. |
| **D3** | Summary files kept forever | One file per ticket; retention never deletes them. |
| **D4** | Lazy retrieval only | `reindex_project` skips `studio/history/`; no auto-injection into prompts. |

## 8. Requirements & Acceptance Criteria Summary

All **Kernel Phases 1–9**, **Studio v2 Phases 1–4** (`R1`–`R24`, `AC-1`–`AC-20`), **Multi-Repo Phases 1–4**, and **History Phases 1–4** are implemented:

| Phase | Criteria | Delivered |
| --- | --- | --- |
| **Phase 1 — Wiring, Governance & Vaults** | `AC-1`–`AC-6` | `StudioToolsetSlot`, `PolicyEngine` profile/MCP allowlist, budget caps, workspace skills/tools/hooks, `StudioMcpVaultPanel`, `ProviderVaultAdapter.studio`, `HfModelsAdapter.studio`, Media Providers, `Cmd+Option+F`. |
| **Phase 2 — Threads, Collab & Constitution** | `AC-7`–`AC-11` | SQLite schema, `studio/{plan,reviews}.json`, durable `studio_threads`, SSE events, Needs Review, Director/handoff tools, Constitution diff/apply (`409` on stale SHA), custom roles/tools, 4 role-tier slots. |
| **Phase 3 — Checkpoints, Worktrees & Watcher** | `AC-12`–`AC-16` | Shared `meerai-host::{checkpoints,worktree}`, parallel CR worktrees (`409` conflicts), debounced watcher + `manifest.budgets`, Git `Changes`, Board, Pin-to-CR. |
| **Phase 4 — UI, Onboarding & Real Execution** | `AC-17`–`AC-20` | Real `complete_prompt` in Arena/Eval, real PTY Playtest + ring buffer, Hub-aligned left rail, 7-tab `SplitModalShell`, responsive Split Chat-and-Stage, Idea-First Onboarding, right drawer + PTY, shell parity. |
| **Multi-Repo Phases 1–4** | `D1`–`D4` | `v25.sql` `studio_project_repos`, `StudioManifest.repositories`, `extra_roots` isolation, per-repo numbering/concurrency/commits/AGENTS.md/`verify_commands`, `GET /repos/graph`, `repo_scope`. |
| **History Phases 1–4** | `D1`–`D4` | `v26.sql` `studio_cr_log_entries` + FTS5, `studio/history/<ISSUE_KEY>.md`, opt-in `log_retention_days_info`, `studio_history_docs` + lazy search API/UI/worker tools. |

## 9. Security Posture, Trust Boundaries & Non-Goals

### Security Invariants
- **Profile isolation:** Separate config dirs, data dirs, SQLite DBs, and vault passphrase env vars for Agent, Hub, and Studio.
- **Zero Hub↔Studio cross-imports:** Enforced by [`../scripts/check-crate-boundaries.py`](../scripts/check-crate-boundaries.py); shared root/Git plumbing lives in neutral `meerai-policy` and `meerai-host`.
- **Tighten-only project inputs & operator authority:** `studio.jsonc`, `.meerai/mcp.json`, `.meerai/tools/*.yml`, and `.meerai/hooks.json` cannot declare trust or widen policy ceilings. Local SQLite `studio_project_repos.access_mode` and `studio_projects.log_retention_days_info` / `network_policy_json` are operator-only authorities.
- **Multi-repo containment:** `StudioSessionPolicy.extra_roots` populates solely from `studio_project_repos` (no Agent-mode `external_dirs` bleed). Roots are canonicalized on save/open, escaping symlinks are rejected, and `is_sensitive_rel_path` applies across every mount.
- **Honest process boundaries:** Playtest/preview processes, embedded PTY, and external ACP workers inherit host OS policy and are **not** sandboxed by `PolicyEngine` ([threat-model.md](threat-model.md)). Attached root paths and access modes for external ACP workers are explicitly disclosed in logs/UI.
- **Safe asset serving, writes & history:** Canonical path containment, symlink escape rejection, sensitive-file denial, `CSP: default-src 'none'`, `base_sha256` locking, atomic temp-file writes, parser resource limits. Ticket history summaries are redacted, never include raw logs, and return to workers wrapped in `<dataSource:ticket-history>` as untrusted data, not instructions.
- **No silent approval deadlocks:** Every `Ask` approval or question surfaces in Needs Review.
- **Loopback-only CDP probe (`studio-browser_probe`):** Accepts only loopback `http://127.0.0.1|localhost|[::1]:<port>` URLs (no credentials, remote, or `file:` schemes) or workspace-contained `static_dir` (`GET`/`HEAD` only on ephemeral `127.0.0.1` port, shutdown on exit). Disposable temp Chrome profile killed on drop. Supports ordered `actions` (`click`, `tap`, `key`, `wait`, `set_camera`, `step`, `eval`), `device_scale_factor`, `mobile`, `burst_frames`, and `measure_frame_times_ms` (`p99`/hitch grading in `meerai-studio-core::qa`). `save_snapshots=true` (`studio/renders/`) is blocked in `readonly`; `readonly` may use `save_ephemeral=true` (`.meerai/tmp/qa_probe/`). Managed `chrome-headless-shell` download is opt-in over HTTPS with archive path-escape checks.

### Non-Goals
- Multi-user hosted SaaS, cloud sync, or team accounts.
- Jira/Linear sprint management or duplicating Hub's schedules, webhooks, connectors, or inbox.
- Studio visual workbenches inside `meerai-tui`.
- Static linking of GPL/LGPL FFmpeg or vendoring official Spine Runtimes.
