# Studio Mode Plan (Multi-Project Creative & Engineering Workbench)

Specifies a third isolated runtime mode — **Studio** (`RuntimeProfile::Studio`, `DesktopAppMode.studio`) — alongside **Agent** and **Hub**: a unified **Multi-Project, Multi-Studio Creative & Engineering Platform** built on one local-first kernel. Operators create multiple isolated or cross-linked projects across five flagship studios — **Game Studio**, **Video Generator + NLE Studio**, **Audio Generator + DAW Studio**, **Design Studio**, and **AI Developer Studio** — plus extensible blueprints (**Motion Graphics**, **3D Product/Spatial Visualization**, **Comic/Manga/Interactive Story**, **Interactive Courses/Explorable Docs**, and **Custom / Composable Hybrid Studios**) inside `meerai-desktop` and `meerai daemon`.

| | |
| --- | --- |
| **Status** | In progress (Phases 1–4 implemented; Phases 5–9 planned) — verified on 2026-12-25 |
| **Audience** | Maintainers of `meerai-common`, `meerai-store`, `meerai-protocol`, `meerai-core`, `meerai-mcp`, `meerai-engine`, `meerai-daemon`, `meerai-cli`, `meerai-desktop`, planned `meerai-studio-core` / `meerai-studio-render` / `meerai-studio-physics` / `meerai-studio` crates, and security reviewers |
| **Scope** | `crates/meerai-common`, `crates/meerai-store`, `crates/meerai-protocol`, `crates/meerai-core`, `crates/meerai-mcp`, `crates/meerai-engine`, `crates/meerai-daemon`, `crates/meerai-studio-core` (planned), `crates/meerai-studio-render` (planned), `crates/meerai-studio-physics` (planned), `crates/meerai-studio` (planned), `meerai-cli`, `meerai-desktop/` (including `meerai-desktop/rust/`), `scripts/check-crate-boundaries.py`, `.github/workflows/`, `docs/` |
| **Related** | [architecture.md](architecture.md) · [agent-vs-hub.md](agent-vs-hub.md) · [hub-v2-flutter-desktop-plan.md](hub-v2-flutter-desktop-plan.md) · [design-tokens.md](design-tokens.md) · [threat-model.md](threat-model.md) · [harness-spec.md](harness-spec.md) · [prompt-registry.md](prompt-registry.md) · [AGENTS.md](../AGENTS.md) · [DESIGNS.md](../meerai-desktop/DESIGNS.md) |

## 1. Overview

Creators, designers, game developers, and AI engineers constantly switch between disconnected AI generators, video editors, DAWs, Figma/vector canvases, Blender scripts, Spine editors, prompt playgrounds, eval dashboards, and code editors. Every handoff breaks style consistency, asset provenance, cost visibility, and code traceability. Adding **Studio** as a third isolated Meerai profile unifies every discipline under one **Multi-Project Kernel** and **five shared super-engines** — keeping source files in Git, secrets in an isolated encrypted vault, and profile isolation strict.

**One kernel, five shared super-engines, unlimited studios:**

1. **Universal Non-Linear Timeline & Sequencer (`studio-core::timeline`)** — powers Video NLE, Audio DAW, Animation/Spine/Cutscene timelines, and programmatic Motion Graphics (**`Motion Canvas` `MIT` / `Remotion`**).
2. **Universal Spatial Canvas & `wgpu` GPU Stage (`wgpu` + `vello`/`vello_cpu` + `taffy` + `parley` + `wgpu-3dgs-core`)** — Linebender GPU compute 2D vectors, Flexbox/CSS Grid layout, BiDi text shaping, PBR 3D meshes, and **3D Gaussian Splatting (`KHR_gaussian_splatting` / `.spz`)** alongside Flutter Canvas.
3. **Universal Node Graph Engine (`studio-core::graph`)** — powers AI Dev Agent/RAG/**A2A** workflows, Game Animation State Machines, **`dotLottie v2`** state machines, Narrative/Dialogue/Quest graphs, Screen/Prototype flows, and **`firewheel` + `fundsp`** audio DSP routing.
4. **Universal Multimodal Review, Visual Diff & Evaluation Lab** — anchored spatial/temporal/eval pins, Pixel-Diff Heatmap, Audio A/B LUFS compare, and **OpenTelemetry GenAI + Promptfoo-compatible** Eval Matrix / Trace Diff.
5. **Universal Exporter, Renderer & Codegen Bridge** — Three.js WebGPU/TSL/`GaussianSplat`/Canvas-UI/Rapier (plus Godot/Bevy/Unity), opt-in FFmpeg/OpenTimelineIO (`.otio`)/`Motion Canvas`/`Remotion`, WAV/OGG/Stems, **Penpot + W3C DTCG `2025.10`** tokens + Flutter/Tailwind/SwiftUI/Compose UI, PDF/ePub/VN, and typed TS/Python/Rust AI Agent/**A2A/MCP Apps** SDKs.

**Composable hybrid projects:** Operators can open separate single-discipline projects or combine modules inside one workspace (for example, `["game", "video", "audio", "design"]` for an **Indie Game Launch** workspace that ships the game, trailer, soundtrack, store art, and HUD from one shared Constitution and asset provenance DAG).

**Target outcome:** A single operator switches `meerai-desktop` to **Studio** (`Cmd+3` / `Alt+3`), picks a template from the **Studio Template Gallery** (or creates a custom hybrid blueprint), configures per-MCP credentials in the isolated vault, orchestrates specialist multi-LLM + MCP workers governed by a **Project Constitution** (`.meerai/studio/constitution.md`), previews/edits every supported file type live, reviews multimodal diffs and eval matrices, and exports or wires outputs into production code while tracking every prompt, seed, lineage edge, and dollar spent.

**Done condition:** `RuntimeProfile::Studio` runs isolated from Agent and Hub with SQLite schema v21; `meerai-studio-core`, `meerai-studio-render`, `meerai-studio-physics`, and `meerai-studio` satisfy `scripts/check-crate-boundaries.py` and `deny.toml`; `"studio"` is reserved in `meerai-mcp`; `/api/studio/*` and `meerai studio` CLI commands operate cleanly; `meerai-desktop` ships the Multi-Project Kernel, all 5 flagship studios (`ai_dev`, `design`, `audio`, `video`, `game`), extended blueprints (`motion`, `spatial_3d`, `comic_story`, `course_docs`, `custom`), composable modules, module-filtered `LazyToolset` + `prompt.rs` base roles, universal file previews, and expanded curated MCP vault catalog; `AC-1` through `AC-26`, `make verify`, `make desktop-test`, and dual-lockfile `cargo deny` pass; owning docs and `threat-model.md` match the tree.

## 2. Implemented Baseline (Verified Evidence)

All facts below were verified against the repository tree on 2026-12-25.

### 2.1 Runtime profiles, CLI, and store

- **Two isolated profiles only:** `RuntimeProfile` defines only `Agent` and `Hub` in [`crates/meerai-common/src/profile.rs`](../crates/meerai-common/src/profile.rs) and is branched across [`crates/meerai-common/src/llm_network.rs`](../crates/meerai-common/src/llm_network.rs) and [`crates/meerai-engine/src/runtime.rs`](../crates/meerai-engine/src/runtime.rs), [`host.rs`](../crates/meerai-engine/src/host.rs), [`host/opener.rs`](../crates/meerai-engine/src/host/opener.rs), and [`mcp_auth.rs`](../crates/meerai-engine/src/mcp_auth.rs). Separate config dirs, data dirs, SQLite DBs (`meerai.db` vs `hub/meerai.db`), and vault passphrase env vars (`MEERAI_VAULT_PASSPHRASE` vs `MEERAI_HUB_VAULT_PASSPHRASE`) are resolved by `RuntimePaths::resolve`. `MEERAI_HUB_VAULT_PASSPHRASE` is explicitly scrubbed in [`crates/meerai-core/src/redact.rs`](../crates/meerai-core/src/redact.rs) (`SENSITIVE_ENV_NAMES`), [`crates/meerai-providers/src/llama_server.rs`](../crates/meerai-providers/src/llama_server.rs), and [`crates/meerai-providers/src/hf_download.rs`](../crates/meerai-providers/src/hf_download.rs).
- **Engine runtime composition:** `boot_profile_runtime` in [`crates/meerai-engine/src/runtime.rs`](../crates/meerai-engine/src/runtime.rs) boots a `ProfileRuntime` (`SessionHost`, `ProviderCatalog`, `SecretStore`, `HookEngine`, `ExecutionWorld`). `boot_hub_runtime` in [`crates/meerai-engine/src/hub.rs`](../crates/meerai-engine/src/hub.rs) mounts `HubEngine` via a `Weak<HubRunner>` cycle-breaker and factory callbacks. There is no `Studio` profile or runtime module.
- **CLI profile targeting:** [`meerai-cli/src/cli.rs`](../meerai-cli/src/cli.rs) and [`meerai-cli/src/main.rs`](../meerai-cli/src/main.rs) support `auth [--hub]` and `config [--hub]`, plus `daemon` commands. There is no `--studio` flag or `meerai studio` subcommand.
- **SQLite store at schema v20:** [`crates/meerai-store/src/schema.rs`](../crates/meerai-store/src/schema.rs) sets `VERSION = 20`, with the latest migration in [`crates/meerai-store/src/v20.sql`](../crates/meerai-store/src/v20.sql) covering Hub `terminated_at_ms` backfill and Hub query indexes (`hub_triggers`, `hub_runs`, `hub_tasks`, `hub_connector_items`). No studio project, worker config, generation job, dependency edge, project link, eval run, review pin, snapshot, or playtest run tables exist.

### 2.2 Worker templates, MCP infrastructure, prompts, AI primitives, and multimodal support

- **Specialist worker template pattern:** [`crates/meerai-hub/src/templates.rs`](../crates/meerai-hub/src/templates.rs) establishes the `WorkerTemplate` and `DEFAULT_WORKER_TEMPLATES` pattern with per-role `tool_profile`, `approval_mode`, `workspace_isolation`, `notify_manager`, and `instructions`.
- **MCP config, auth, and reserved prefixes:** [`crates/meerai-mcp/src/config.rs`](../crates/meerai-mcp/src/config.rs) defines `McpServerConfig` (`Stdio` / `Http`), `McpAuthConfig` (`None` / `Bearer` / `Env` / `OAuth`), `ToolFilter` (`All` / `Only`), and `RESERVED_SERVER_NAMES` (`code`, `lsp`, `sac`, `skill`, `loop`, `memory`, `question`, `retrieval`, `subagent`, `workspace`, `hub`). `"studio"` is not yet reserved, so an external MCP server could collide with the `studio-*` namespace until added.
- **Existing MCP Vault & OAuth infrastructure:** [`crates/meerai-common/src/secrets.rs`](../crates/meerai-common/src/secrets.rs) already defines `CredentialKind::Mcp` and `McpCredential::{Bearer, Env, OAuth}`. [`crates/meerai-providers/src/secrets/vault.rs`](../crates/meerai-providers/src/secrets/vault.rs) encrypts `kind = 'mcp'` rows in `vault_secrets`, and [`crates/meerai-engine/src/mcp_auth.rs`](../crates/meerai-engine/src/mcp_auth.rs) implements `McpAuthService` (scoped vault keys, OAuth 2.1 start/complete/refresh, and status probes).
- **Existing Prompt Registry & `LazyToolset`:** [`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs) enforces `no_prompt_prose_lives_outside_the_registry`, per-prompt byte budgets, and `<= 160`-byte tool descriptions (`make prompt-lint`). Built-in toolsets exceeding ~800 tokens are wrapped in `meerai_core::LazyToolset` ([threat-model.md](threat-model.md) §2.10).
- **Existing AI Developer Studio primitives:** Existing `ProviderCatalog` + `genai` (`crates/meerai-providers`), `SessionEvent` + `ContextBreakdown` (`crates/meerai-session`), `schemars` + `serde_yaml`, and `McpRegistry` (`crates/meerai-mcp`) already supply the bulk of the runtime foundation required for **AI Developer Studio** (`ai_dev`) without adding external eval SaaS dependencies.
- **Existing multimodal Vision pipeline (text-only `ToolOutput`):** [`crates/meerai-agents/src/multi_turn_agent/turn.rs`](../crates/meerai-agents/src/multi_turn_agent/turn.rs) supports `AgentCommand::SubmitPromptWithImages` (`PromptImage`, `ContentBlock::Image`, `BlobStore::put_image`) and `ModelInfo.supports_vision` ([`crates/meerai-providers/src/probe.rs`](../crates/meerai-providers/src/probe.rs)). However, `ToolOutput` ([`crates/meerai-core/src/tools.rs`](../crates/meerai-core/src/tools.rs)) is text-only (`Text | Fail | Stop`), so tool calls cannot directly return binary image frames.

### 2.3 Daemon HTTP/SSE API, crate boundaries, and licensing

- **HTTP/SSE server and auth gate:** [`crates/meerai-daemon/src/server.rs`](../crates/meerai-daemon/src/server.rs) mounts `/api/*`, `/api/hub/*`, and `/mcp` behind `ServeAuth`, optional Bearer token auth, optional Cloudflare Access JWT verification, strict `Host`/`Origin` checks, optional HTTPS-only CORS allowlist, and `CSP_HEADER = "default-src 'none'; frame-ancestors 'none'"`. It exposes `DaemonRuntimeInfo` and `HealthResponse` (`hubEnabled`). No `/api/studio/*` routes or binary asset streaming endpoints exist.
- **Workspace file APIs:** [`crates/meerai-daemon/src/server/workspace.rs`](../crates/meerai-daemon/src/server/workspace.rs) implements workspace file listing, directory browsing, content/file search, Git diffing, and host actions.
- **Feature gating & `ExecutionWorld` default:** [`meerai-cli/Cargo.toml`](../meerai-cli/Cargo.toml) gates daemon/hub behind the `daemon` feature while `--no-default-features` stays minimal. `ExecutionWorld` ([`crates/meerai-tools/src/world.rs`](../crates/meerai-tools/src/world.rs)) defaults to `NetworkPolicy::Deny` (`(deny network*)` on macOS Seatbelt and `--unshare-net` on Linux Bubblewrap), which blocks loopback port binds such as `127.0.0.1:5173`.
- **Crate boundary enforcement & CI audit scope:** [`scripts/check-crate-boundaries.py`](../scripts/check-crate-boundaries.py) enforces `ONLY` allowlists for `meerai-commands`, `meerai-protocol` (`serde` only — no `serde_json` in production deps), and `meerai-client-core` (`comrak`, `meerai-commands`, `serde`, `serde_json`), and `FORBID` lists for `meerai-tui` and `meerai-hub` (dev deps excluded; optional, build, and target-specific edges included). [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs `cargo deny` on root `Cargo.toml`/`Cargo.lock` only; it does not currently audit `meerai-desktop/rust/Cargo.lock`.
- **License policy:** [`deny.toml`](../deny.toml) restricts workspace dependencies to permissive OSI licenses (`Apache-2.0`, `MIT`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `0BSD`, `Unicode-3.0`, `Unicode-DFS-2016`, `MPL-2.0`, `BSL-1.0`, `CC0-1.0`, `OpenSSL`, `CDLA-Permissive-2.0`).

### 2.4 Flutter desktop app and native C-ABI bridge

- **Two-mode desktop configuration:** [`meerai-desktop/lib/config/desktop_config.dart`](../meerai-desktop/lib/config/desktop_config.dart) defines `DesktopAppMode { agent, hub }`, persisted in `desktop.yml`.
- **Shell layout and navigation:** [`meerai-desktop/lib/shell/meerai_shell.dart`](../meerai-desktop/lib/shell/meerai_shell.dart) renders a two-child `IndexedStack` wrapped in `TickerMode`, binds `Cmd+1..2` (macOS) / `Alt+1..2` (other platforms), and exposes Settings sections for `Agent` and `Hub`. Navigation history and chrome state live in [`meerai-desktop/lib/shell/navigation_history.dart`](../meerai-desktop/lib/shell/navigation_history.dart) and [`meerai-desktop/lib/shell/shell_chrome_state.dart`](../meerai-desktop/lib/shell/shell_chrome_state.dart).
- **Reusable tabbed right pane and PTY terminal:** [`meerai-desktop/lib/features/agent/agent_drawer_panel.dart`](../meerai-desktop/lib/features/agent/agent_drawer_panel.dart) implements multi-tab side panes including live `AppTerminalView` backed by Rust `portable-pty`.
- **C-ABI FFI bridge (not FRB):** [`meerai-desktop/rust/src/lib.rs`](../meerai-desktop/rust/src/lib.rs) and [`meerai-desktop/rust/Cargo.toml`](../meerai-desktop/rust/Cargo.toml) live outside the root Cargo workspace and expose C-ABI functions returning `BridgeBuf` (guarded by `std::panic::catch_unwind`) for `meerai-client-core` markdown/lexical highlighting/commands, `meerai-protocol` JSON validation, and `portable-pty` PTY management. (This reflects the live implementation; the earlier FRB plan note in [hub-v2-flutter-desktop-plan.md](hub-v2-flutter-desktop-plan.md) Q4 has been superseded in the tree by direct C-ABI `dart:ffi`.)
- **Lightweight highlighting vs. tree-sitter:** [`crates/meerai-client-core/src/code.rs`](../crates/meerai-client-core/src/code.rs) implements lightweight lexical keyword highlighting (`Rust`, `JsTs`, `Python`, `Go`, `Shell`, `Json`, `YamlToml`, `Sql`, `Generic`) and `comrak` Markdown AST — not tree-sitter (which lives in `crates/meerai-syntax`) and not TypeScript type-checking.
- **Flutter dependencies and design spec:** [`meerai-desktop/pubspec.yaml`](../meerai-desktop/pubspec.yaml) targets Dart `^3.14.0`, enables SwiftPM on macOS, and includes `flutter_svg`, `xterm`, `window_manager`, `tray_manager`, `file_selector`, and `yaml`. It currently has zero audio playback plugins and zero native GPU texture-registrar plugins. Visual rules live in [`meerai-desktop/DESIGNS.md`](../meerai-desktop/DESIGNS.md) and [design-tokens.md](design-tokens.md). No Studio viewport, timeline NLE, DAW, design canvas, AI eval matrix, creative worker job tracker, physics sandbox, or shader lab exists.

## 3. Recorded Decisions

**Q1 — Mode Naming (`Studio`)**
- **Chosen:** Name the mode **Studio** (`RuntimeProfile::Studio`, `DesktopAppMode.studio`, `/api/studio/*`, `crates/meerai-studio-core`, `crates/meerai-studio-render`, `crates/meerai-studio-physics`, `crates/meerai-studio`, shortcut `Cmd+3` / `Alt+3`). Keep the verb-first mode switcher subtitles:
  - **Agent** (`Cmd+1` / `Alt+1`): *"Code & chat in one workspace"*
  - **Hub** (`Cmd+2` / `Alt+2`): *"Automate teams, schedules & channels"*
  - **Studio** (`Cmd+3` / `Alt+3`): *"Create games, video, audio, design & AI"*
- **Why:** Concise, matches sibling one-word mode names (`Agent`, `Hub`), and naturally encompasses multiple creative and engineering disciplines under one roof.
- **Rejected:** Separate top-level app modes per vertical (`Game`, `Video`, `Audio`, `Design`, `AI Lab`) — bloats shell chrome, fragments vault/settings, and blocks composable hybrid workspaces.
- **Revisit if:** Any single vertical requires distinct runtime security policies that conflict with `RuntimeProfile::Studio`.

**Q2 — Profile Isolation (`RuntimeProfile::Studio`)**
- **Chosen:** Add a third strictly isolated profile: config at `<config_dir>/meerai/studio/`, data/DB at `<data_dir>/meerai/studio/meerai.db` (`MEERAI_STUDIO_DB_PATH`), vault passphrase env `MEERAI_STUDIO_VAULT_PASSPHRASE`, model overrides `MEERAI_STUDIO_PROVIDER` / `MEERAI_STUDIO_MODEL`, CLI flags `auth --studio` / `config --studio`, and an explicit on-demand `POST /api/studio/providers/copy-from-agent` endpoint matching Hub's pattern.
- **Why:** Preserves the repository rule that separate modes never share stores, credentials, or session registries ([agent-vs-hub.md](agent-vs-hub.md)). Keeps studio asset indexes, generation jobs, eval runs, proxies, thumbnails, and review threads out of Agent and Hub databases.
- **Rejected:** Reusing `RuntimeProfile::Agent` or `Hub` stores — leaks credentials, MCP trust grants, and studio tables across profiles.
- **Revisit if:** Operators explicitly ask for unified cross-mode project memory sharing.

**Q3 — Surface Scope (Desktop + Daemon + Headless CLI, Zero TUI)**
- **Chosen:** Deliver the visual Multi-Studio workbench in `meerai-desktop` backed by `meerai daemon` (`/api/studio/*`), plus headless CLI commands (`meerai studio validate|pack|codegen|eval|render|bounce|inspect`) for CI and build scripts. Keep `meerai-tui` free of any `meerai-studio*` dependency (enforced in `scripts/check-crate-boundaries.py`).
- **Why:** Terminal UI cannot render PBR 3D meshes, timelines, waveforms, design artboards, shader previews, Spine gizmos, physics colliders, or visual diffs. Headless CLI gives CI deterministic validation, packing, evals, rendering, audio bounce, and codegen without GUI dependencies.
- **Rejected:** ASCII/Sixel previews in `meerai-tui` — high maintenance and poor usability for real creative/visual review.
- **Revisit if:** Terminal workflows need read-only summaries (already covered by `meerai studio validate --json` and `meerai studio eval --json`).

**Q4 — Spine Format & Clean-Room Licensing Boundary**
- **Chosen:** Implement a clean-room, Apache-2.0 Rust parser, validator, constraint and timeline pose solver, structural editor, and serializer for Spine 4.2 JSON (`.json`) + `.atlas` text + `.png` pages inside `crates/meerai-studio-core/src/game/spine/`, containing **zero** Esoteric Software runtime code. Export open Apache-2.0 interchange formats (`OpenRig` JSON and glTF 2.0 2D-rig). Display a clear notice in the Spine Inspector and docs stating that shipping official Esoteric Software Spine Runtimes in a game requires a valid Esoteric Software Spine Editor license under the Spine Runtimes License Agreement.
- **Why:** Preserves workspace `Apache-2.0` licensing and passes `deny.toml` while letting teams inspect, edit, and animate Spine 4.2 JSON assets or author open rigs.
- **Rejected:** Vendoring official Esoteric Software Spine Runtimes — license restricts redistribution and integration for teams without valid Spine Editor licenses.
- **Revisit if:** Teams require binary `.skel` import/export beyond JSON (must remain clean-room if added).

**Q5 — 3D Rendering Engine (`wgpu` + `gltf` + 3DGS) & Flutter Viewport Transport**
- **Chosen:** Build a focused `wgpu` + `gltf` PBR renderer + `wgpu-3dgs-core` (`KHR_gaussian_splatting` / `.spz`) + `vello` GPU 2D vector pipeline behind `trait SceneRenderer3D` in `crates/meerai-studio-render`. Link it into `meerai-desktop/rust/` once for interactive viewport rendering (Game 3D, Spatial 3D product staging, Video LUT/overlay compositing) and desktop-side turntable/PNG snapshot capture (uploaded via `POST /api/studio/projects/{id}/snapshots`, `<= 16 MiB`). Use a **double-buffered RGBA8 readback over `dart:ffi` -> `ui.decodeImageFromPixels` + `RawImage`** as the **Phase 8 zero-plugin baseline**, and benchmark **`flutter_wgpu_texture`** (Metal / D3D12 / Vulkan DMA-BUF zero-copy `wgpu` texture sharing) as the primary zero-copy fast-path candidate rather than writing 3 native OS plugins from scratch. Keep `wgpu` behind opt-in `--features studio-render` in `meerai-daemon` (off in default `meerai-cli` / sidecar builds) and completely out of `meerai-tui`.
- **Why:** Unifies PBR meshes, 3D Gaussian Splats, shaders, and GPU 2D vectors on one `wgpu` device without duplicating binaries or requiring hand-written platform plugins on day one.
- **Rejected:** WebView + Three.js for the native editor viewport; `thermion_flutter`; `flutter_scene`; claiming pure `dart:ffi` can register `Texture(textureId: ...)` directly. Note: the *playable game preview* runs Three.js WebGPU directly via Vite HMR or system/target runtime.
- **Revisit if:** Phase 8 benchmarks show RGBA8 readback misses 4K HiDPI frame-time budgets — evaluate adopting `flutter_wgpu_texture` in Phase 9.

**Q6 — Modern Pure-Rust 2D Vector, Layout & Typography Stack (`vello` + `taffy` + `parley`)**
- **Chosen:** Replace hand-rolled layout/text solving with the modern Linebender + Taffy pure-Rust stack: **`taffy`** (`MIT`, Flexbox/CSS Grid layout), **`parley`** (`Apache-2.0`/`MIT`, BiDi/complex-script text shaping & glyph runs), and **`vello`** / **`vello_cpu`** (`Apache-2.0`/`MIT`, GPU compute 2D vector renderer on `wgpu` with sparse-strip CPU fallback for headless rendering). Pair with Flutter `CustomPainter`/`Canvas.drawVertices`/`FragmentProgram` for interactive overlays, Spine meshes, and pixel grids. Keep all authoritative bone transforms, constraints, atlas packing, layout solving, WCAG math, timeline evaluation, physics stepping, and pixel diffs in `crates/meerai-studio-core` / `crates/meerai-studio-physics`.
- **Why:** Delivers 120 FPS GPU vector rendering, web-accurate Flexbox/Grid layout, and proper international typography across Design Studio artboards, Game HUDs, Motion Graphics, and SVG previews without legacy CPU tessellation or duplicated Dart math.
- **Rejected:** Hand-rolling Flexbox/Grid or text shaping in Rust or Dart; CPU-only vector rendering for dense design canvases.
- **Revisit if:** Specific desktop GPUs lack compute shader support for `vello` (automatically falls back to `vello_cpu`).

**Q7 — Authoritative Asset Storage & Non-Destructive Edits**
- **Chosen:** Workspace files on disk (all JSON/YAML/TS/MD sidecars, source media, `.glb`, `.png`, `.wav`, `.mp4`, `.meerai/studio.jsonc`, `.meerai/studio/constitution.md`, engine/app source files) remain the Git-tracked source of truth. SQLite (`meerai/studio/meerai.db`) stores derived asset indexes, dependency graphs, cross-project links, worker configs, generation/render/eval job provenance, eval run matrices, thumbnails, proxy metadata, review pins/comments, snapshot metadata, playtest history, and Studio AI sessions. All structured writes use `base_sha256` optimistic locking, atomic temp-file rename, in-editor undo/redo, and explicit confirmation on destructive or batch writes.
- **Why:** Preserves seamless interoperability with Git, LFS, Blender, Aseprite, Spine, DaVinci Resolve, Figma, and IDE workflows while keeping indexing, search, eval comparisons, and reviews fast.
- **Revisit if:** Large proxy/snapshot/thumbnail caches require configurable LRU eviction inside Studio Settings.

**Q8 — Game Studio Flagship Framework (`Three.js` WebGPU + TSL + Rapier + TypeScript + Vite)**
- **Chosen:** Make **Three.js (`three/webgpu` + TSL + `@dimforge/rapier3d-compat` / `rapier2d-compat` + TypeScript + Vite)** the **Tier-1 Game Target** with pinned minimum toolchain versions: **Node.js `>= 20`**, **`pnpm` (with `npm`/`bun` fallback)**, **`three >= 0.171`** (automatic WebGL2 fallback), **`vite >= 6`**, and **`typescript >= 5.6`**. Keep `.meerai/studio.jsonc` engine-agnostic so **Godot 4**, **Bevy**, and **Unity** plug in as Tier-2 opt-in codegen adapters without core rework.
- **Why:** Strongest LLM fluency across TypeScript and Three.js; universal WebGPU + WebGL2 fallback via TSL; exact physics parity with Rust Rapier; millisecond Vite HMR playtesting; unified 3D + 2.5D + 2D support.
- **Revisit if:** Target game projects pivot toward console/native-only distribution requiring Godot 4, Bevy, or Unity as co-Tier-1.

**Q9 — Multimodal Review, Diffing & AI Self-Critique Loop**
- **Chosen:** Persist spatially, temporally, and case anchored review pins (`Image2D`, `SpriteFrame`, `SpinePose`, `ScreenNode`, `Camera3D`, `MapCoord`, `PhysicsBody`, `VideoFrame`, `AudioRegion`, `DesignNode`, `EvalCase`) and snapshots supporting **Side-by-Side**, **Onion-Skin**, **Swipe Curtain**, **Rust Pixel-Diff Heatmap**, **Audio A/B LUFS Compare**, and **Eval Regression Heatmap** against Git `HEAD` or any stored snapshot/run. Provide one-click **Send to Studio AI** to attach structured pin JSON plus bounded PNG snapshots to the active Studio AI session or `critic-qa` worker.
- **Why:** Replaces vague prose feedback with exact timestamps, coordinates, camera poses, bone names, node IDs, and eval cases that humans and multimodal LLMs act on reliably.

**Q10 — Security Boundary for Untrusted Projects, Assets, Playtest & MCPs**
- **Chosen:** Treat `.meerai/studio.jsonc`, `.meerai/mcp.json`, and all repository assets as untrusted input. Never auto-run playtest/preview commands, external converters (`blender`, `gltfpack`, `fbx2gltf`, `ffmpeg`, `ffprobe`), hooks, or MCP servers on project open. Because `ExecutionWorld` defaults to `NetworkPolicy::Deny` (`(deny network*)` on macOS Seatbelt and `--unshare-net` on Linux Bubblewrap), interactive Vite playtest/preview (`pnpm dev` binding `127.0.0.1:5173`) cannot bind inside the default sandbox. Run interactive previews **only** on explicit operator trigger as a supervised host process or inside the `AppTerminalView` local PTY (`meerai-desktop/rust/src/pty.rs`), explicitly labeled as an external host process inheriting user OS policy (not a sandbox, matching `AGENTS.md` and [threat-model.md](threat-model.md) §2.13). Keep offline local converters (`gltfpack`, `ffmpeg`, `ffprobe`) inside `ExecutionWorld` with `NetworkPolicy::Deny` (`PermissionAction::Shell`). Reserve `"studio"` in `crates/meerai-mcp/src/config.rs` (`RESERVED_SERVER_NAMES`). Scrub `MEERAI_STUDIO_VAULT_PASSPHRASE` in `crates/meerai-core/src/redact.rs`, `crates/meerai-providers/src/llama_server.rs`, and `crates/meerai-providers/src/hf_download.rs`. Enforce hard parser limits on all media/JSON inputs, validate downloaded external MCP outputs before indexing, and serve binary assets with canonical path containment, symlink escape rejection, sensitive-file denial, and `CSP: default-src 'none'`.
- **Why:** Aligns with [threat-model.md](threat-model.md) — opening a cloned studio repo must not execute arbitrary code, traverse files, drain paid MCP credits, leak vault passphrases, or exhaust memory.

**Q11 — Specialist Multi-LLM + MCP Workers & Text-Only `ToolOutput` Vision Handoff**
- **Chosen:** Embed a **Director + Specialist Creative/Engineering Worker** layer inside `crates/meerai-studio` (reusing `SessionHost`, `RoutingCoordinator`, `McpRegistry`, `PolicyEngine`, and `MemoryScope::WorkerType` inside `RuntimeProfile::Studio`, strictly isolated from Hub). Each specialist role binds its own optimal LLM (`provider:model`), approved MCP servers, spend ceiling, and reads the **Project Constitution** (`.meerai/studio/constitution.md`). Because `ToolOutput` ([`crates/meerai-core/src/tools.rs`](../crates/meerai-core/src/tools.rs)) is text-only, capture tools write PNG snapshots and return IDs/paths as text, and the Studio dispatcher / `send-to-ai` route loads bounded PNGs (`<= 6` images, `<= 2 MiB` each, resized `<= 1024 px`) into `AgentCommand::SubmitPromptWithImages` for `critic-qa` (gated on `ModelInfo.supports_vision`). Track async jobs in `studio_generation_jobs` with `job_kind`, full provenance, and `interrupted` recovery on daemon restart.

**Q12 — Deterministic Shared Physics (`rapier3d` / `rapier2d` ↔ `@dimforge/rapier*-compat`)**
- **Chosen:** Create `crates/meerai-studio-physics` wrapping Dimforge's Apache-2.0 `rapier3d` and `rapier2d` crates for auto-collider fitting, collision matrix editing, and interactive drop/impulse/raycast/hitbox debugging. Export `.physics.json` sidecars that compile 1:1 to `@dimforge/rapier3d-compat` / `@dimforge/rapier2d-compat` in Three.js with fixed-timestep (`1/60s`) sync.

**Q13 — Declarative Sidecars for Every Studio Subsystem**
- **Chosen:** Author every studio subsystem as a clean, Git-tracked JSON/YAML/TS sidecar validated by `meerai-studio-core`:
  - **Game:** `.sprite.json`, `.spine.json`, `.openrig.json`, `.anim-sm.json`, `.anim-events.json`, `.vfx.json`, `*.tsl.ts`, `.map3d.json`, `.map2d.json`, `.tmj`, `.ldtk`, `.physics.json`, `.story.json`, `.dialogue.json`, `.quest.json`, `strings.<locale>.json`, `.screen.json`
  - **Video & Motion:** `.timeline.json`, `.otio`, `.srt` / `.vtt` / `.ass`, `.motion.json`
  - **Audio & DAW:** `.daw.json`, `.sfx.json`, `.mid`
  - **Design:** `.design.json`, `.tokens.json` (W3C DTCG)
  - **AI Dev:** `.prompt.yaml`, `.eval.json`, `.agent-flow.json`, `.mcp-spec.json`
  - **Extended:** `.comic.json` / `.book.json`, `.course.json` / `.deck.json`, `.meerai/studio/blueprint.jsonc`
- **Why:** Keeps every creative and AI artifact diffable in Git, visually inspectable, editable by `studio-*` tools, and deterministically compiled to production outputs.

**Q14 — Cross-Platform Canvas/WebGPU-Native Game UI (No HTML/CSS) & Bundled MSDF Default**
- **Chosen:** Author `.screen.json` with pure engine-agnostic graphics primitives (`Container`, `Panel`, `NineSlice`, `MsdfText`, `Button`, `Sprite`, `SpineView`, `Viewport3D`, `ProgressBar`, `Grid`, `ScrollView`, anchors/flex/safe-area) and compile Tier-1 Three.js screens to **`threejs_canvas_ui`** (zero DOM, HTML, or CSS). Ship a **bundled OFL/Apache-2.0 pre-baked MSDF font atlas** inside the Three.js scaffold so `MsdfText` works 100% offline with zero external binaries in v1; offer opt-in `msdf-atlas-gen` (or pure-Rust `fdsm` evaluation) for custom fonts. (Note: **Design Studio** `.design.json` targets *general* app/web UI too, exporting Flutter, Tailwind/React, SwiftUI, Compose, *and* `threejs_canvas_ui` — keeping HTML/CSS strictly forbidden in `threejs_canvas_ui` game HUD exports.)

**Q15 — Expanded Curated MCP Catalog (Local Open-Weights First + Cloud) Reusing `McpAuthService`**
- **Chosen:** Ship a complete declarative **Studio MCP Preset Catalog** prioritizing **2025–2026 local-first open-weights models** alongside commercial cloud APIs across every category:
  - **2D / Design:** `comfyui`, `image-gen` (Gemini/Flux/Fal/Replicate), `pixellab`, `aseprite`, **`penpot`** (open-source native W3C DTCG `2025.10`), `figma`
  - **3D / Spatial / DCC:** **`trellis`** (`TRELLIS.2` 4B O-Voxel PBR open-weights), **`hunyuan3d`** (`Hunyuan3D-2.1` DiT + Paint PBR), `tripo3d`, `meshy`, `rodin`, `blender`
  - **Video Gen & STT:** **`wan`** (`Wan 2.2/3.0` MoE T2V/I2V/S2V open-weights), **`ltx-video`** (`LTX-2.3/2.5` fast joint audio+video DiT), `veo`, `runway`, `kling`, `luma`, `whisper`
  - **Audio / Voice / Music:** **`ace-step`** (`ACE-Step 1.5` sub-10s local music/repainting/LoRA), **`kokoro`** (`Kokoro-82M` `Apache-2.0` ultra-fast multilingual local TTS), **`chatterbox`** (Chatterbox zero-shot voice cloning + emotion + `PerTh` watermarking), `elevenlabs`, `stable-audio`, `suno`, `cartesia`
  - **AI Dev / Web / Docs:** `playwright`, `context7`, plus unlimited `custom` servers
  Every preset starts **disabled** until enabled and configured inside Studio's encrypted `vault_secrets` (`kind = 'mcp'`). Reuse [`crates/meerai-engine/src/mcp_auth.rs`](../crates/meerai-engine/src/mcp_auth.rs) (`McpAuthService` + `McpCredential::{Bearer, Env, OAuth}` + `mcp_vault_key(scope, server)`) by adding a `RuntimeProfile::Studio` arm rather than building a parallel MCP vault/OAuth stack.

**Q16 — Modern Lock-Free Audio DSP Graph (`firewheel` + `fundsp` + `symphonia` + `hound`)**
- **Chosen:** Upgrade raw `cpal` mixing to **`firewheel` + `firewheel-cpal`** (`MIT`/`Apache-2.0`, lock-free real-time-safe modular audio DAG engine with silence optimization and device-unplug recovery) paired with **`fundsp`** (`MIT`/`Apache-2.0`, zero-cost composable Rust synth/EQ/filter/reverb DSP graph). Decode `.wav`/`.ogg`/`.mp3` with `symphonia` (`MPL-2.0`), bounce lossless WAV stems offline with `hound` (`Apache-2.0`), inspect/export MIDI via optional `midly` (`MIT`), and compute spectrograms/LUFS with `rustfft` (`MIT`/`Apache-2.0`) and `ebur128` inside `crates/meerai-studio-core`.
- **Why:** Zero audio-thread mutexes, full real-time DSP nodes (EQ, filter, delay, reverb, compressor, synth), zero OS audio deps in `meerai-daemon`/`meerai-cli`, zero risky Flutter audio plugins, and 100% offline WAV bounce without `ffmpeg`.

**Q17 — Multi-Project Kernel & Composable Studio Blueprints (`studio_kind` + `modules`)**
- **Chosen:** Every Studio project declares one primary `studio_kind` (`game | video | audio | design | ai_dev | motion | spatial_3d | comic_story | course_docs | custom`), an optional array of composable `modules` (for example `["game", "video", "audio", "design"]`), and optional custom blueprint rules (`.meerai/studio/blueprint.jsonc`). One kernel serves unlimited projects across all disciplines — the Left Rail, MCP suggestions, and `LazyToolset` dynamically adapt to the active project's enabled `modules`.
- **Why:** Eliminates duplicated stores, UI shells, and worker engines while unlocking hybrid multi-discipline workspaces (e.g., building a game *and* its launch trailer in the same project).

**Q18 — Programmatic Video (`Motion Canvas` / `Remotion`), Open Vector Animation (`dotLottie v2` / `Rive`) & GPL-Free Rendering**
- **Chosen:** Never statically link GPL/LGPL FFmpeg C libraries into Rust or Flutter (preserves `deny.toml` permissive-only policy). Use opt-in user-installed `ffmpeg`/`ffprobe` inside `ExecutionWorld` (`NetworkPolicy::Deny`) for cached proxy frames/filmstrips (`<data_dir>/meerai/studio/proxies/<project_id>/<sha256>/`) and final `MP4`/`WebM`/`ProRes` renders, compositing LUTs/captions/3D overlays in `wgpu`, and exporting **OpenTimelineIO (`.otio`)** pure-JSON interchange for DaVinci Resolve / Premiere. For code-driven motion graphics and product demos, offer **`Motion Canvas`** (`MIT`, TypeScript generators ideal for technical explainers/walkthroughs) and **`Remotion`** (React/TS parameterized batch video) as first-class project targets alongside `.motion.json`. For interactive vector animation alongside clean-room Spine 4.2, support **`dotLottie v2`** (`.lottie` open JSON state machines) and optional read-only **`Rive`** (`.riv`) preview.
- **Why:** Embraces modern open standards and code-driven video frameworks instead of forcing everything through legacy hand-keyframed timelines, while remaining 100% GPL-free.

**Q19 — AI Developer Studio Built on Meerai Primitives + 2026 Open Standards (`OTel GenAI`, `A2A`, `MCP Apps`, `Promptfoo`)**
- **Chosen:** Reuse `ProviderCatalog`/`genai`, `SessionEvent`/`ContextBreakdown`, `schemars`, and `McpRegistry` directly for the Prompt Playground & Multi-Model Arena, `.eval.json` regression suites (`studio_eval_runs`), Agent Trace & Context Flamegraphs, RAG chunk inspection, and the MCP Server Lab — and align strictly with 2026 open standards:
  - **OpenTelemetry (OTel) GenAI Semantic Conventions:** Export and ingest vendor-neutral `gen_ai.*` traces/spans.
  - **A2A (Agent2Agent Protocol):** Author `.well-known/agent.json` Agent Cards and test inter-agent JSON-RPC/HTTP/SSE delegation.
  - **MCP Stateless Streamable HTTP & MCP Apps:** Test stateless MCP tools and preview interactive **MCP Apps** UI payloads in a sandboxed viewer.
  - **Promptfoo-compatible suites:** Import/export Promptfoo-compatible YAML/JSON assertions and red-team probes for zero-lock-in CI gating.
- **Why:** Gives teams open-standard interoperability across observability stacks, multi-agent networks, and CI eval runners with zero external SaaS lock-in.

**Q20 — Cross-Project Opt-In Asset Links & Universal Provenance DAG**
- **Chosen:** Studio projects remain strictly isolated by default. Operators may explicitly create read-only **Cross-Project Asset Links** (`studio_project_links`, pinned by `content_sha256`, canonical path containment, explicit grant) so a `video` trailer project can reference a `design` token kit or `game` character rig/soundtrack while preserving end-to-end prompt -> concept -> asset -> export lineage.
- **Why:** Enables multi-repo studio pipelines (shared brand kit, shared audio library, shared game assets) without breaking isolation or silently pulling drifting files.

**Q21 — Native 3D Gaussian Splatting (`KHR_gaussian_splatting` & `.spz`) Alongside Meshes**
- **Chosen:** Support Khronos-ratified **`KHR_gaussian_splatting`** glTF assets and Niantic **`.spz`** (90%-compressed splats, v3/v4) as first-class 3D assets alongside traditional triangle meshes: render in Rust via **`wgpu-3dgs-core`** (`MIT`/`Apache-2.0`, zero CUDA lock-in — works on Metal/DX12/Vulkan/Apple Silicon) and compile into Three.js Tier-1 WebGPU via native **`GaussianSplatLoader` + `GaussianSplat`** (GPU counting sort, SH1–SH3, TSL).
- **Why:** Unlocks photorealistic scanned environments, real-world props, and world-model captures directly in Game, Spatial 3D, and Video studios without CUDA-only tooling or bloated raw `.ply` files.
- **Revisit if:** Complex hybrid scenes mixing millions of splats with alpha-blended meshes need depth-prepass sorting tweaks in `meerai-studio-render`.

## 4. Planned Target Architecture & Contracts

Everything in this section is **Planned**.

### 4.1 System & Crate Architecture

```mermaid
flowchart LR
    Desktop["meerai-desktop (Multi-Studio Flutter Shell)"]
    Bridge["meerai-desktop/rust (C-ABI BridgeBuf + PTY + firewheel/cpal)"]
    Render["crates/meerai-studio-render (wgpu PBR + 3DGS + vello + LUT)"]
    Physics["crates/meerai-studio-physics (rapier3d / rapier2d)"]
    StudioCore["crates/meerai-studio-core (Kernel · Timeline · Graph · Diff · taffy/parley/vello_cpu · fundsp · Game · Video · Audio · Design · AI Dev)"]
    Protocol["crates/meerai-protocol (Typed DTOs + StudioSseEvent)"]
    Daemon["meerai daemon (/api/studio/* + SSE + binary assets)"]
    StudioCrate["crates/meerai-studio (Projects, Workers, Jobs, Evals, Indexer, Watcher, Review, StudioToolset)"]
    Mcp["meerai-mcp (Expanded MCP Catalog + Studio MCP Vault)"]
    Engine["meerai-engine (RuntimeProfile::Studio + SessionHost + genai)"]
    Store["meerai-store (SQLite v21 + StudioRepo)"]
    Sandbox["ExecutionWorld (offline converters: ffmpeg, gltfpack)"]
    PlaytestHost["Host Process / Local PTY (Playtest & Live Preview, non-sandboxed)"]

    Desktop -->|"dart:ffi (pose, timeline, diff, design, physics, audio, 3D RGBA8)"| Bridge
    Bridge --> StudioCore
    Bridge --> Render
    Bridge --> Physics
    Bridge --> Protocol
    Desktop -->|"HTTP/SSE (127.0.0.1 or https://)"| Daemon
    Daemon --> Protocol
    Daemon --> StudioCrate
    StudioCrate --> StudioCore
    StudioCrate --> Physics
    StudioCrate --> Store
    StudioCrate --> Engine
    StudioCrate --> Mcp
    StudioCrate -.->|"optional --features studio-render"| Render
    Engine --> Sandbox
    Desktop -.->|"explicit trigger (PTY / supervised host)"| PlaytestHost
```

### 4.2 Planned Crate Layout & Boundary Rules

Keep the lean **4-crate Studio topology** (no crate explosion per vertical); organize domains as cohesive modules inside `meerai-studio-core`.

| Crate | Workspace | Responsibility & Internal Modules | Allowed Direct Production Dependencies |
| --- | --- | --- | --- |
| `crates/meerai-studio-core` | Root Cargo | **Shared:** `kernel` (manifest, blueprint, Constitution, limits, JSONC stripper), `timeline` (multi-track NLE/DAW/Motion/Cutscene evaluator), `graph` (typed DAG validator & runner), `diff` (pixel-diff heatmap, audio A/B delta, eval delta), `layout` (`taffy` Flexbox/Grid + `parley` BiDi text + `vello_cpu` fallback). **Domains:** `game` (`spine`, `anim`, `sprite`, `atlas`, `vfx`, `map`, `narrative`, `screen`), `video` (`nle`, `otio`, `subtitles`, `motion`, `motion_canvas`, `remotion`), `audio` (`decode`, `fft`, `lufs`, `daw`, `bounce`, `synth` via `fundsp`, `midi`), `design` (`tokens` DTCG `2025.10`, `layout`, `wcag`, `export`), `ai_dev` (`prompt`, `eval`, `otel`, `a2a`, `mcp_apps`, `flow`, `trace`, `mcp_lab`). | Enforced `ONLY` in `scripts/check-crate-boundaries.py` (includes optional deps): `serde`, `serde_json`, `serde_yaml`, `thiserror`, `sha2`, `glam`, `gltf`, `tobj`, `ktx2`, `meshopt`, `image`, `resvg`, `taffy`, `parley`, `vello_cpu`, `guillotiere`, `symphonia`, `hound`, `fundsp`, `midly`, `rustfft`, `ebur128`, `regex` (all permissive; raw binary `.ase`/`.psd` and Draco/BasisU C++ deferred) |
| `crates/meerai-studio-physics` | Root Cargo | Deterministic `rapier3d` / `rapier2d` wrapper: auto-collider fitting, collision matrix, `.physics.json` validator, headless drop/impulse/raycast/hitbox step runner | `meerai-studio-core`, `rapier3d`, `rapier2d`, `parry3d`, `parry2d`, `glam`, `serde`, `serde_json`, `thiserror` |
| `crates/meerai-studio-render` | Root Cargo (optional feature) | `SceneRenderer3D` trait, `wgpu` (`glsl` / `naga/glsl-in`) PBR + IBL pipeline, **`wgpu-3dgs-core`** (`KHR_gaussian_splatting` / `.spz`), **`vello`** (GPU compute 2D vector renderer on shared `wgpu` device), 3D product staging camera paths, video color LUT/transition/caption overlay compositor, wireframe/normal/UV/bone/collider debug overlays, WGSL/GLSL sandbox, raycast picking, headless PNG & turntable capture | `meerai-studio-core`, `wgpu`, `wgpu-3dgs-core`, `vello`, `glam`, `gltf`, `image`, `pollster`, `bytemuck`, `thiserror` (linked into `meerai-desktop/rust`; strictly opt-in `--features studio-render` in `meerai-daemon`/`meerai-cli`) |
| `crates/meerai-studio` | Root Cargo | Multi-project registry, cross-project links, template gallery, specialist worker dispatcher, async job manager (`generate`/`render`/`master`/`eval`/`transcribe`/`convert` + `interrupted` recovery), AI Dev Arena/Eval/OTel/A2A runner, proxy cache manager, expanded MCP catalog (reusing `McpAuthService`), debounced watcher (`notify`), thumbnail cache, review/snapshot service, module-filtered `StudioToolset` (`studio-*`, wrapped in `LazyToolset`) | `meerai-studio-core`, `meerai-studio-physics`, `meerai-core`, `meerai-macros`, `meerai-store`, `meerai-session`, `meerai-policy`, `meerai-tools`, `meerai-common`, `meerai-agents`, `meerai-host`, `meerai-mcp`, `tokio`, `notify` (new workspace dep), `globset`, `ignore`, `git2`, `anyhow`, `thiserror`, `serde`, `serde_json`, `schemars`, `sha2`; `FORBID`: `meerai-hub`, `meerai-tui`, `meerai-daemon`, `hyper`, `ratatui`, `crossterm` |
| `meerai-hub` | Existing | Hub engine (background autonomous ops: schedules, webhooks, connectors, inbox) | Add `meerai-studio`, `meerai-studio-core`, `meerai-studio-render`, `meerai-studio-physics` to `FORBID` in `scripts/check-crate-boundaries.py` (mutual isolation with Studio) |
| `meerai-protocol` | Existing | Strictly typed Studio DTOs & `StudioSseEvent` in `src/studio.rs` | Existing `ONLY = {"serde"}` — zero `serde_json::Value` in production deps |
| `meerai-mcp` | Existing | Reserve `"studio"` in `RESERVED_SERVER_NAMES` inside [`crates/meerai-mcp/src/config.rs`](../crates/meerai-mcp/src/config.rs) | Existing |
| `meerai-tui` | Existing | Terminal UI — unchanged | Add `meerai-studio`, `meerai-studio-core`, `meerai-studio-render`, `meerai-studio-physics` to `FORBID` in `scripts/check-crate-boundaries.py` |
| `meerai-desktop/rust` | External (`cdylib`) | Existing C-ABI `BridgeBuf` FFI extended with `meerai_studio_*`, timeline/design/physics step, lock-free audio DSP playback (**`firewheel` + `firewheel-cpal`**), and 3D RGBA8 viewport handles | Adds `meerai-studio-core`, `meerai-studio-physics`, `meerai-studio-render`, `firewheel`, `firewheel-cpal` (`MIT`/`Apache-2.0`); audit `meerai-desktop/rust/Cargo.lock` in CI `cargo deny` |

See **§4.9** for the complete dependency inventory and technical feasibility matrix. Run `cargo deny check licenses` on both root `Cargo.toml` and `meerai-desktop/rust/Cargo.toml` when adding each crate.

### 4.3 Profile Isolation & Composable `.meerai/studio.jsonc` Manifest

`RuntimeProfile::Studio` boots **workspace-agnostic** (matching `RuntimeProfile::Hub`) across [`crates/meerai-common/src/profile.rs`](../crates/meerai-common/src/profile.rs), [`crates/meerai-common/src/llm_network.rs`](../crates/meerai-common/src/llm_network.rs), and [`crates/meerai-engine/src/runtime.rs`](../crates/meerai-engine/src/runtime.rs), [`host.rs`](../crates/meerai-engine/src/host.rs), [`host/opener.rs`](../crates/meerai-engine/src/host/opener.rs), and [`mcp_auth.rs`](../crates/meerai-engine/src/mcp_auth.rs), so daemon startup never loads the launch directory's `.meerai/settings.yml` or hooks.

#### Agent vs. Hub vs. Studio Boundary & User Guidance

| Mode | Core Verb | Owns | Crate / API / DB Prefix |
| --- | --- | --- | --- |
| **Agent** | **Assist / Code** | Interactive single-workspace coding, chat, and terminal sessions | `meerai-tui` / `meerai-agents`, `/api/*`, `sessions` |
| **Hub** | **Operate / Automate** | Background autonomous operations: schedules, webhooks, channel connectors, escalations, and inbox approvals | `meerai-hub`, `/api/hub/*`, `hub_*`, `"hub"` reserved |
| **Studio** *(Planned)* | **Create / Author** | Interactive production: games, video, audio, design, AI prompts/evals, visual diffs, and exports | `meerai-studio*`, `/api/studio/*`, `studio_*`, `"studio"` reserved |

- **Code placement rule (contributors & LLMs):** Put background or event-driven operations (schedules, webhooks, connectors, inbox) in `meerai-hub`. Put interactive editors, timelines, canvases, media/eval labs, and exporters in `meerai-studio*`. Put shared neutral plumbing (`SessionHost`, `RoutingCoordinator`, `McpAuthService`, `MemoryScope`, `PolicyEngine`, `ExecutionWorld`, `LazyToolset`) in lower crates. Never cross-import between `meerai-hub` and `meerai-studio*`.
- **User guidance rules:** Show verb-first mode switcher subtitles (`Cmd+1..3` / `Alt+1..3`); show self-explaining Hub and Studio empty states with one-click cross-mode switch links (*"Building media, UI, or AI evals? Open Studio."* / *"Need recurring background runs? Open Hub."*); keep visual signifiers distinct (Hub = runs, inbox, triggers; Studio = discipline badge, asset tree, stage, inspector); display the active profile DB path and vault badge in Settings.

#### Profile Comparison

| Dimension | Agent (`RuntimeProfile::Agent`) | Hub (`RuntimeProfile::Hub`) | Studio (`RuntimeProfile::Studio`, Planned) |
| --- | --- | --- | --- |
| **User surfaces** | `meerai tui`, headless `meerai`, `meerai-desktop` | `meerai-desktop` (Hub mode) | `meerai-desktop` (Studio mode), `meerai studio` CLI; zero `meerai-tui` |
| **Config root** | `<config_dir>/meerai/` | `<config_dir>/meerai/hub/` | `<config_dir>/meerai/studio/` |
| **Data & DB root** | `<data_dir>/meerai/meerai.db` (`MEERAI_DB_PATH`) | `<data_dir>/meerai/hub/meerai.db` (`MEERAI_HUB_DB_PATH`) | `<data_dir>/meerai/studio/meerai.db` (`MEERAI_STUDIO_DB_PATH`) |
| **Vault env passphrase** | `MEERAI_VAULT_PASSPHRASE` | `MEERAI_HUB_VAULT_PASSPHRASE` | `MEERAI_STUDIO_VAULT_PASSPHRASE` |
| **Provider / model env** | `MEERAI_PROVIDER`, `MEERAI_MODEL` | `MEERAI_HUB_PROVIDER`, `MEERAI_HUB_MODEL` | `MEERAI_STUDIO_PROVIDER`, `MEERAI_STUDIO_MODEL` |
| **CLI targeting** | `auth`, `config` | `auth --hub`, `config --hub` | `auth --studio`, `config --studio`, `studio <cmd>` |
| **Provider copy** | Source vault | `POST /api/hub/providers/copy-from-agent` | `POST /api/studio/providers/copy-from-agent` |
| **Project manifest** | `.meerai/settings.yml` (tighten-only) | `.meerai/config.jsonc`, `.meerai/hub.yml` | `.meerai/studio.jsonc` (untrusted; never auto-executes) |
| **Workspace MCPs** | `.mcp.json` + global | `.meerai/mcp.json` + `.mcp.json` | `.meerai/mcp.json` (SHA-256 trust; per-MCP keys via `McpAuthService`) |
| **Sessions root** | `<data_dir>/meerai/sessions/` | `<data_dir>/meerai/hub/sessions/` | `<data_dir>/meerai/studio/sessions/` |
| **Approval default** | User selects `plan`/`ask`/`auto` | Orchestrator locked `auto`; workers clamped | User selects `plan`/`ask`/`auto`; Editor MCPs default to `ask` |

#### Unified Studio Manifest (`<workspace>/.meerai/studio.jsonc`)

```jsonc
{
  "$schema": "https://meerai.packvisionxyz/schemas/studio-config.schema.json",
  "project_name": "Starlight Launch",
  // Primary blueprint: "game" | "video" | "audio" | "design" | "ai_dev" | "motion" | "spatial_3d" | "comic_story" | "course_docs" | "custom"
  "studio_kind": "game",
  // Composable modules enabled inside this workspace (UI rail + LazyToolset adapt automatically)
  "modules": ["game", "video", "audio", "design"],
  // Target runtime/output hint for the primary studio (e.g. "threejs_webgpu", "flutter", "react_tailwind", "otio_mp4", "ai_ts_sdk")
  "target_runtime": "threejs_webgpu",
  "constitution": ".meerai/studio/constitution.md",
  // Optional read-only cross-project asset links (must also be granted in SQLite studio_project_links)
  "linked_projects": [
    // { "project_id": "brand-kit", "alias": "brand", "allowed_roots": ["tokens", "logos"] }
  ],
  "asset_roots": [
    "assets/narrative", "assets/concepts", "assets/models", "assets/spine", "assets/sprites",
    "assets/animations", "assets/vfx", "assets/audio", "assets/maps", "assets/ui", "assets/physics",
    "assets/video", "assets/motion", "assets/design", "assets/ai", "assets/docs"
  ],
  "ignore_globs": ["**/node_modules/**", "**/dist/**", "**/target/**", "**/Library/**"],
  // Per-role LLM/MCP bindings; overridden in SQLite studio_worker_configs.
  "workers": {
    "director":       { "provider": null, "model": null, "mcps": [], "max_cost_usd": 2.0 },
    "critic-qa":      { "provider": null, "model": null, "mcps": [], "max_cost_usd": 1.5 },
    "artist-2d":      { "provider": null, "model": null, "mcps": ["comfyui", "image-gen", "pixellab", "aseprite"], "max_cost_usd": 3.0 },
    "artist-3d":      { "provider": null, "model": null, "mcps": ["tripo3d", "meshy", "rodin", "hunyuan3d"], "max_cost_usd": 5.0 },
    "video-director": { "provider": null, "model": null, "mcps": ["veo", "runway", "kling", "luma"], "max_cost_usd": 10.0 },
    "composer":       { "provider": null, "model": null, "mcps": ["elevenlabs", "stable-audio", "suno", "cartesia"], "max_cost_usd": 3.0 },
    "ui-ux-designer": { "provider": null, "model": null, "mcps": ["figma", "playwright"], "max_cost_usd": 2.0 },
    "eval-engineer":  { "provider": null, "model": null, "mcps": ["context7"], "max_cost_usd": 4.0 }
  },
  // --- Modular subsystem sections (include only sections relevant to active modules) ---
  "game": {
    "engine": "threejs_webgpu", // Tier-1: "threejs_webgpu" | Tier-2: "godot4" | "bevy" | "unity" | "custom"
    "gaussian_splatting": true, // KHR_gaussian_splatting + .spz (v3/v4)
    "physics": { "mode": "3d", "fixed_timestep_hz": 60, "gravity": [0.0, -9.81, 0.0], "layers": ["default", "world", "player", "enemy", "projectile", "trigger", "hitbox", "hurtbox"] },
    "screens": { "reference_resolution": { "width": 1920, "height": 1080 }, "safe_area": { "top": 24, "right": 24, "bottom": 24, "left": 24 }, "export_format": "threejs_canvas_ui" },
    "atlases": [{ "id": "characters", "sources": ["assets/sprites/**/*.png"], "output_dir": "public/assets/atlases", "format": "texture_packer_json", "max_size": 2048, "power_of_two": true, "padding": 2, "extrude": 1, "allow_rotation": false }]
  },
  "video": {
    "resolution": { "width": 1920, "height": 1080 },
    "fps": 30,
    "aspect_variants": ["16:9", "9:16", "1:1"],
    "proxy_width": 960,
    "motion_engine": "motion_canvas", // "declarative" | "motion_canvas" | "remotion"
    "caption_style": "kinetic_word_highlight",
    "export_formats": ["mp4_h264", "webm_vp9", "otio"]
  },
  "audio": {
    "sample_rate_hz": 48000,
    "format": "ogg", // "wav" (pure Rust hound) | "ogg" | "mp3"
    "lufs_target": -14.0,
    "true_peak_db": -1.0,
    "export_stems": true
  },
  "design": {
    "tokens_file": "assets/design/tokens.json",
    "dtcg_version": "2025.10", // W3C DTCG stable spec
    "color_space": "oklch", // "oklch" | "display_p3" | "srgb"
    "wcag_target": "AA", // "AA" | "AAA"
    "breakpoints": [390, 768, 1280, 1440, 1920],
    "code_targets": ["flutter", "tailwind_react", "swiftui", "compose", "threejs_canvas_ui"]
  },
  "ai_dev": {
    "prompts_dir": "assets/ai/prompts",
    "evals_dir": "assets/ai/evals",
    "default_arena_models": [],
    "max_eval_cost_usd": 5.0,
    "otel_export": true, // OpenTelemetry GenAI semantic conventions
    "a2a_card": "assets/ai/.well-known/agent.json",
    "promptfoo_compat": true,
    "sdk_target": "typescript" // "typescript" | "python" | "rust"
  },
  "narrative": {
    "source_dir": "assets/narrative",
    "default_locale": "en",
    "locales": ["en"]
  },
  "budgets": {
    "max_texture_px": 4096,
    "max_triangles": 100000,
    "max_atlas_pages": 4,
    "max_bones": 256,
    "max_asset_bytes": 67108864,
    "max_video_duration_secs": 3600
  },
  "codegen": {
    "output_dir": "src/generated/studio",
    "runtime_helpers": true,
    "namespace": "StudioAssets"
  },
  // Never auto-run on project open; explicit operator trigger only (non-sandboxed host process / PTY).
  "preview": {
    "command": "pnpm dev",
    "cwd": ".",
    "url": "http://localhost:5173",
    "hot_reload_signal": "vite_hmr"
  },
  // Opt-in local binaries; never bundled and never auto-invoked.
  "converters": {
    "blender": null, "fbx2gltf": null, "gltfpack": null, "ffmpeg": null, "ffprobe": null, "msdf_atlas_gen": null
  }
}
```

### 4.4 SQLite Schema v21 (`crates/meerai-store/src/v21.sql`, Planned)

Follow the additive migration pattern in [`crates/meerai-store/src/schema.rs`](../crates/meerai-store/src/schema.rs) (`VERSION = 21`, additive on top of existing `v20.sql`). Source files and media remain on disk; SQLite stores derived indexes, project blueprints, cross-project links, worker bindings, job provenance, eval runs, dependency graphs, review records, snapshot pointers, and playtest logs. Per-MCP secrets stay encrypted inside Studio's `vault_secrets` (`kind = 'mcp'`, scoped via `mcp_vault_key(scope, server)`). On daemon startup, any stale `studio_generation_jobs` row left in `running` transitions to `interrupted` (matching Hub's `hub_runs` recovery pattern).

```sql
CREATE TABLE studio_projects (
    id TEXT PRIMARY KEY NOT NULL,
    root_path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    studio_kind TEXT NOT NULL, -- game | video | audio | design | ai_dev | motion | spatial_3d | comic_story | course_docs | custom
    modules_json TEXT NOT NULL DEFAULT '[]', -- composable modules array
    target_runtime TEXT,
    manifest_sha256 TEXT,
    last_indexed_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE studio_project_links (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    linked_project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    allowed_roots_json TEXT NOT NULL DEFAULT '[]',
    pinned_sha256 TEXT,
    read_only INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, alias)
);

CREATE TABLE studio_worker_configs (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    role_id TEXT NOT NULL,
    provider TEXT,
    model TEXT,
    effort TEXT,
    mcp_servers_json TEXT NOT NULL DEFAULT '[]',
    tool_profile TEXT NOT NULL,
    approval_mode TEXT NOT NULL, -- plan | ask | auto
    max_cost_usd REAL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, role_id)
);

CREATE TABLE studio_assets (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    kind TEXT NOT NULL, -- concept | story | dialogue | quest | locale | model_3d | gaussian_splat | model_2d | spine | dotlottie | rive | anim_sm | anim_events | sprite | spritesheet | tilemap | map_3d | map_2d | vfx | shader | sfx | audio | audio_stem | daw_project | midi | timeline | video_clip | subtitle | motion_comp | design_doc | design_tokens | screen | physics | prompt_spec | agent_flow | a2a_card | otel_trace | eval_suite | mcp_spec | comic_book | course_doc | atlas | texture | constitution
    content_sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    metadata_json TEXT NOT NULL,
    diagnostics_json TEXT NOT NULL DEFAULT '[]',
    thumbnail_rel_path TEXT,
    parse_state TEXT NOT NULL, -- ok | warning | error
    updated_at_ms INTEGER NOT NULL,
    UNIQUE(project_id, rel_path)
);
CREATE INDEX studio_assets_by_project_kind ON studio_assets(project_id, kind);
CREATE INDEX studio_assets_by_project_state ON studio_assets(project_id, parse_state);

CREATE TABLE studio_generation_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    job_kind TEXT NOT NULL DEFAULT 'generate', -- generate | render | master | eval | transcribe | convert
    worker_role TEXT NOT NULL,
    mcp_server TEXT,
    mcp_tool TEXT,
    status TEXT NOT NULL, -- queued | running | completed | failed | cancelled | interrupted
    prompt_text TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    seed TEXT,
    source_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    output_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    cost_usd REAL,
    error_message TEXT,
    created_at_ms INTEGER NOT NULL,
    completed_at_ms INTEGER
);
CREATE INDEX studio_jobs_by_project_status ON studio_generation_jobs(project_id, status, created_at_ms DESC);
CREATE INDEX studio_jobs_by_output_asset ON studio_generation_jobs(output_asset_id);

CREATE TABLE studio_asset_edges (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    from_asset_id TEXT NOT NULL REFERENCES studio_assets(id) ON DELETE CASCADE,
    to_rel_path TEXT NOT NULL,
    to_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    relation TEXT NOT NULL, -- concept_of | texture | atlas_page | audio_event | vfx_ref | map_ref | screen_ref | physics_ref | anim_ref | narrative_ref | timeline_clip | token_ref | prompt_ref | eval_ref | linked_project_ref | code_ref
    PRIMARY KEY (from_asset_id, to_rel_path, relation)
);
CREATE INDEX studio_asset_edges_by_target ON studio_asset_edges(project_id, to_rel_path);

CREATE TABLE studio_eval_runs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    suite_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    git_ref TEXT,
    models_json TEXT NOT NULL DEFAULT '[]',
    status TEXT NOT NULL, -- queued | running | completed | failed | cancelled | interrupted
    summary_json TEXT NOT NULL DEFAULT '{}',
    total_cost_usd REAL,
    started_at_ms INTEGER NOT NULL,
    completed_at_ms INTEGER
);
CREATE INDEX studio_eval_runs_by_project ON studio_eval_runs(project_id, started_at_ms DESC);

CREATE TABLE studio_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    source_kind TEXT NOT NULL, -- working_tree | git_head | git_commit | capture
    source_ref TEXT,
    image_rel_path TEXT NOT NULL,
    width_px INTEGER NOT NULL,
    height_px INTEGER NOT NULL,
    camera_json TEXT,
    anim_state_json TEXT,
    content_sha256 TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX studio_snapshots_by_asset ON studio_snapshots(project_id, asset_id, created_at_ms DESC);

CREATE TABLE studio_reviews (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    asset_id TEXT NOT NULL REFERENCES studio_assets(id) ON DELETE CASCADE,
    snapshot_id TEXT REFERENCES studio_snapshots(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    status TEXT NOT NULL, -- open | changes_requested | approved | resolved
    severity TEXT NOT NULL, -- note | minor | major | blocker
    anchor_kind TEXT NOT NULL, -- image_2d | sprite_frame | spine_pose | screen_node | camera_3d | map_coord | physics_body | video_frame | audio_region | design_node | eval_case
    anchor_json TEXT NOT NULL,
    session_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX studio_reviews_by_project_status ON studio_reviews(project_id, status);
CREATE INDEX studio_reviews_by_asset ON studio_reviews(asset_id, status);

CREATE TABLE studio_review_comments (
    id TEXT PRIMARY KEY NOT NULL,
    review_id TEXT NOT NULL REFERENCES studio_reviews(id) ON DELETE CASCADE,
    author_kind TEXT NOT NULL, -- operator | agent
    body TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE studio_playtest_runs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    command_display TEXT NOT NULL,
    state TEXT NOT NULL, -- running | exited | failed | cancelled
    exit_code INTEGER,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER
);
CREATE INDEX studio_playtest_runs_by_project ON studio_playtest_runs(project_id, started_at_ms DESC);
```

In `crates/meerai-store/src/studio.rs`, expose narrow typed enums (`StudioKind`, `StudioModule`, `StudioAssetKind`, `StudioParseState`, `StudioJobKind`, `StudioJobStatus`, `StudioEdgeRelation`, `StudioEvalStatus`, `StudioSnapshotSource`, `StudioReviewStatus`, `StudioReviewSeverity`, `StudioAnchorKind`, `StudioAuthorKind`, `StudioPlaytestState`) and order struct fields by identity, then state, then metadata.

```mermaid
erDiagram
    studio_projects ||--o{ studio_project_links : links
    studio_projects ||--o{ studio_worker_configs : configures
    studio_projects ||--o{ studio_assets : contains
    studio_projects ||--o{ studio_generation_jobs : tracks
    studio_projects ||--o{ studio_eval_runs : evaluates
    studio_projects ||--o{ studio_snapshots : records
    studio_projects ||--o{ studio_reviews : tracks
    studio_projects ||--o{ studio_playtest_runs : launches
    studio_assets ||--o{ studio_asset_edges : references
    studio_assets ||--o{ studio_generation_jobs : produces
    studio_assets ||--o{ studio_eval_runs : suites
    studio_assets ||--o{ studio_reviews : receives
    studio_snapshots ||--o{ studio_reviews : anchors
    studio_reviews ||--o{ studio_review_comments : threads
```

### 4.5 Multi-Studio Specialist Workers, Expanded Curated MCP Catalog & Pipelines

Studio embeds a **Director + Specialist Worker** engine modeled on [`crates/meerai-hub/src/templates.rs`](../crates/meerai-hub/src/templates.rs), running strictly inside `RuntimeProfile::Studio`. Compact base role instructions live in [`crates/meerai-core/src/prompt.rs`](../crates/meerai-core/src/prompt.rs) (keeping `make prompt-lint` green), while project-specific style rules and role overrides live in `.meerai/studio/constitution.md` and optional `.meerai/studio/prompts/<role>.md` files (matching Hub's `.meerai/prompts/workers/<id>.md` pattern). Every worker retains persistent `MemoryScope::WorkerType(<role_id>)`.

#### 4.5.1 Specialist Worker Roster by Discipline

| Group | Role IDs & Core Responsibilities | Bound MCP Categories |
| --- | --- | --- |
| **Shared Kernel** | `director` (breaks briefs into tasks, enforces Constitution, tracks lineage), `critic-qa` (multimodal Vision/Audio/Eval QA gate emitting anchored pins) | None (`studio-dispatch_worker`, `studio-create_review`) |
| **Game Studio (`game`)** | `storyteller`, `artist-2d`, `artist-3d`, `tech-artist-3d`, `animator`, `gfx-vfx`, `audio-designer`, `level-designer`, `ui-designer`, `physics-engineer`, `gameplay-coder` | `comfyui`, `image-gen`, `pixellab`, `aseprite`, `trellis`, `hunyuan3d`, `tripo3d`, `meshy`, `rodin`, `blender`, `kokoro`, `elevenlabs`, `stable-audio` |
| **Video & Motion (`video`, `motion`)** | `screenwriter` (scripts, beats, shot lists), `storyboard-artist` (keyframe boards), `video-director` (I2V/T2V shot generation), `video-editor` (cuts, pacing, captions, `.otio`), `motion-designer` (`.motion.json`, `Motion Canvas`/`Remotion`), `colorist` (LUTs, scopes, shot matching) | `image-gen`, `comfyui`, `wan`, `ltx-video`, `veo`, `runway`, `kling`, `luma`, `whisper`, `kokoro`, `chatterbox`, `elevenlabs`, `ace-step` |
| **Audio & DAW (`audio`)** | `composer` (music loops, adaptive stems, MIDI), `foley-artist` (SFX, ambience, layering), `voice-director` (VO casting, emotion, retakes), `mixing-engineer` (EQ/gain/panning, LUFS mastering), `podcast-editor` (transcript-based cuts, filler removal, chapters) | `ace-step`, `kokoro`, `chatterbox`, `elevenlabs`, `stable-audio`, `suno`, `cartesia`, `whisper` |
| **Design (`design`)** | `brand-strategist` (palette, OKLCH/type scale, voice), `ui-ux-designer` (flows, artboards, auto-layout), `illustrator` (hero art, editorial visuals), `icon-smith` (crisp SVG/icon sets), `accessibility-auditor` (WCAG AA/AAA, contrast, focus order), `design-coder` (Flutter, Tailwind/React, SwiftUI, Compose, Canvas UI) | `image-gen`, `comfyui`, `penpot`, `figma`, `playwright` |
| **AI Dev (`ai_dev`)** | `prompt-architect` (`.prompt.yaml`, CoT/structured schemas), `eval-engineer` (`.eval.json`, rubrics, golden sets, judge calibration), `workflow-builder` (`.agent-flow.json`, RAG/chunking), `mcp-engineer` (`.mcp-spec.json`, tool budgets, schema fuzzing), `red-teamer` (injection, jailbreak, secret-leak probes) | `context7`, `playwright`, `custom` |
| **Extended Blueprints** | `product-stager` (`spatial_3d`: lighting, colorway matrices, camera paths), `comic-letterer` (`comic_story`: panels, gutters, balloons, pacing), `curriculum-designer` (`course_docs`: lesson arcs, explorable widgets, quizzes) | `blender`, `image-gen`, `elevenlabs`, `custom` |

#### 4.5.2 Cross-Studio Creative & Engineering Pipelines

```mermaid
flowchart TD
    subgraph V["Video Gen + NLE Pipeline"]
        VS["Script + Shot List (screenwriter)"] --> VB["Storyboard Frames (storyboard-artist + image-gen)"]
        VB --> VG["I2V / T2V Shots (video-director + Veo/Runway/Kling/Luma)"]
        VG --> VT["Assemble .timeline.json + Whisper Captions + LUTs (video-editor/colorist)"]
        VT --> VR["ffmpeg Render (MP4/WebM/ProRes) or .otio Export"]
    end
    subgraph A["Audio / DAW + Transcript-Edit Pipeline"]
        AS["Voice/SFX/Music Brief (composer/foley/voice)"] --> AG["Generate Stems (ElevenLabs/StableAudio/Suno/Cartesia)"]
        AG --> AW["Whisper Transcript Sync + Text-Based Cut & Crossfade"]
        AW --> AM["DAW Mix + BS.1770 LUFS (-14/-16) + Pure-Rust WAV Bounce"]
    end
```

```mermaid
flowchart TD
    subgraph D["Design-to-Code Round-Trip"]
        DT["W3C .tokens.json + Constitution (brand-strategist)"] --> DC["Artboards & Variants .design.json (ui-ux-designer / figma)"]
        DC --> DA["WCAG AA/AAA Contrast + Safe-Area Audit"]
        DA --> DX["Codegen: Flutter / Tailwind / SwiftUI / Compose / Canvas UI"]
        DX --> DV["Playwright / Viewport Screenshot Diff vs Artboard (critic-qa)"]
    end
    subgraph AI["AI Dev Prompt -> Eval -> Ship Loop"]
        AP["Author .prompt.yaml + Output Schema (prompt-architect)"] --> AA["Multi-Model Arena (2-6 models via genai)"]
        AA --> AE["Run .eval.json Golden Suite + Red-Team (eval-engineer/red-teamer)"]
        AE --> AT["Inspect Trace Flamegraph, Cache Hit % & Cost Pareto"]
        AT --> AX["Export Typed TS/Python/Rust SDK & CI Regression Tests"]
    end
```

```mermaid
flowchart TD
    subgraph G3["Game 3D Model Pipeline"]
        B3["Constitution + Brief (director)"] --> T3["Turnaround Views (artist-2d)"] --> L3["Concept Lock"] --> M3["Tripo3D / Meshy / Rodin / Hunyuan3D"] --> N3["Retopo / Rig / gltfpack (tech-artist-3d + blender)"] --> Q3["6-Angle Turntable (critic-qa)"] --> P3["Rapier Collider + Three.js Binding"]
    end
    subgraph G2["Game 2D / Sprite / Spine Pipeline"]
        B2["Palette + Proportions"] --> C2["Concept Lock / PixelLab / Aseprite"] --> S2["Segment Parts or Slice Frames"] --> PA["Pack Atlas (guillotiere)"] --> R2["Spine 4.2 Rig / AnimSM"] --> Q2["Contact Sheet QA (critic-qa)"]
    end
```

#### 4.5.3 Expanded Curated MCP Catalog & Per-MCP Studio Vault

Every preset ships **disabled by default** in the Studio MCP catalog. Credentials stay encrypted inside Studio's SQLite `vault_secrets` (`kind = 'mcp'`) using `McpAuthService` ([`crates/meerai-engine/src/mcp_auth.rs`](../crates/meerai-engine/src/mcp_auth.rs)), `McpCredential::{Bearer, Env, OAuth}` ([`crates/meerai-common/src/secrets.rs`](../crates/meerai-common/src/secrets.rs)), and `mcp_vault_key(scope, server)`.

| Preset ID | Category | Kind | Transport | Auth Modes | Default Approval | Vault Slot Key |
| --- | --- | --- | --- | --- | --- | --- |
| `comfyui` | 2D / Texture / Local Gen | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "comfyui")` |
| `image-gen` | 2D Concept / Design / Storyboards (Gemini/Flux/Fal/Replicate) | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "image-gen")` |
| `pixellab` | 2D Pixel Art & Sprite Anim | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "pixellab")` |
| `aseprite` | 2D Pixel / Spritesheet Editing | Editor | `Stdio` (local) | `None`, `Env` | `ask` | `mcp_vault_key(scope, "aseprite")` |
| `penpot` | Open-Source Design & W3C DTCG `2025.10` Sync | Read/Sync | `Http` / `Stdio` | `None`, `Bearer`, `OAuth` | `ask` | `mcp_vault_key(scope, "penpot")` |
| `figma` | Design Frames & Token Import | Read/Sync | `Http` / `Stdio` | `Bearer`, `OAuth` | `ask` | `mcp_vault_key(scope, "figma")` |
| `trellis` | 3D Open-Weights (`TRELLIS.2` 4B O-Voxel PBR) | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "trellis")` |
| `hunyuan3d` | 3D Open-Weights (`Hunyuan3D-2.1` DiT + Paint PBR) | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "hunyuan3d")` |
| `tripo3d` | 3D Mesh Gen & Rigging | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "tripo3d")` |
| `meshy` | 3D Mesh, PBR Texture & Rig | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "meshy")` |
| `rodin` | 3D High-Detail Generation | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "rodin")` |
| `blender` | 3D Scene, Retopo, Rig, `bpy` | Editor | `Stdio` (local) | `None`, `Env` | `ask` (mandatory default) | `mcp_vault_key(scope, "blender")` |
| `wan` | Video Gen Open-Weights (`Wan 2.2/3.0` MoE T2V/I2V/S2V) | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "wan")` |
| `ltx-video` | Video Gen Open-Weights (`LTX-2.3/2.5` joint A/V DiT) | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "ltx-video")` |
| `veo` | Video Gen (Gemini / Veo) | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "veo")` |
| `runway` | Video Gen (I2V / T2V / Motion) | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "runway")` |
| `kling` | Video Gen (I2V / T2V) | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "kling")` |
| `luma` | Video Gen & Camera Moves | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "luma")` |
| `whisper` | STT / Word-Level Captions | Utility | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "whisper")` |
| `ace-step` | Audio Music Open-Weights (`ACE-Step 1.5` sub-10s/LoRA) | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "ace-step")` |
| `kokoro` | Local TTS Open-Weights (`Kokoro-82M` `Apache-2.0`) | Generator | `Http` / `Stdio` | `None`, `Env` | `ask` | `mcp_vault_key(scope, "kokoro")` |
| `chatterbox` | Open Voice Cloning + Emotion + `PerTh` Watermark | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` | `mcp_vault_key(scope, "chatterbox")` |
| `elevenlabs` | Audio SFX, Foley & Voice | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "elevenlabs")` |
| `stable-audio` | Audio Ambience & Music | Generator | `Http` / `Stdio` | `None`, `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "stable-audio")` |
| `suno` | Adaptive Music & Stems | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "suno")` |
| `cartesia` | Low-Latency Voice Synth | Generator | `Http` / `Stdio` | `Bearer`, `Env` | `ask` (cost-capped) | `mcp_vault_key(scope, "cartesia")` |
| `playwright` | Browser Screenshots & E2E Diff | Editor/QA | `Stdio` (local) | `None`, `Env` | `ask` | `mcp_vault_key(scope, "playwright")` |
| `context7` | Up-to-Date SDK Docs | Read/Search | `Http` / `Stdio` | `None`, `Bearer` | `ask` | `mcp_vault_key(scope, "context7")` |
| `custom` | User-Defined MCP Server | Generator/Editor | `Stdio` / `Http` | `None`, `Bearer`, `Env`, `OAuth` | `ask` | `mcp_vault_key(scope, <server_name>)` |

- **Generator vs. Editor separation:** Generator MCPs enforce per-job + per-role `max_cost_usd` caps and validate outputs before indexing. Editor MCPs (`blender`, `aseprite`, `playwright`) can run local scripts or touch host resources, so they **never** auto-trust and default to `approval_mode = "ask"`.

### 4.6 Shared Super-Engines, Studio Disciplines & Universal File Preview

#### 4.6.1 Universal File Preview Matrix

Every project file opens directly inside Studio with a dedicated live preview — single-click opens a **transient preview tab** (italic), double-click or editing pins it, and **Split Preview** pairs source beside live preview.

| File Extensions / Types | Studio | Preview Surface & Engine | Interactive Controls | Headless Snapshot |
| --- | --- | --- | --- | --- |
| `.timeline.json`, `.otio` | Video / Motion | `VideoNleView` (`timeline` + proxy frames + `wgpu` overlay) | Multi-track scrub, cut/trim/ripple, speed ramp, transitions, LUT sliders, kinetic captions, aspect preview (`16:9`/`9:16`/`1:1`) | Keyframe PNG / `ffmpeg` render |
| `.mp4`, `.webm`, `.mov`, `.mkv` | Video | `VideoNleView` (cached `ffprobe`/`ffmpeg` proxy filmstrip) | Frame-step, audio waveform track, in/out markers, inspect codec/fps/HDR/bitrate | Frame PNG |
| `.srt`, `.vtt`, `.ass` | Video / Audio | `VideoNleView` / `AudioDawView` caption & transcript panel | Edit text synced to timestamps, style preview, speaker tags, export SRT/VTT/ASS | No (text) |
| `.motion.json`, `.lottie` (`dotLottie v2` state machine), `.riv` (read-only Rive preview) | Motion / Game | `MotionEditorView` / `AnimStateMachineView` (`vello` / `timeline` / `graph`) | Easing curves, spring presets, interactive state machines, `Motion Canvas`/`Remotion` preview, MP4/WebM export | Keyframe PNG |
| `.daw.json`, `.mid` | Audio | `AudioDawView` (`firewheel` + `fundsp` + `symphonia` + `rustfft` + `ebur128` + `hound`) | Lock-free multi-track DSP mixer, EQ/reverb/synth, MIDI piano roll, LUFS meter, transcript cuts, WAV bounce | Waveform PNG |
| `.wav`, `.ogg`, `.mp3`, `.sfx.json` | Audio / Game | `AudioPreviewView` (`symphonia` + `rustfft` + `firewheel-cpal`) | Waveform + spectrogram, LUFS/peak meter, loop markers, jitter randomizer, 2D/3D spatial panner | Waveform PNG |
| `.design.json` | Design | `DesignCanvasView` (`taffy` + `parley` + `vello`/`vello_cpu`) | Auto-layout, breakpoints, component variants, prototype click-through, redline/inspect, live code diff | Artboard PNG |
| `.tokens.json` (W3C DTCG `2025.10`) | Design | `DesignTokensView` | OKLCH/Display-P3/sRGB palettes, typography/spacing/radius/motion matrix, WCAG AA/AAA, Flutter/Tailwind/SwiftUI/Compose/Penpot | Palette PNG |
| `.prompt.yaml` | AI Dev | `PromptArenaView` (`ProviderCatalog` + `genai`) | Variable templating, structured schema preview, side-by-side 2–6 model Arena (diff/TTFT/tokens/USD) | No (text/JSON) |
| `.eval.json` (Promptfoo-compatible) | AI Dev | `EvalMatrixView` (`studio_eval_runs`) | Golden dataset table, deterministic + LLM-judge assertions, regression heatmap vs Git `HEAD`, Pareto plot | Report JSON/PNG |
| `.agent-flow.json`, `.agent-card.json` (A2A) | AI Dev | `AgentFlowView` (`graph` engine) | Multi-agent/RAG node graph, A2A Agent Card editor & JSON-RPC/SSE playground, chunk inspector | Graph PNG |
| `.otel.json` (OTel GenAI) | AI Dev | `AgentTraceView` | Vendor-neutral `gen_ai.*` span flamegraph, token/cache breakdown, compaction events | No (text/JSON) |
| `.mcp-spec.json` | AI Dev | `McpLabView` (`meerai-mcp`) | Stateless Streamable HTTP JSON-RPC console, **MCP Apps** UI sandbox preview, schema fuzzer, `LazyToolset` token budget audit | No (text) |
| `.glb`, `.gltf`, `.obj` (`tobj`), `.vrm`, `.spz`, `.ply` (3DGS) | Game / Spatial 3D | `Model3DViewport` (`wgpu` + `gltf` + `wgpu-3dgs-core` + `EXT_meshopt_compression`) | Orbit/pan/zoom, PBR/IBL + **`KHR_gaussian_splatting`**, colorway matrices, camera paths, debug overlays, raycast pick | PNG + 6-angle turntable |
| `.png`, `.webp`, `.svg` (`resvg`), `.ktx2` (uncompressed), `.openrig.json` | Game / Design | `Model2DViewport` (Flutter Canvas + `FragmentProgram`) | Integer zoom `1x`–`16x`, alpha check, channel isolate, 3×3 tile check, normal-map light (`.psd` deferred) | Yes |
| `.spine.json` + `.atlas` + `.png` | Game | `SpineEditorView` (`game::spine` + `Canvas.drawVertices`) | Setup/Animate, skin switch, IK/mesh overlays, Dopesheet/Bezier curves, event SFX (5b: Path/Physics/Clipping) | Pose + contact sheet |
| `.sprite.json`, `*.aseprite.json` + `.png`, `.atlas` | Game | `SpriteWorkshopView` | Pixel grid, playback, onion skin, slicer, hitboxes/9-slice, `guillotiere` atlas fill (binary `.ase` deferred) | Yes |
| `.anim-sm.json`, `.anim-events.json` | Game | `AnimStateMachineView` (`graph` engine) | Live parameter toggle, transitions, synchronized SFX/VFX/hitbox event markers | State graph PNG |
| `.wgsl`, `.glsl` (`wgpu` `glsl`), `.vfx.json` | Game / Video | `GfxVfxShaderView` (`wgpu` sandbox) | Live 60 FPS preview, uniform sliders, particle emitters, LUT preview | Yes |
| `*.tsl.ts` (Three.js TSL) | Game | `GfxVfxShaderView` (code + uniform schema + Vite HMR) | Lexical highlight, uniform sliders, TS diagnostics via `lsp-*`/`tsc`, live WebGPU Vite preview | Via Vite harness |
| `.map3d.json`, `.map2d.json`, `.tmj`, `.ldtk` | Game | `MapEditorView` (`wgpu` 3D / Flutter 2D Canvas) | Modular instances, heightmap, lights/fog, triggers, spawns, tile layers, parallax | Yes |
| `.screen.json` | Game | `ScreenDesignerView` (zero HTML/CSS) | Safe areas, interactive states, D-pad focus order, mock data sliders, Flow Graph, `threejs_canvas_ui` | Yes |
| `.story.json`, `.dialogue.json`, `.quest.json`, `strings.<locale>.json` | Game / Comic | `NarrativeGraphView` (`graph` engine) | Beat outline, branching choice simulator, speaker portraits, voice cue audition, missing-key checks | Graph PNG |
| `.physics.json` | Game | `PhysicsSandboxView` (`rapier3d`/`rapier2d`) | Collider wireframe, layer matrix, live drop/impulse/raycast/hitbox step debugger | Yes |
| `.comic.json`, `.book.json` | Comic / Story | `ComicLayoutView` (Canvas) | Panel/gutter grid, speech balloons, character consistency locker, VO audiobook export, PDF/ePub/VN | Page PNG |
| `.course.json`, `.deck.json` | Course / Docs | `CourseStudioView` (Markdown + Canvas + Timeline) | Slide/lesson preview, embedded interactive widgets, narrated timeline, quiz graphs | Slide PNG |
| `.meerai/studio/constitution.md`, `.md`, `.ts`, `.py`, `.rs`, `.json`, `.jsonc`, `.yml` | All | `meerai-client-core` Markdown AST & Lexical Code/Diff Viewer | Formatted preview, lexical highlighting (extend `code.rs` with `Wgsl`/`Glsl`; tree-sitter lives in `meerai-syntax`), diff vs `HEAD` | No (text) |

#### 4.6.2 Cross-Studio Superpowers (Shared Kernel Capabilities)

- **Universal Provenance DAG:** Every `studio_generation_jobs` row (`generate | render | master | eval | transcribe | convert`) links `source_asset_id -> output_asset_id` across studios: e.g., *Story Beat -> Concept Turnaround -> 3D Model -> Trailer Shot -> Launch Video*.
- **Unified Cost Estimator & Budget Cockpit:** Before dispatching paid generator MCPs (`veo`, `runway`, `tripo3d`, `elevenlabs`, `image-gen`) or multi-model AI evals, Studio estimates expected USD cost and enforces per-role `max_cost_usd` and per-suite `max_eval_cost_usd` ceilings.
- **Asset Indexer & Project Constitution:** Debounced `notify` watcher (250 ms), SHA-256 hashing, incremental re-parse, cached thumbnails under `<data_dir>/meerai/studio/thumbnails/<project_id>/<sha256>.png`, and shared `.meerai/studio/constitution.md` injected into every specialist worker brief.
- **Cross-Project Asset Links (`studio_project_links`):** Explicitly opt-in, read-only, SHA-256-pinned references allowing reuse of brand tokens, audio stems, characters, or prompts across separate Studio projects.
- **Git-Native Creative Versioning:** Sidecars, constitutions, tokens, prompts, and eval suites diff cleanly in Git; binary assets work natively with Git LFS; working tree vs `HEAD` diffs work across images, eval scores, and code.

#### 4.6.3 Game Studio (`game`)

- **3D Model & Gaussian Splatting Preview (`crates/meerai-studio-render`):** `wgpu` + `gltf` PBR metallic-roughness + **`wgpu-3dgs-core`** (`KHR_gaussian_splatting` / `.spz` v3–v4 with zero CUDA lock-in), IBL presets, sockets, morph targets, skeletal skinning, debug overlays, raycast picking, and 6-angle turntable capture for `critic-qa`. Open-weights **`TRELLIS.2`** (4B O-Voxel PBR) and **`Hunyuan3D-2.1`** join commercial 3D MCPs.
- **2D Layered Cutouts & Sprite/Atlas Workshop:** Layer visibility/blend stack, Flutter `FragmentProgram` 2D normal-map lighting, integer zoom `1x`–`16x`, playback/onion skin, uniform/island slicer, `.sprite.json` metadata, `*.aseprite.json` import, and deterministic `guillotiere` atlas packer (`texture_packer_json`, `libgdx_atlas`, `godot_tres`, `unity_tpsheet`).
- **Clean-Room Spine 4.2 + `dotLottie v2` Open State Machines:** Phase 8a delivers clean-room Spine 4.2 FK, 2-bone `Ik`, and `Transform` constraints, weighted meshes/`LinkedMesh`/FFD, cubic Bezier timelines, Dopesheet/Curve editor, `SpineEditOp` undo/redo, OpenRig/glTF 2D export, Esoteric Software license notice, and lossless round-trip of Phase 8b fields; Phase 8b adds live `Path`, `Physics`, and `Clipping` constraint simulation. **`dotLottie v2`** (`.lottie` JSON state machines) and optional read-only **`Rive`** (`.riv`) preview support reactive vector animation.
- **Unified Animation State Machine (`.anim-sm.json`, `.anim-events.json`):** Graph linking glTF 3D, Spine 2D, `dotLottie v2`, and Sprite clips with parameters, blend trees, layer masks, and frame-exact SFX/VFX/hitbox events.
- **GFX/VFX Shader Lab:** PBR ORM/normal 3×3 repeat inspector, native `wgpu` WGSL/GLSL live sandbox, `*.tsl.ts` shader code/uniforms with Vite HMR preview, and `.vfx.json` particle emitter composer.
- **Map / Level Editor:** `.map3d.json` modular `.glb` + `.spz` splat assembly, terrain heightmap, lights/fog/skybox, triggers/waypoints; `.map2d.json`/`.tmj`/`.ldtk` multi-layer tilemaps.
- **Cross-Platform Screen/HUD Designer (`.screen.json`):** Layout via `taffy` + `parley`, zero HTML/CSS (`threejs_canvas_ui` with bundled OFL/Apache MSDF font atlas, 9-slice quads, safe areas, D-pad focus order, live mock data sliders, Flow Graph).
- **Narrative, Dialogue & Quest Studio:** `.story.json`, `.dialogue.json`, `.quest.json`, `strings.<locale>.json` with choice walkthrough simulator, voice audition (`kokoro`/`chatterbox`/`elevenlabs`), dead-end and missing-locale validation.
- **Rapier Physics Workbench (`crates/meerai-studio-physics`):** Auto-collider fit (`parry3d`/`parry2d`), `.physics.json` layer matrix, joints, kinematic controller tuning, drop/impulse/raycast/hitbox debugger, 1:1 `@dimforge/rapier*-compat` output.
- **Three.js Tier-1 Codegen & Playtest:** Generates 9 typed TS modules (`assets.ts` incl. native WebGPU `GaussianSplatLoader`, `animations.ts`, `vfx.ts`, `audio.ts`, `maps.ts`, `narrative.ts`, `screens.ts`, `physics.ts`, `world-bootstrap.ts`) plus Tier-2 Godot 4 / Bevy / Unity adapters. Playtest runs on explicit operator trigger via `AppTerminalView` local PTY or supervised host process (non-sandboxed).

#### 4.6.4 Video Generator, NLE & Motion Graphics Studio (`video`, `motion`)

- **AI Storyboard-to-Video Pipeline:** `screenwriter` writes timed beats; `storyboard-artist` generates locked start/end keyframes via `image-gen`/`comfyui`; `video-director` generates shots via local open-weights **`wan`** (`Wan 2.2/3.0` MoE) and **`ltx-video`** (`LTX-2.3/2.5` joint audio+video single-pass DiT) or cloud `veo`/`runway`/`kling`/`luma` MCPs with full seed/cost lineage.
- **Non-Linear Timeline Editor (`.timeline.json`):** Multi-track video, B-roll, overlay, audio, SFX, and caption lanes; ripple cut, trim, slip, speed ramp, cross-dissolve/wipe transitions, keyframed position/scale/opacity/rotation, and nested compound clips.
- **GPU Compositing, Color LUTs & Captions:** Apply `.cube` 3D LUTs, exposure/contrast/saturation grading, chroma-key, lower-thirds, and 3D/TSL overlays in `wgpu` over cached `ffmpeg` proxy frames. Integrate `whisper` MCP word-level timestamps for animated **kinetic captions** (`.srt`/`.vtt`/`.ass`).
- **Smart Aspect-Ratio Reframing:** Single timeline previews and renders `16:9` (YouTube), `9:16` (Shorts/Reels/TikTok), and `1:1` variants with per-shot focal-point keyframes.
- **Programmatic Motion Graphics (`motion`):** Author declarative `.motion.json` sequences OR scaffold code-driven **`Motion Canvas`** (`MIT`, TypeScript generators ideal for technical explainers/demo reels) and **`Remotion`** (React/TS parameterized batch video) projects alongside `dotLottie v2` animated vector assets.
- **GPL-Free Export & Interchange:** Opt-in user-installed `ffmpeg` renders `MP4 (H.264/HEVC)`, `WebM (VP9)`, or `ProRes`. Export pure-JSON **OpenTimelineIO (`.otio`)** to hand timelines off seamlessly to DaVinci Resolve, Premiere Pro, or Final Cut.

#### 4.6.5 Audio Generator, Foley, Music & Podcast/DAW Studio (`audio`)

- **Lock-Free Multi-Track DAW & DSP Graph (`.daw.json`):** Powered by **`firewheel` + `firewheel-cpal`** (`MIT`/`Apache-2.0`, zero audio-thread mutexes, silence optimization, device-unplug recovery) and **`fundsp`** (`MIT`/`Apache-2.0`, composable EQ/filter/reverb/compressor/synth nodes) across voice, SFX, ambience, music stems, and master bus tracks.
- **Open-Weights Local Audio Generation:** Generate full songs/stems with repainting & style LoRAs via **`ace-step`** (`ACE-Step 1.5`), ultra-fast multilingual local TTS via **`kokoro`** (`Kokoro-82M` `Apache-2.0`), and zero-shot voice cloning with emotion control & `PerTh` watermarking via **`chatterbox`**, alongside cloud `elevenlabs`, `stable-audio`, `suno`, and `cartesia`.
- **Pure-Rust Analysis & Offline Bounce:** `symphonia` decodes WAV/OGG/MP3; `rustfft` renders live spectrograms; `ebur128` enforces broadcast/streaming targets (`-14 LUFS` YouTube/Spotify, `-16 LUFS` Podcast, `-1.0 dBTP`); `hound` bounces lossless stereo/multitrack WAV masters and individual stems **100% offline without `ffmpeg`**.
- **Text-Based Transcript Audio Editing:** Pair `whisper` word-level transcripts with `.daw.json` so operators cut filler words ("um", "uh", dead air) by deleting text — Studio automatically computes ripple cuts and equal-power crossfades on the audio track.
- **Adaptive Dynamic Music Matrix & Game `.sfx.json`:** Vertical stems (`drums`, `bass`, `melody`, `intensity_high`) + zero-crossing horizontal transitions, optional `.mid` via `midly`, procedural `fundsp` synth chimes, and spatial cue banks compiling into Three.js `AudioBank`.

#### 4.6.6 Design, Brand, Vector & Prototyping Studio (`design`)

- **GPU-Accelerated Infinite Artboard Canvas (`.design.json`):** Powered by **`taffy`** (Flexbox/CSS Grid auto-layout), **`parley`** (BiDi/complex-script shaping), and **`vello` / `vello_cpu`** (120 FPS GPU compute 2D vector rendering on `wgpu` with sparse-strip CPU fallback). Frames, responsive breakpoints (`390`, `768`, `1280`, `1440`, `1920`), reusable components with typed variants, and crisp vector/SVG shapes.
- **W3C DTCG `2025.10` Tokens & Open-Source `Penpot` Sync:** Author semantic palettes (OKLCH, Display-P3, sRGB), light/dark modes, typography scales, spacing, radii, shadows, and motion curves in `.tokens.json` compliant with the stable **W3C DTCG `2025.10`** spec; sync natively with open-source **`Penpot`** (or `figma` MCP); export Flutter `ThemeData`, Tailwind v4/CSS vars, SwiftUI, Jetpack Compose, and `threejs_canvas_ui`.
- **Accessibility & Brand Constitution Audit:** Real-time **WCAG AA / AAA** contrast checks, minimum touch-target (`44×44` / `48×48`), font legibility, focus-order checks, and colorblind simulation overlays (`deuteranopia`, `protanopia`, `tritanopia`).
- **Interactive Prototypes & Asset Workshop:** Wire click/hover/transition flows on the shared `graph` engine; generate consistent icon/illustration batches with `icon-smith`/`illustrator` (`image-gen`/`comfyui`).
- **Live Design-to-Code Round-Trip:** `design-coder` generates real UI code (`Flutter`, `Tailwind/React`, `SwiftUI`, `Compose`, `threejs_canvas_ui`) and captures rendered screenshots via `playwright` MCP or native desktop viewport, diffing them directly against the `.design.json` artboard using Studio's Rust **Pixel-Diff Heatmap** (`critic-qa`).

#### 4.6.7 AI Developer, Prompt, Agent & Eval Studio (`ai_dev`)

- **Prompt Playground & Multi-Model Arena (`.prompt.yaml`):** Version system/user templates, typed `{{variables}}`, few-shot examples, and `schemars` JSON output schemas in Git. Run **2–6 models side-by-side** directly through `ProviderCatalog` + `genai` comparing output text diff, structured JSON validity, TTFT, total latency, token count, cache read tokens, and exact USD cost.
- **Promptfoo-Compatible Eval Matrix & Red-Team Lab (`.eval.json`, `studio_eval_runs`):** Run golden datasets (import/export **Promptfoo-compatible** YAML/JSON suites) combining deterministic assertions with calibrated LLM-as-judge rubrics and `red-teamer` adversarial injection/secret-leak probes. Render **Git `HEAD` vs working tree regression heatmaps** and **quality-vs-cost Pareto charts**.
- **OpenTelemetry GenAI Trace & Context Flamegraph (`.otel.json`):** Replay any `SessionEvent` log or imported **OTel GenAI semantic-convention** (`gen_ai.*`) trace as an interactive timeline flamegraph showing tool calls, retries, step latency, `ContextBreakdown` token composition, prompt cache hit %, and exact compaction events.
- **Visual Multi-Agent, A2A & RAG Workflow Graph (`.agent-flow.json`, `.agent-card.json`):** Design routing, parallel fan-out, critic loops, memory scopes, and RAG pipelines visually; author **A2A (Agent2Agent Protocol)** `.well-known/agent.json` Agent Cards and test inter-agent JSON-RPC/HTTP/SSE delegation.
- **MCP Stateless Streamable HTTP Lab & MCP Apps Sandbox (`.mcp-spec.json`):** Connect to any local or remote MCP server through `meerai-mcp`, send live stateless Streamable HTTP JSON-RPC calls, preview interactive **MCP Apps** UI payloads safely in a sandboxed viewer, verify `LazyToolset` token admission budgets, fuzz malformed inputs, and audit secret scrubbing.
- **Codegen & CI Gate:** Export typed **TypeScript**, **Python**, or **Rust** client wrappers, prompt constants, and CI-runnable `meerai studio eval --suite ... --fail-below ...` regression checks.

#### 4.6.8 Extended Out-of-the-Box Studio Templates & Hybrid Mashups

| Template ID | Studio Vision & Killer Workflows | Key Sidecars & Exports |
| --- | --- | --- |
| **`spatial_3d`** (3D Product / Arch Viz) | Colorway/material variant matrix over PBR `.glb` models, studio IBL lighting rigs, turntable & spline camera-path video renders, Blender MCP cleanup | `.glb`, `.map3d.json`, `.timeline.json` → 4K PNGs, WebGPU configurator, turntable MP4 |
| **`comic_story`** (Comic, Manga, Webtoon & Book) | **Character Consistency Locker** (reference sheets + seeds + traits injected into every panel prompt), dynamic panel/gutter grid, speech balloons, VO audiobook track | `.comic.json`, `.book.json`, `.story.json` → PDF, ePub, vertical Webtoon PNGs, narrated VN |
| **`course_docs`** (Interactive Course & Explorable Docs) | Markdown lessons fused with live interactive canvas widgets, narrated video/audio timeline, slide decks, and branching quiz/exercise graphs | `.course.json`, `.deck.json`, `.timeline.json` → Static HTML/MD bundle, slides, quiz JSON, narrated MP4 |
| **`custom`** (Composable Hybrid Blueprint) | Operator picks any subset of modules + custom workers/MCPs/folders via `.meerai/studio/blueprint.jsonc` | **Mashup examples:** *Indie Game Launch* (`game+video+audio+design`), *AI Product Launch* (`ai_dev+design+motion+video`), *YouTube & Podcast Studio* (`video+audio+design`) |

#### 4.6.9 Unified Review, Diffing & Polymorphic `StudioToolset` (`studio-*`)

Every studio shares the same anchored review pin loop (`Open` -> `ChangesRequested` | `Approved` -> `Resolved`) across 11 anchor types (`Image2D`, `SpriteFrame`, `SpinePose`, `ScreenNode`, `Camera3D`, `MapCoord`, `PhysicsBody`, `VideoFrame`, `AudioRegion`, `DesignNode`, `EvalCase`), sending structured pin JSON + bounded PNGs via `AgentCommand::SubmitPromptWithImages`.

**Module-filtered `StudioToolset` (every description `<= 160` bytes for `make prompt-lint`):** Wrapped in `meerai_core::LazyToolset` (matching `HubManagerToolset` and `McpAuthToolset`) and exposing **only Kernel tools + tools matching the active project's enabled `modules`**:

| Module | Tools (`EffectClass` / `PermissionAction`) |
| --- | --- |
| **Kernel (always on)** | `studio-list_assets` (`Read`), `studio-inspect_asset` (`Read`), `studio-validate_project` (`Read`), `studio-get_graph` (`Read`), `studio-list_jobs` (`Read`), `studio-list_reviews` (`Read`), `studio-dispatch_worker` (`Write`), `studio-create_review` (`Write`), `studio-resolve_review` (`Write`), `studio-capture_preview` (`Write`), `studio-generate_bindings` (`Write`), `studio-run_preview` (`Execute`/`Shell`, explicit non-sandboxed host process), `studio-export_assets` (`Execute`/`Shell`, offline `ExecutionWorld`) |
| **`ai_dev`** | `studio-edit_prompt` (`Write`), `studio-run_arena` (`Execute`/`External`), `studio-run_eval` (`Execute`/`External`), `studio-inspect_trace` (`Read`), `studio-probe_mcp` (`Read`) |
| **`design`** | `studio-edit_design` (`Write`), `studio-edit_tokens` (`Write`), `studio-audit_design` (`Read`), `studio-export_design` (`Write`) |
| **`audio`** | `studio-edit_daw` (`Write`), `studio-edit_sfx` (`Write`), `studio-analyze_audio` (`Read`), `studio-bounce_audio` (`Write`) |
| **`video` / `motion`** | `studio-edit_timeline` (`Write`), `studio-edit_subtitles` (`Write`), `studio-edit_motion` (`Write`), `studio-render_timeline` (`Execute`/`Shell`, opt-in `ffmpeg`), `studio-export_otio` (`Write`) |
| **`game` / `spatial_3d`** | `studio-scaffold_threejs` (`Write`), `studio-inspect_spine` (`Read`), `studio-edit_spine` (`Write`), `studio-edit_anim_sm` (`Write`), `studio-edit_vfx` (`Write`), `studio-edit_map` (`Write`), `studio-edit_narrative` (`Write`), `studio-get_screen` (`Read`), `studio-edit_screen` (`Write`), `studio-slice_spritesheet` (`Write`), `studio-pack_atlas` (`Write`), `studio-edit_physics` (`Write`), `studio-simulate_physics` (`Read`) |
| **`comic_story` / `course_docs`** | `studio-edit_comic` (`Write`), `studio-edit_course` (`Write`) |

### 4.7 HTTP/SSE API & C-ABI FFI Surface

All routes mount under `/api/studio/*` behind existing `ServeAuth` / Bearer / Cloudflare Access / `Origin` / `Host` / CORS middleware in [`crates/meerai-daemon/src/server.rs`](../crates/meerai-daemon/src/server.rs). Add `studio_enabled: bool` (default `false`) to `HealthResponse` and `studio_data_dir` / `studio_vault_mode` to `DaemonRuntimeInfo`. All DTOs in `crates/meerai-protocol/src/studio.rs` obey `ONLY = {"serde"}` (zero `serde_json::Value`). Binary downloads fail closed under `ServeAuth::None` and enforce allowlisted `Content-Type`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-store`, and `CSP: default-src 'none'`.

| Method | Path | Purpose | Guard / Lock |
| --- | --- | --- | --- |
| `GET` | `/api/studio/templates` | List built-in & custom Studio Blueprint templates | Operator auth |
| `GET` / `POST` / `DELETE` | `/api/studio/projects`, `/api/studio/projects/{id}` | List, create/scaffold from template, or unregister project | Auth; confirm on `DELETE` |
| `GET` / `PUT` | `/api/studio/projects/{id}/manifest`, `/modules` | Read/save `.meerai/studio.jsonc` or toggle composable modules | `base_sha256` lock |
| `GET` / `POST` / `DELETE` | `/api/studio/projects/{id}/links` | Manage explicit read-only cross-project asset links | Confirm + SHA-256 pin |
| `GET` / `PUT` | `/api/studio/projects/{id}/workers`, `/workers/{role}` | List/update per-role LLM, MCPs, approval mode, spend cap | JSON + Origin |
| `POST` | `/api/studio/projects/{id}/workers/{role}/dispatch` | Queue a specialist worker task | Spend cap + approval gate |
| `GET` / `POST` | `/api/studio/projects/{id}/jobs`, `/jobs/{job_id}/cancel` | List/cancel async jobs (`generate`/`render`/`master`/`eval`/`transcribe`/`convert`) | Operator auth |
| `GET` / `PUT` / `POST` / `DELETE` | `/api/studio/mcp/catalog`, `/{server}/config`, `/{server}/credentials`, `/{server}/oauth/*`, `/{server}/test` | Curated MCP catalog & per-MCP vault/OAuth/probe via `McpAuthService` | Studio vault only |
| `POST` / `GET` / `PUT` | `/api/studio/projects/{id}/reindex`, `/assets`, `/assets/{aid}`, `/file`, `/thumbnail`, `/document` | Index, browse, safe stream, and save any sidecar | Canonical path + `base_sha256` |
| `POST` | `/api/studio/projects/{id}/timeline/proxies`, `/render`, `/otio` | Generate `ffmpeg` proxy filmstrips, render master, or export `.otio` | Opt-in `ffmpeg` / `ExecutionWorld` |
| `GET` / `POST` | `/api/studio/projects/{id}/audio/{aid}/waveform`, `/audio/bounce` | Analyze waveform/LUFS/spectrogram or bounce pure-Rust WAV stems | Operator auth |
| `POST` | `/api/studio/projects/{id}/design/tokens/export`, `/design/audit` | Export W3C tokens (Flutter/Tailwind/SwiftUI/Compose/Canvas UI) & WCAG audit | Operator auth |
| `POST` / `GET` | `/api/studio/projects/{id}/ai-dev/arena/run`, `/evals/run`, `/evals/{rid}`, `/traces/{sid}`, `/mcp-lab/probe` | Multi-model Arena, eval suites, trace flamegraph, MCP Lab | Spend cap + Operator auth |
| `POST` | `/api/studio/projects/{id}/atlas/pack`, `/sprites/slice`, `/physics/auto-fit`, `/physics/simulate-step` | Game studio deterministic tooling | Capped limits / `base_sha256` |
| `GET` / `POST` / `PATCH` | `/api/studio/projects/{id}/reviews`, `/reviews/{rid}`, `/comments`, `/send-to-ai`, `/snapshots`, `/snapshots/diff` | Anchored review pins, desktop PNG snapshot uploads (`<= 16 MiB`), diff heatmap, AI handoff | Size-capped + JSON/Origin |
| `POST` | `/api/studio/projects/{id}/codegen/preview`, `/codegen/apply`, `/playtest/start`, `/playtest/stop` | Codegen diff/apply; explicit operator-triggered non-sandboxed preview/playtest | Confirm + `base_sha256` |
| `GET` | `/api/studio/events`, `/api/studio/providers/*`, `/api/studio/sessions/*` | SSE (`Last-Event-ID`), Studio provider vault (`copy-from-agent`), sessions | Studio profile only |

#### SSE Events (`StudioSseEvent`, adjacent serde tagging `tag = "type", content = "data"`)

`ProjectUpdated`, `ProjectLinkUpdated`, `AssetIndexed`, `AssetRemoved`, `AssetValidationUpdated`, `WorkerConfigUpdated`, `McpConfigUpdated`, `JobUpdated`, `EvalRunUpdated`, `RenderJobUpdated`, `ProxyReady`, `ReviewCreated`, `ReviewUpdated`, `SnapshotCreated`, `PhysicsDebugUpdated`, `CodegenCompleted`, `PlaytestOutput`, `PlaytestExited`, `SessionEvent`.

#### Native C-ABI Bridge Extensions (`meerai-desktop/rust/src/lib.rs`)

All functions follow the existing `BridgeBuf` + `guard_bridge` (`catch_unwind`) contract:

- **Timeline & Video:** `meerai_studio_timeline_eval`
- **Audio (`symphonia` / `rustfft` / `ebur128` / `hound` / `cpal`):** `meerai_studio_audio_waveform`, `meerai_studio_audio_mix_bounce`, `meerai_studio_audio_play`, `meerai_studio_audio_stop`
- **Design:** `meerai_studio_design_layout`, `meerai_studio_design_wcag`
- **Game (Spine / Anim / Sprites / Maps / Screens / Diff):** `meerai_studio_spine_parse`, `meerai_studio_spine_pose`, `meerai_studio_spine_apply_op`, `meerai_studio_spine_export`, `meerai_studio_anim_sm_eval`, `meerai_studio_atlas_pack`, `meerai_studio_sprite_slice`, `meerai_studio_map_parse`, `meerai_studio_screen_layout`, `meerai_studio_image_diff`
- **Rapier Physics:** `meerai_studio_physics_auto_fit`, `meerai_studio_physics_world_open`, `meerai_studio_physics_world_step`, `meerai_studio_physics_world_raycast`, `meerai_studio_physics_world_close`
- **3D & Composite Viewport (`wgpu`, Phase 8 RGBA8 double-buffer):** `meerai_studio_scene3d_open`, `meerai_studio_scene3d_render`, `meerai_studio_scene3d_pick`, `meerai_studio_scene3d_close`

### 4.8 Flutter Desktop UI Specification (`meerai-desktop/`)

Follows [`meerai-desktop/DESIGNS.md`](../meerai-desktop/DESIGNS.md) and [design-tokens.md](design-tokens.md) strictly (obsidian hairline depth, `38px` top chrome, `240px` collapsible left rail, `1px` translucent hairlines, cobalt focus rings, semantic dots only, `tooltip` + `Semantics` on every icon control).

- **Shell integration:**
  - Extend `DesktopAppMode` in [`meerai-desktop/lib/config/desktop_config.dart`](../meerai-desktop/lib/config/desktop_config.dart) with `studio('studio', 'Studio')`.
  - Expand `IndexedStack` in [`meerai-desktop/lib/shell/meerai_shell.dart`](../meerai-desktop/lib/shell/meerai_shell.dart) to 3 children (`Agent`, `Hub`, `Studio`) wrapped in `TickerMode`; bind `Cmd+3` (macOS) / `Alt+3` (other platforms).
  - Add `studio*` state/callbacks to [`meerai-desktop/lib/shell/shell_chrome_state.dart`](../meerai-desktop/lib/shell/shell_chrome_state.dart) and `studioProjectId` / `studioAssetId` / `studioTab` entries to [`meerai-desktop/lib/shell/navigation_history.dart`](../meerai-desktop/lib/shell/navigation_history.dart).
  - Add a `STUDIO` group (`Studio Providers`, `Studio MCP Vault`, `Studio Preferences`) to Global Settings `SplitModalShell`.
- **Dynamic Multi-Project Three-Pane Studio Layout:**
  - **Left Rail (`240px`, resizable, collapsible):** Mode switcher with verb-first subtitles (`Agent ▾` — *Code & chat in one workspace* / `Hub ▾` — *Automate teams, schedules & channels* / `Studio ▾` — *Create games, video, audio, design & AI*), **Multi-Project Switcher** with studio badge (`Game`, `Video`, `Audio`, `Design`, `AI Dev`, `Motion`, `3D Stage`, `Story`, `Course`, `Custom`) + **`+ New Project` Template Gallery** (empty state includes one-click cross-link: *"Need recurring background runs? Open Hub."*), shared categories (`Overview & Workers`, `Constitution`, `Review (N)`, `Links`, `Exports`), **Dynamic Module Categories** (adapting strictly to active `modules` — e.g. `ai_dev` displays `Prompt Arena`, `Eval Matrix`, `Agent Flows`, `Traces`, `MCP Lab`; hybrid `game + video` displays both), searchable asset tree, and bottom-pinned `Project Settings`.
  - **Center Multi-Tab Stage:** Transient (italic) vs pinned tabs, **Split Preview**, hosting all active viewports across studios.
  - **Right Contextual Pane (`Cmd+Alt+G` / `Alt+G`):** Tabbed switcher for **Inspector** (properties, budgets, Constitution check, cost estimator, provenance DAG, code refs, undo/redo), **Studio Director AI** (multi-worker chat + `Send Pins` + job cards), **Reviews** (active pins), and **Live Preview / Playtest** (`AppTerminalView` + **Open in Browser** pill).
- **Planned Dart module map:**
  - Core & Shell: `lib/api/studio_api_client.dart`, `lib/features/studio/{studio_mode_view.dart,studio_controller.dart,studio_asset_rail.dart,studio_inspector_pane.dart,studio_mcp_vault_panel.dart,template_gallery_dialog.dart,studio_project_settings_dialog.dart}`
  - Shared Viewports: `viewports/{worker_jobs_view.dart,constitution_view.dart,review_diff_view.dart,code_wiring_view.dart}`
  - AI Dev Viewports: `viewports/{prompt_arena_view.dart,eval_matrix_view.dart,agent_flow_view.dart,agent_trace_view.dart,mcp_lab_view.dart}`
  - Design Viewports: `viewports/{design_canvas_view.dart,design_tokens_view.dart}`
  - Audio & Video/Motion Viewports: `viewports/{audio_daw_view.dart,audio_preview_view.dart,video_nle_view.dart,motion_editor_view.dart}`
  - Game & Extended Viewports: `viewports/{model_3d_viewport.dart,model_2d_viewport.dart,spine_editor_view.dart,spine_timeline_panel.dart,anim_state_machine_view.dart,sprite_workshop_view.dart,gfx_vfx_shader_view.dart,map_editor_view.dart,screen_designer_view.dart,narrative_graph_view.dart,physics_sandbox_view.dart,comic_layout_view.dart,course_studio_view.dart}`

### 4.9 Dependency Inventory & Technical Feasibility Assessment

#### 4.9.1 Complete Dependency Inventory

| Category | Dependency | Consumer Crate / Surface | License (`deny.toml` OK?) | Native / C Footprint & Notes |
| --- | --- | --- | --- | --- |
| **Rust (new)** | `glam`, `gltf`, `tobj`, `ktx2`, `meshopt`, `image`, `guillotiere` | `meerai-studio-core` | `MIT` / `Apache-2.0` (OK) | Pure Rust; `gltf` + `meshopt` decode `EXT_meshopt_compression` (Draco C++ deferred) |
| **Rust (new)** | `resvg`, `taffy`, `parley`, `vello_cpu` | `meerai-studio-core` | `MPL-2.0` / `MIT` / `Apache-2.0` (OK) | Pure Rust SVG, Flexbox/Grid layout, BiDi text shaping, sparse-strip CPU 2D fallback (zero JS) |
| **Rust (new)** | `symphonia`, `hound`, `fundsp`, `midly`, `rustfft`, `ebur128` | `meerai-studio-core` | `MPL-2.0` / `Apache-2.0` / `MIT` (OK) | Pure Rust audio decode, offline WAV bounce, synth/DSP graph, MIDI, FFT spectrogram, ITU-R BS.1770 LUFS |
| **Rust (new)** | `rapier3d`, `rapier2d`, `parry3d`, `parry2d` | `meerai-studio-physics` | `Apache-2.0` (OK) | Pure Rust deterministic physics matching `@dimforge/rapier*-compat` |
| **Rust (new)** | `wgpu` (`glsl` / `naga/glsl-in`), `wgpu-3dgs-core`, `vello`, `pollster`, `bytemuck` | `meerai-studio-render` | `MIT` / `Apache-2.0` / `Zlib` (OK) | Metal / DX12 / Vulkan PBR meshes + 3D Gaussian Splatting (`.spz`/`KHR_gaussian_splatting`) + GPU 2D vectors; opt-in `--features studio-render` on daemon/CLI |
| **Rust (new)** | `notify` (add to root `Cargo.toml`) | `meerai-studio` | `CC0-1.0` (OK) | Cross-platform FS watcher |
| **Rust (new)** | `firewheel`, `firewheel-cpal` | `meerai-desktop/rust` | `MIT` / `Apache-2.0` (OK) | Lock-free real-time audio DAG engine (`CoreAudio` / `WASAPI` / `ALSA`); excluded from daemon/CLI |
| **Rust (existing)** | `serde`, `serde_json`, `serde_yaml`, `thiserror`, `anyhow`, `sha2`, `regex`, `tokio`, `schemars`, `globset`, `ignore`, `git2`, `meerai-macros` | `meerai-studio-core`, `meerai-studio` | Already audited | Reuse workspace versions; `meerai-protocol` stays `ONLY = {"serde"}` |
| **OS / CI / Packaging** | `libasound2-dev` (Linux), `mesa-vulkan-drivers` / `lavapipe` (CI `ubuntu-24.04`) | `.github/workflows/ci.yml`, `release-desktop.yml` | System package | `libasound2-dev` for `firewheel-cpal` on Linux; `lavapipe` for CI `wgpu` tests; audit both root `Cargo.toml` and `meerai-desktop/rust/Cargo.toml` with `cargo deny` |
| **Flutter / Dart** | Existing `pubspec.yaml` stack + C-ABI `dart:ffi`; optional Phase 9 `flutter_wgpu_texture` candidate | `meerai-desktop` | Existing / Permissive | Zero new native plugins required in Phase 1–8; benchmark `flutter_wgpu_texture` (Metal/D3D12/Vulkan DMA-BUF) in Phase 9 |
| **Web / Video Toolchains** | Node.js `>= 20`, `pnpm`, `three >= 0.171` (incl. `GaussianSplatLoader`), `@dimforge/rapier*-compat`, `vite >= 6`, `typescript >= 5.6`, bundled OFL/Apache MSDF atlas; optional **`Motion Canvas`** (`MIT`) / **`Remotion`** | Generated Game & Motion projects | `MIT` / `Apache-2.0` / `OFL-1.1` (Remotion: source-available license check) | Offline MSDF font atlas ships in Game scaffold; Motion Canvas is MIT; Remotion stays opt-in |
| **Optional External Binaries** | `blender`, `gltfpack`, `fbx2gltf`, `ffmpeg`, `ffprobe`, `msdf-atlas-gen` | Opt-in local tools only | User-installed | Never bundled (zero GPL linking) and never auto-invoked; graceful UI notice when absent |

#### 4.9.2 Technical Feasibility & Risk Matrix

| # | Risk / Feasibility Area | Finding | Mitigation |
| --- | --- | --- | --- |
| 1 | **Flutter 3D/2D viewport via `dart:ffi`** | Pure `cdylib` cannot register Flutter `Texture(textureId: ...)` directly. | **Baseline:** double-buffered RGBA8 readback over `dart:ffi` -> `ui.decodeImageFromPixels` + `RawImage`. **Phase 9 fast-path:** benchmark **`flutter_wgpu_texture`** (Metal / D3D12 / Vulkan DMA-BUF zero-copy) instead of writing 3 custom OS plugins. |
| 2 | **Headless `wgpu` in CI & sidecar bloat** | Bundling `wgpu` twice duplicates large GPU binaries; `ubuntu-24.04` runners lack GPUs. | Link `meerai-studio-render` into `meerai-desktop/rust` once and upload PNGs via `POST /snapshots` (`<= 16 MiB`). Keep `--features studio-render` opt-in on daemon/CLI. Install `lavapipe` on CI. |
| 3 | **Live preview / playtest vs `ExecutionWorld`** | Default sandbox (`NetworkPolicy::Deny`) blocks `pnpm dev` from binding `127.0.0.1:5173`. | Run playtest/preview only on explicit operator trigger as a supervised host process or `AppTerminalView` local PTY (non-sandboxed, disclosed). Keep offline converters inside `ExecutionWorld`. |
| 4 | **Clean-room Spine 4.2 solver scope** | Full Spine 4.2 (`Path`, `Physics`, `Clipping`, `LinkedMesh`, FFD) is large. | Stage into **Phase 8a** (FK, 2-bone IK, Transform, meshes/LinkedMesh/FFD, Bezier, AnimSM, lossless round-trip of 8b fields) and **Phase 8b** (live Path, Physics, Clipping). |
| 5 | **Compressed glTF & proprietary 2D formats** | Draco/BasisU C++ bindings and binary `.ase`/`.psd` carry heavy build/edge-case cost. | Support `EXT_meshopt_compression` + `KHR_mesh_quantization` (`meshopt`), `.ktx2` header + uncompressed mips, and `*.aseprite.json` + PNG. Defer Draco/BasisU/binary `.ase`/`.psd`. |
| 6 | **Vision QA with text-only `ToolOutput`** | `ToolOutput` carries `Text | Fail | Stop` only. | Capture tools write PNGs and return IDs/paths as text; dispatcher attaches bounded PNGs (`<= 6`, `<= 2 MiB`, `<= 1024 px`) via `AgentCommand::SubmitPromptWithImages` (`ModelInfo.supports_vision`). |
| 7 | **Async MCP job timeouts & restart durability** | Video/3D/audio jobs can outlast tool timeouts or span restarts; downloads can be oversized. | Support up to `MAX_TIMEOUT_MS = 600_000` with poll-based tracking; recover stale `running` -> `interrupted` on boot; validate downloaded outputs before indexing. |
| 8 | **GPL-Free Video Preview & Rendering** | Linking FFmpeg C libs breaks `deny.toml` permissive license policy and packaging. | Never link FFmpeg. Invoke opt-in user-installed `ffmpeg`/`ffprobe` inside `ExecutionWorld` for cached proxy filmstrips + final renders; composite overlays in `wgpu`; export pure-JSON `.otio`. |
| 9 | **Multi-Studio Prompt & Toolset Scaling** | 30+ specialist roles and 40+ tools would overwhelm `prompt-lint` and context windows. | Keep compact base role constants in `crates/meerai-core/src/prompt.rs`, project overrides in `.meerai/studio/prompts/<role>.md`, wrap `StudioToolset` in `meerai_core::LazyToolset`, and expose **only** tools matching the active project's enabled `modules`. |
| 10 | **Cross-Project Isolation Drift** | Linking two studio projects risks silent mutation or path traversal. | Default strict isolation; `studio_project_links` are explicit opt-in, **read-only**, canonical-path-contained, and `content_sha256`-pinned. |
| 11 | **3D Gaussian Splatting & GPU 2D Vector Rendering on `wgpu`** | Combining PBR meshes, 3DGS splats, and GPU 2D vector compute shaders risks duplicate GPU contexts or missing compute support. | Host PBR meshes, **`wgpu-3dgs-core`** (`.spz` / `KHR_gaussian_splatting`, zero CUDA lock-in), and **`vello`** on **one shared `wgpu` device**, with `vello_cpu` sparse-strip fallback when compute shaders are unavailable. |

## 5. Requirements

| ID | Requirement | Priority | Phase |
| --- | --- | --- | --- |
| `R1` | Add `RuntimeProfile::Studio` (workspace-agnostic like `Hub`) with isolated config, SQLite DB, vault, env scrub (`MEERAI_STUDIO_VAULT_PASSPHRASE`), and CLI `--studio` | INSIST | 1 |
| `R2` | Add SQLite schema v21 (`studio_projects` with `studio_kind`+`modules`, `studio_project_links`, `studio_worker_configs`, `studio_assets`, `studio_generation_jobs` with `job_kind`+`interrupted`, `studio_asset_edges`, `studio_eval_runs`, `studio_snapshots`, `studio_reviews`, `studio_review_comments`, `studio_playtest_runs`) | INSIST | 1 |
| `R3` | Create `meerai-studio-core` & `meerai-studio`, enforce `scripts/check-crate-boundaries.py` (zero `meerai-studio*` in `meerai-tui`), reserve `"studio"` in `meerai-mcp`, ship Template Gallery + `/api/studio/*` + `DesktopAppMode.studio` | INSIST | 1 |
| `R4` | Implement multi-role creative/engineering workers with compact `prompt.rs` constants, `.meerai/studio/prompts/<role>.md` overrides, `MemoryScope::WorkerType`, and Project Constitution (`.meerai/studio/constitution.md`) | NEED | 2 |
| `R5` | Track async jobs (`generate`/`render`/`master`/`eval`/`transcribe`/`convert`) with seed, prompt, cost, provenance lineage, cost estimator, and `interrupted` restart recovery | INSIST | 2 |
| `R6` | Ship expanded curated Studio MCP catalog (local open-weights first: `wan`, `ltx-video`, `trellis`, `hunyuan3d`, `ace-step`, `kokoro`, `chatterbox`, `penpot`; plus cloud/editor presets & `custom`) reusing `McpAuthService` + Editor `ask` gate | INSIST | 2 |
| `R7` | Incremental `notify` asset indexer, provenance DAG, thumbnails, safe streaming (`ServeAuth::None` fail-closed, symlink/sensitive reject, `CSP: default-src 'none'`), and universal preview tab workflow | INSIST | 3 |
| `R8` | Implement shared `studio-core::timeline` and `studio-core::graph` engines plus 2D layered preview and Sprite Workshop (`*.aseprite.json`, slicer, deterministic `guillotiere` atlas packer) | NEED | 3 |
| `R9` | Deliver **AI Developer Studio (`ai_dev`)**: Prompt Arena, **Promptfoo-compatible** `.eval.json` suites (`studio_eval_runs`), **OpenTelemetry GenAI** (`gen_ai.*`) trace flamegraph, **A2A** Agent Card playground, **MCP Stateless Streamable HTTP & MCP Apps** Lab, and typed SDK/CI export | NEED | 4 |
| `R10` | Deliver **Design Studio (`design`)**: GPU-accelerated `.design.json` artboards (**`taffy` + `parley` + `vello`/`vello_cpu`**), **W3C DTCG `2025.10`** `.tokens.json` (OKLCH/Display-P3), **`Penpot`** + `figma` sync, WCAG AA/AAA audit, multi-target UI codegen, and Playwright pixel-diff verification | NEED | 5 |
| `R11` | Deliver cross-platform Game Screen/HUD Designer (`.screen.json`, `taffy`/`parley`, bundled OFL/Apache MSDF font atlas, safe areas, focus order, mock sliders) compiling to `threejs_canvas_ui` with zero HTML/CSS | INSIST | 5 |
| `R12` | Deliver **Audio Generator & DAW Studio (`audio`)**: lock-free **`firewheel` + `firewheel-cpal` + `fundsp`** DSP graph, `symphonia`/`rustfft`/`ebur128`/`hound` offline WAV bounce, local `ace-step`/`kokoro`/`chatterbox` presets, `.daw.json`, `.sfx.json`, optional `.mid`, and transcript-synced cuts | NEED | 6 |
| `R13` | Deliver **Video Generator, NLE & Motion Studio (`video`, `motion`)**: local `wan`/`ltx-video` + cloud video MCPs, `.timeline.json`, opt-in `ffmpeg` proxy/render (zero GPL linking), `wgpu` LUT/caption compositor, **`Motion Canvas` (`MIT`) / `Remotion`** programmatic video, **`dotLottie v2`** state machines, and `.otio` export | NEED | 7 |
| `R14` | Create `meerai-studio-render` (`wgpu` PBR + IBL + GLSL + **`wgpu-3dgs-core`** 3DGS + **`vello`** 2D vector + LUT compositor) linked into `meerai-desktop/rust` (RGBA8 double-buffer baseline; Phase 9 **`flutter_wgpu_texture`** benchmark), desktop snapshot upload (`<= 16 MiB`), and `critic-qa` Vision QA via `SubmitPromptWithImages` | NEED | 8 |
| `R15` | Create `meerai-studio-physics` (`rapier3d`/`rapier2d` auto-colliders, `.physics.json`, collision matrix, hitbox debugger) with 1:1 `@dimforge/rapier*-compat` output | NEED | 8 |
| `R16` | Implement staged clean-room Apache-2.0 Spine 4.2 editor (`8a`/`8b`), `dotLottie v2` / read-only `Rive` preview, Unified AnimSM, GFX/VFX/TSL Lab, 3D/2D Maps + `.spz`/`KHR_gaussian_splatting`, Narrative/Dialogue/Quest Studio, and **Three.js Tier-1 + Tier-2 codegen** + non-sandboxed Vite HMR Playtest | INSIST | 8 |
| `R17` | Support **Spatial 3D (`spatial_3d`)** product staging colorway matrices and camera-path turntable renders | NEED | 8 |
| `R18` | Deliver **Composable Hybrid Workspaces**, explicit read-only **Cross-Project Asset Links (`studio_project_links`)**, and extended blueprints (`comic_story`, `course_docs`, `custom`) | NEED | 9 |
| `R19` | Deliver unified anchored multimodal review pins (11 anchor kinds), Pixel-Diff / Audio A/B / Eval heatmaps, module-filtered `LazyToolset` (`prompt-lint` `<= 160` bytes), and headless `meerai studio` CLI | INSIST | 9 |
| `R20` | Enforce parser bomb limits, `libasound2-dev` Linux packaging, CI `lavapipe` `wgpu` tests, dual-lockfile `cargo deny check licenses`, zero GUI/`wgpu`/`rapier`/`cpal` in `meerai-tui` & default CLI, and full docs parity | INSIST | 9 |

## 6. Phased Plan & Acceptance Criteria

### Phase 1 — Studio Kernel, Profile Isolation (`v21`), Multi-Project Registry & Template Gallery

- **Scope:** Add `RuntimeProfile::Studio` (workspace-agnostic), `MEERAI_STUDIO_VAULT_PASSPHRASE` scrubbing, `meerai-studio-core::kernel` (manifest + blueprint + limits + JSONC stripper), SQLite v21 + `StudioRepo` (additive on `v20.sql`), `meerai-studio` multi-project skeleton, `meerai-engine/src/studio.rs`, `"studio"` in `RESERVED_SERVER_NAMES`, `/api/studio/templates`, `/api/studio/projects`, `/api/studio/providers/*`, `HealthResponse.studio_enabled`, `DaemonRuntimeInfo` Studio fields, CLI `--studio`, crate boundary checks, and `DesktopAppMode.studio` shell + `TemplateGalleryDialog`.
- **Verification:** `make crate-boundaries && cargo test -p meerai-common -p meerai-core -p meerai-mcp -p meerai-store -p meerai-studio-core -p meerai-studio -p meerai-engine -p meerai-daemon && make desktop-test`.

**AC-1 — Strict Studio profile isolation, env scrub, and workspace-agnostic boot**
Given an Agent profile with saved provider keys and sessions, when `boot_studio_runtime` runs, then it boots workspace-agnostic (ignoring launch-dir `.meerai/settings.yml`/hooks), opens `<data_dir>/meerai/studio/meerai.db` (schema v21), reads `<config_dir>/meerai/studio/` with zero Agent keys visible until **Copy keys from Agent vault** is triggered, and `is_sensitive_env_with("MEERAI_STUDIO_VAULT_PASSPHRASE", &[])` returns `true`.
Failure: Missing `MEERAI_STUDIO_DB_PATH` and `data_dir` returns a typed error without falling back to Agent.

**AC-2 — Mode switch, `"studio"` MCP reservation, and mutual Hub ↔ Studio crate isolation**
Given `meerai-desktop` in Agent mode, when the operator presses `Cmd+3` / `Alt+3`, then Studio opens, persists `active_mode: studio`, and starts zero child processes automatically. `scripts/check-crate-boundaries.py` enforces mutual `FORBID` between `meerai-hub` and `meerai-studio*` and forbids `meerai-studio*` in `meerai-tui`.
Failure: An external `.mcp.json` server named `"studio"` is rejected by `meerai-mcp`, or any cross-import between `meerai-hub` and `meerai-studio*` fails `make crate-boundaries`.

**AC-3 — Multi-project creation from Studio Template Gallery**
Given an empty Studio registry, when the operator creates a `game` project, an `ai_dev` project, and a hybrid `game + video + audio` project from `TemplateGalleryDialog`, then all three register independently in `studio_projects` with distinct `studio_kind` / `modules_json` values, and switching projects dynamically updates the Left Rail categories.
Failure: Deleting a project row never deletes workspace source files on disk.

### Phase 2 — Specialist Multi-LLM + MCP Worker Engine, Expanded MCP Vault & Cost Cockpit

- **Scope:** Wire `studio_worker_configs`, `studio_generation_jobs` (with boot-time `running` -> `interrupted` recovery), `.meerai/studio/constitution.md`, compact base role constants in `crates/meerai-core/src/prompt.rs` + `.meerai/studio/prompts/<role>.md` overrides, expanded curated MCP preset catalog reusing `McpAuthService` (`studio_mcp_vault_panel.dart` + `/api/studio/mcp/*`), Generator cost estimator/caps, and Editor `ask` approval gates.
- **Verification:** `make prompt-lint && cargo test -p meerai-studio -p meerai-daemon && make desktop-test`.

**AC-4 — Multi-LLM + MCP worker routing with provenance, cost cap & restart recovery**
Given two specialist roles bound to distinct models and MCPs, when dispatched sequentially, then `studio_generation_jobs` records `job_kind`, model, MCP tool, prompt, seed, cost, and `concept_of` lineage; daemon restart transitions stale `running` jobs to `interrupted`.
Failure: Exceeding `max_cost_usd` stops dispatch before invoking the MCP.

**AC-5 — Expanded MCP catalog reusing `McpAuthService` with Editor approval gate**
Given a fresh Studio profile, when opening the Studio MCP Vault, then all presets from §4.5.3 plus `custom` appear disabled; enabling any server encrypts credentials under `mcp_vault_key(scope, server)` in Studio's DB without leaking to Agent/Hub; and invoking `blender`, `aseprite`, or `playwright` pauses for explicit approval.
Failure: Any byte change in `.meerai/mcp.json` drops SHA-256 trust immediately.

### Phase 3 — Asset Indexer, Provenance DAG, Shared Timeline/Graph Core & 2D/Sprite Workshop

- **Scope:** Incremental `notify` indexer, provenance DAG, thumbnails, safe binary streaming (`ServeAuth::None` fail-closed), transient/pinned tabs + Split Preview, `meerai-studio-core::{timeline,graph}`, 2D layered preview, Sprite Workshop (`*.aseprite.json`, slicer, `guillotiere` atlas packer), and `meerai-client-core` Markdown/lexical code/diff viewer.
- **Verification:** `cargo test -p meerai-studio-core -p meerai-studio -p meerai-daemon && cargo test --manifest-path meerai-desktop/rust/Cargo.toml && make desktop-test`.

**AC-6 — Safe binary streaming blocks path traversal and symlinks**
Given an indexed project at `/proj`, when a client requests `/api/studio/projects/{id}/assets/{aid}/file` for a symlink escaping `/proj` or `.env`, then the daemon returns `403 Forbidden` with `Content-Security-Policy: default-src 'none'`; unauthenticated `ServeAuth::None` fails closed.

**AC-7 — Deterministic atlas packing with anti-bleed extrusion**
Given 12 PNG sprites packed twice with identical settings, then both runs output byte-identical `.atlas` and JSON coordinates with utilization `%`.
Failure: Overflow beyond `max_atlas_pages` returns a typed budget error.

**AC-8 — Universal file preview tab lifecycle and shared Timeline/Graph evaluation**
Given assets across all registered studio modules, single-clicking opens a transient preview tab, double-clicking pins it, Split Preview pairs source beside live preview, and `studio-core::timeline` / `graph` evaluate sample `.timeline.json` and `.agent-flow.json` deterministically.

### Phase 4 — AI Developer Studio (`ai_dev`)

- **Scope:** Prompt Playground & Multi-Model Arena (`.prompt.yaml` via `ProviderCatalog`/`genai`), **Promptfoo-compatible** `.eval.json` regression runner (`studio_eval_runs`, deterministic + LLM-judge + red-team), **OpenTelemetry GenAI** (`gen_ai.*`) Trace & Context Flamegraph (`.otel.json` + `SessionEvent`/`ContextBreakdown`), **A2A** `.well-known/agent.json` Agent Card & `.agent-flow.json`/RAG graph, **MCP Stateless Streamable HTTP & MCP Apps** Lab (`.mcp-spec.json`), and typed TS/Python/Rust SDK/CI codegen.
- **Verification:** `cargo test -p meerai-studio-core ai_dev && cargo test -p meerai-studio -p meerai-daemon && make desktop-test`.

**AC-9 — Side-by-side Multi-Model Prompt Arena**
Given a `.prompt.yaml` with `{{variables}}` and a JSON schema, when run against 3 configured models in `PromptArenaView`, then Studio displays side-by-side outputs, text diffs, schema validity, TTFT, tokens, cache reads, and USD cost without mutating Agent or Hub sessions.
Failure: Exceeding `max_eval_cost_usd` stops remaining model calls and reports partial results.

**AC-10 — Promptfoo-Compatible Eval Matrix, OTel GenAI Trace, A2A Card & MCP Apps Lab**
Given a Promptfoo-compatible `.eval.json` golden suite, a stored session, and an A2A Agent Card, when run via UI or `meerai studio eval`, then `studio_eval_runs` stores results with a regression heatmap vs Git `HEAD`, `AgentTraceView` exports/imports valid `gen_ai.*` OTel traces, `AgentFlowView` validates `.agent-card.json`, and `McpLabView` previews MCP Apps payloads safely while flagging schema/budget overages.

### Phase 5 — Design Studio (`design`) & Cross-Platform Screen/HUD Designer

- **Scope:** GPU-accelerated `.design.json` artboards (`taffy` + `parley` + `vello`/`vello_cpu`), **W3C DTCG `2025.10`** `.tokens.json` (OKLCH/Display-P3/sRGB), **`Penpot`** + `figma` MCP import, WCAG AA/AAA contrast & focus auditor, interactive prototypes, multi-target codegen (`Flutter`, `Tailwind/React`, `SwiftUI`, `Compose`, `threejs_canvas_ui`), Playwright/viewport screenshot pixel-diff verification, and Game `.screen.json` (bundled OFL/Apache MSDF font atlas, zero HTML/CSS).
- **Verification:** `cargo test -p meerai-studio-core design screen && cargo test --manifest-path meerai-desktop/rust/Cargo.toml && make desktop-test`.

**AC-11 — W3C DTCG `2025.10` tokens, `taffy`/`parley` layout, WCAG audit & multi-target codegen**
Given a `.design.json` referencing `.tokens.json` (OKLCH/Display-P3), when laid out via `taffy`/`parley` and exported to Flutter and Tailwind/React, then outputs are idempotent, pass golden snapshot tests, and `studio-audit_design` flags any color pair failing `wcag_target` (`AA` / `AAA`) or touch targets under `44px`.

**AC-12 — Cross-platform Game `.screen.json` with zero HTML/CSS output**
Given linked `.screen.json` screens with `{hp}`/`{gold}` mock bindings, when resized from `1920×1080` to `1280×800`, then safe-area layouts recompute, overflow warnings appear, Flow Graph edges render, and `threejs_canvas_ui` output uses the bundled MSDF atlas with zero HTML, DOM, or CSS.

### Phase 6 — Audio Generator, Foley, Music & Multi-Track DAW Studio (`audio`)

- **Scope:** `meerai-studio-core::audio` (`symphonia`, `rustfft`, `ebur128`, `hound` offline WAV bounce, `fundsp` synth/DSP, `midly` optional MIDI), lock-free **`firewheel` + `firewheel-cpal`** playback inside `meerai-desktop/rust/`, local open-weights **`ace-step`**, **`kokoro`**, and **`chatterbox`** presets, `.daw.json` (`AudioDawView`), `.sfx.json` (`AudioPreviewView`), transcript-synced cuts via `whisper` MCP, and adaptive dynamic music stems.
- **Verification:** `cargo test -p meerai-studio-core audio && cargo test --manifest-path meerai-desktop/rust/Cargo.toml && make desktop-test`.

**AC-13 — Lock-free `firewheel`+`fundsp` DSP playback, LUFS metering & offline WAV bounce**
Given a multi-track `.daw.json` referencing `.wav`/`.ogg`/`.mp3` clips and `fundsp` filter/reverb nodes, when played in `AudioDawView` and bounced to WAV, then `firewheel-cpal` runs lock-free honoring mute/solo/pan/gain automation, `rustfft` and `ebur128` display accurate spectrogram and LUFS, and `hound` produces a valid WAV file **without `ffmpeg` installed**.
Failure: Missing `ffmpeg` shows an opt-in notice for OGG/MP3 transcoding only while keeping WAV bounce and playback fully functional.

**AC-14 — Transcript-synced audio editing and `.sfx.json` spatial cues**
Given an audio clip with `whisper` word timestamps, when a word range is deleted in the transcript editor, then `.daw.json` records a non-destructive ripple cut with crossfade markers and preserves the original source audio file on disk.

### Phase 7 — Video Generator, NLE Timeline & Motion Graphics Studio (`video`, `motion`)

- **Scope:** `meerai-studio-core::video` (`.timeline.json`, `.otio`, `.srt`/`.vtt`/`.ass`, `.motion.json`), local open-weights **`wan`** / **`ltx-video`** + cloud video MCPs (`veo`/`runway`/`kling`/`luma`), opt-in `ffmpeg`/`ffprobe` proxy & render pipelines inside `ExecutionWorld`, `wgpu` color LUT/caption/overlay preview compositor, **`Motion Canvas` (`MIT`) / `Remotion`** programmatic video targets, **`dotLottie v2`** state machines, smart aspect-ratio reframing, `VideoNleView`, and `MotionEditorView`.
- **Verification:** `cargo test -p meerai-studio-core video && cargo test -p meerai-studio && make desktop-test`.

**AC-15 — Non-destructive Video NLE timeline, proxy caching & `.otio` interchange**
Given a `.timeline.json` with 2 video clips, transitions, LUT, and `.srt` captions, when exported to `.otio` and re-parsed, then track order, trims, transitions, and markers round-trip cleanly; with opt-in `ffmpeg` installed, proxy filmstrips cache under `<data_dir>/meerai/studio/proxies/` and render `MP4` cleanly.
Failure: Missing `ffmpeg` shows an explicit opt-in notice while keeping `.timeline.json`, `.srt`, and `.otio` editing functional.

**AC-16 — Programmatic Motion Canvas / `.motion.json`, `dotLottie v2` & multi-aspect preview**
Given a `.motion.json` / `Motion Canvas` demo sequence and a `.lottie` v2 state machine, when switching preview from `16:9` to `9:16`, then keyframed camera/caption bounds adapt cleanly, `dotLottie v2` state transitions execute, and clipped safe-area elements are flagged before rendering.

### Phase 8 — 3D Stage (`wgpu` + 3DGS), Physics (`rapier`), Spine 4.2 (`8a`/`8b`), Narrative & Game / Spatial 3D Studio

- **Scope:** `crates/meerai-studio-render` (RGBA8 double-buffer `RawImage` baseline + **`wgpu-3dgs-core`** + **`vello`**), `crates/meerai-studio-physics`, open-weights **`trellis`** (`TRELLIS.2`) & **`hunyuan3d`** (`Hunyuan3D-2.1`) 3D pipelines, staged clean-room Spine 4.2 (**8a** core + lossless 8b preservation; **8b** live `Path`/`Physics`/`Clipping`), AnimSM, GFX/VFX/TSL, 3D/2D Maps, Narrative/Dialogue/Quest, `spatial_3d` colorway/camera-path staging, **Three.js Tier-1 + Tier-2 codegen** (`9` typed TS modules incl. native `GaussianSplatLoader`), and non-sandboxed explicit-trigger Vite HMR Playtest.
- **Verification:** `cargo test -p meerai-studio-render -p meerai-studio-physics -p meerai-studio-core game && cargo test --manifest-path meerai-desktop/rust/Cargo.toml && make desktop-test`.

**AC-17 — Interactive 3D mesh + Gaussian Splatting (`.spz` / `KHR_gaussian_splatting`) & snapshot upload**
Given an animated `.glb` or `.spz` / `KHR_gaussian_splatting` scene, when opened in `Model3DViewport`, then `wgpu` + `wgpu-3dgs-core` renders over the RGBA8 double-buffer pipeline, plays clips, toggles debug overlays/colorway variants, picks mesh nodes, and uploads deterministic 6-angle turntable PNGs (`<= 16 MiB`) into `studio_snapshots` even without daemon `--features studio-render`.

**AC-18 — Automated `critic-qa` Vision QA via `SubmitPromptWithImages`**
Given a turntable or design-diff snapshot batch, when routed to `critic-qa` (`ModelInfo.supports_vision == true`), then bounded PNGs (`<= 6`, `<= 2 MiB`, `<= 1024 px`) attach via `AgentCommand::SubmitPromptWithImages` and create anchored `studio_reviews` pins without mutating source files.

**AC-19 — Clean-room Spine 4.2 pose accuracy (8a/8b) & license notice**
Given a Spine 4.2 JSON skeleton with 2-bone IK, weighted mesh, Bezier curves, and `Path`/`Physics`/`Clipping` blocks, then 8a matches FK/IK/Transform within `1e-3`, undo restores prior keyframes, 8b blocks round-trip losslessly, 8b live sim matches reference poses, and zero Esoteric Software runtime code exists.

**AC-20 — Unified AnimSM, GFX/VFX/TSL & Map round-trips**
Given `.anim-sm.json`, `.anim-events.json`, `.vfx.json`/`*.tsl.ts`/`.wgsl`, and `.map3d.json`/`.tmj`, edits validate atomically with `base_sha256` locking and flag broken clip/SFX/VFX/asset refs without crashing preview panes.

**AC-21 — Narrative walkthrough & deterministic Rapier physics**
Given `storyteller` `.story.json`/`.dialogue.json`/`strings.en.json`, `NarrativeGraphView` simulates choices and catches dead-ends/missing locales; given `.physics.json`, `studio-simulate_physics` produces byte-identical 120-tick resting poses matching `@dimforge/rapier*-compat`.

**AC-22 — Idempotent Three.js codegen & non-sandboxed Playtest**
Given a Three.js game project (`Node >= 20`, `three >= 0.171`, `vite >= 6`, `typescript >= 5.6`), **Generate Bindings** produces 9 idempotent `GENERATED BY MEERAI STUDIO — DO NOT EDIT` TS modules; Playtest launches only on explicit operator click via `AppTerminalView` PTY / supervised host process (disclosed as non-sandboxed).

### Phase 9 — Cross-Studio Composition, Extended Blueprints, Unified Review, Hardening & Packaging

- **Scope:** Read-only `studio_project_links`, extended blueprints (`comic_story`, `course_docs`, `custom` mashups), unified review pins across all 11 anchor kinds + Pixel-Diff Heatmap, module-filtered `LazyToolset`, headless `meerai studio` CLI, bomb-resistance tests, CI `lavapipe` + dual-lockfile `cargo deny` ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)), Linux `libasound2-dev` ([`.github/workflows/release-desktop.yml`](../.github/workflows/release-desktop.yml)), benchmark **`flutter_wgpu_texture`** (Metal/D3D12/Vulkan DMA-BUF) vs RGBA8 double-buffer readback, E2E tests, and owning docs parity.
- **Verification:** `make verify && make desktop-test && cargo deny check licenses && cargo deny --manifest-path meerai-desktop/rust/Cargo.toml check licenses`.

**AC-23 — Cross-project read-only asset links & extended blueprints**
Given a `video` trailer project linked read-only to a `game` project (`studio_project_links`), then the trailer reads pinned `content_sha256` assets without mutating the source project; `comic_story` and `course_docs` templates scaffold, preview, and validate cleanly.

**AC-24 — Unified multimodal review, module-filtered `LazyToolset` & `prompt-lint`**
Given Working Tree vs Git `HEAD` snapshots/evals, Heatmap mode returns changed-pixel `%` + bounding boxes and dispatches via `Send to Studio AI`; `StudioToolset` is wrapped in `meerai_core::LazyToolset` exposing only active `modules`, with every description `<= 160` bytes and base prompts in `crates/meerai-core/src/prompt.rs`.

**AC-25 — Malicious asset and MCP bomb resistance**
Given decompression-bomb PNGs, 1,000-level nested Spine/map/timeline/eval JSONs, corrupt glTF/audio headers, and 50,000-bone skeletons, then every parser fails closed with a typed error under configured caps without panicking or OOMing.

**AC-26 — Clean CI boundaries, dual-lockfile audit & cross-platform packaging**
Given release builds on macOS, Linux, and Windows, then `meerai-cli --no-default-features` compiles without `wgpu`/`rapier`/`cpal`, `meerai-hub` and `meerai-studio*` satisfy mutual `FORBID` rules, `meerai-tui` has zero `meerai-studio*` dependencies, CI passes `wgpu` tests on `lavapipe`, both `Cargo.lock` files pass `cargo deny check licenses`, Linux bundles with `libasound2-dev`, and `meerai-desktop` loads the C-ABI library cleanly.

## 7. Impact Analysis

| Area | Impact |
| --- | --- |
| **Tenancy / authorization** | Single-operator only (`architecture.md` §3.1). `/api/studio/*` reuses `ServeAuth` / Bearer / Cloudflare Access / `Origin` / `Host` / CORS gates. |
| **Offline / local-first** | Project management, Prompt/Eval storage, Design canvas/tokens, Audio decode/bounce (`hound`/`cpal`), Timeline/`.otio`, 3D/2D/Spine/Sprite/Map/Screen/Physics editing, diffing, codegen, and local Vite preview run 100% offline. Network is used only for configured LLM providers or cloud MCPs. |
| **Data lifecycle** | Source assets and sidecars stay in Git. Derived SQLite rows cascade-delete on `DELETE /api/studio/projects/{id}` without touching disk files. Proxy, thumbnail, and snapshot caches support bounded cleanup. |
| **Contracts** | Additive only: `/api/studio/*`, `StudioSseEvent`, SQLite v21, C-ABI `meerai_studio_*`, `"studio"` in `RESERVED_SERVER_NAMES`, `HealthResponse.studio_enabled`, and `DesktopAppMode.studio`. Agent and Hub remain unchanged. |
| **Surfaces** | `meerai-desktop` (Studio mode), `meerai-daemon`, `meerai-cli` (`--studio`, `meerai studio`), `meerai-mcp`, CI workflows, docs. `meerai-tui` stays untouched. |
| **Observability** | Structured tracing for index time, job kind/latency/cost, eval scores, proxy/render duration, physics step time, codegen diff counts, and playtest exit codes — zero secret or raw asset logging. |
| **Rollout** | Additive across Phases 1–9; `desktop.yml` `active_mode` still defaults to `agent`. |

## 8. Security Posture, Trust Boundaries & Non-Goals

### 8.1 Security Posture & Threat Model Additions

- **Untrusted manifests, scripts & MCPs:** `.meerai/studio.jsonc` never auto-executes previews, renders, or converters. Interactive Vite playtest/preview runs only on explicit operator trigger as a supervised host process or `AppTerminalView` local PTY (`meerai-desktop/rust/src/pty.rs`), which inherits user OS policy and is explicitly **not** a sandbox (matching `AGENTS.md` and [threat-model.md](threat-model.md) §2.13). Offline local converters (`gltfpack`, `ffmpeg`, `ffprobe`) stay inside `ExecutionWorld` (`NetworkPolicy::Deny`). Generator MCPs enforce cost caps and output validation before indexing; Editor MCPs (`blender`, `aseprite`, `playwright`) default to `ask`. Per-MCP secrets stay encrypted in Studio's `vault_secrets` (`kind = 'mcp'`) via `McpAuthService`. `MEERAI_STUDIO_VAULT_PASSPHRASE` is scrubbed in `redact.rs`, `llama_server.rs`, and `hf_download.rs`. `"studio"` is reserved in `RESERVED_SERVER_NAMES`.
- **Cross-project links:** Explicit opt-in only, strictly read-only, canonical-path-contained, and `content_sha256`-pinned.
- **Parser hardening:** Explicit resource limits in `meerai-studio-core::kernel::limits` cover bytes, pixel dimensions, triangles, bones, JSON depth, keyframes, duration, video/audio length, and physics bodies. Static SVG rasterization only — zero JS execution.
- **Licensing:** Zero GPL linking (opt-in external `ffmpeg` only); zero Esoteric Software Spine Runtime code; clean-room notices in Spine Inspector.

### 8.2 Non-Goals

- Not a full replacement for DaVinci Resolve, Premiere Pro, Pro Tools, Ableton, Figma, Blender, Maya, or ZBrush — Studio orchestrates, edits declaratively, previews, diffs, and interoperates cleanly via Git, `.otio`, `.tokens.json`, glTF, and MCPs.
- Not bundling or statically linking GPL/LGPL FFmpeg, proprietary FBX SDKs, or official Esoteric Software Spine Runtimes.
- Not emitting HTML/CSS DOM overlays inside `threejs_canvas_ui` game HUD exports (Design Studio `.design.json` supports general UI frameworks separately).
- Not multi-user cloud collaboration, hosted binary storage, or hosted SaaS eval infrastructure.
- Not adding `wgpu`, `rapier`, `cpal`, GUI, or Dart dependencies into `meerai-tui` or default `meerai-cli` builds.

## 9. Open Questions

| # | Question | What settles it | Owner |
| --- | --- | --- | --- |
| 1 | Does Phase 8 RGBA8 double-buffered readback over `dart:ffi` meet 4K HiDPI viewport frame-time budgets across Game, 3DGS, Video LUT, and Design `vello` canvases, or should Phase 9 adopt **`flutter_wgpu_texture`** (Metal / D3D12 / Vulkan DMA-BUF zero-copy sharing)? | Benchmark RGBA8 readback vs `flutter_wgpu_texture` on macOS, Windows, and Linux in Phase 8–9 | Desktop / Graphics |
| 2 | Should `.fbx` rely solely on opt-in `fbx2gltf` / Blender conversion hooks, or stay deferred until glTF 2.0 workflows stabilize? | Survey real Game & `spatial_3d` asset sources in Phase 8 | Engineering |
| 3 | Should Studio ship a signed community blueprint registry for sharing `.meerai/studio/blueprint.jsonc` templates across teams? | Gather feedback after Phase 9 custom blueprints ship | Product / Engineering |
| 4 | Should Studio add optional `.meerai/reviews/*.json` export so teams can commit anchored multimodal review pins in Git PRs? | Gather feedback during Phase 9 dogfooding | Product / Engineering |
