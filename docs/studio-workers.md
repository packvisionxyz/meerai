# Studio Workers, Models & Optional MCP Guide

Reference guide for all 58 built-in Studio worker roles across every module (plus pack-provided specialist roles for `home_design` and `interior_design`). No external MCP service or media provider is required by default — workers can build Three.js, SVG, Canvas, WGSL/TSL shaders, audio DSP scripts, UI code, and tests directly with code and shell tools. Attach optional MCP services or generative models when you want AI-generated media or external DCC control.

Related: [studio.md](studio.md) · [threat-model.md](threat-model.md)

## 1. Model Tiers

Assign default `provider/model` pairs per tier in **Project Settings → Models & Routing** (or override per worker in **Project Settings → Workers → Configure**).

| Tier | Purpose | Recommended Cloud Models | Recommended Local Models (`llama.cpp`) |
| --- | --- | --- | --- |
| `director` | Planning, architecture, CR DAG decomposition, multimodal vision | Claude Opus / Sonnet, GPT-5, Gemini 2.5 Pro | Qwen 2.5 / 3 32B+, DeepSeek R1/V3 |
| `builder` | Coding, Three.js/TypeScript, physics, shaders, DSP scripts | Claude Sonnet, GPT-5, Gemini 2.5 Pro | Qwen Coder 32B, DeepSeek Coder |
| `critic` | Strict QA review, vision checks, WCAG, red-team security | Claude Opus / Sonnet, GPT-5, Gemini 2.5 Pro | Qwen 2.5 VL / 32B+ |
| `fast` | Rapid drafting, scripts, storyboards, boilerplate iteration | Gemini 2.5 Flash, GPT-5 mini, Claude Haiku | Qwen 2.5 / 3 7B–14B |

## 2. Per-Worker Recommendations

All roles default to `approval_mode = "auto"` inside the project directory. `readonly` roles cannot mutate project files: they get no `code-write_file`, `code-edit_file`, `code-shell`, or custom tools, and read-only memory. They keep the operator's `approval_mode`, so reviewers (`critic-qa`, `code-reviewer`, `drc-reviewer`, `signoff-reviewer`) can run `studio_verify_change_request` and `studio_submit_cr_review` even with no MCP server allowlisted. Only an explicit `plan` approval mode makes a readonly role fully passive. Worker spend caps (`max_cost_usd`) count all jobs of a role in the project, so a reviewer with a low cap stops reviewing once the cap is used (`attentionReason = budget_exceeded`); raise the cap in **Project Settings → Workers → Configure**.

### Shared

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `director` | `full` | `director` (planning, DAG, vision) | None required (`context7` optional) | Built-in `studio_*` planning, delegation, and `studio_migrate_project` tools (runs a read-only preliminary migration check once per session and auto-migrates pending upgrades) |
| `product-manager` | `full` | `director` (planning, specs, feasibility) | None required | Built-in Board tools (`studio_list_board`, `studio_create_milestone`, `studio_update_milestone`, `studio_plan_change_request`, `studio_update_change_request`, `studio_assess_change_request`), `studio_browser_probe` (`static_dir` / `url`), and review-pin tools (`studio_list_reviews`, `studio_comment_review`, `studio_update_review`). Runs feasibility & requirement checks against `CONSTITUTION.md`, `AGENTS.md`, and live project capabilities, isolating tickets with missing requirements in `blocked` status until the operator resolves them. |
| `critic-qa` | `readonly` | `critic` (multimodal vision, strict QA) | `playwright` (browser visual checks) | `studio_browser_probe` (native CDP), `studio_inspect_video`, `studio_inspect_3d`, `studio_validate_shader`, `studio_list_snapshots`, `studio_create_review`, `studio_comment_review`, `studio_update_review`, code/test inspection |

### Game (`game`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `storyteller` | `creative` | `fast` or `director` (narrative arcs) | None required | Dialogue/quest JSON graphs in `assets/narrative/` |
| `artist-2d` | `creative` | `builder` (vision + SVG/Canvas) | `image-gen` (GPT Image / Imagen / Flux), `comfyui` (open-weights SDXL/Flux), `pixellab` (pixel art), `aseprite` (editor) | SVG, Canvas/Node generators, `studio_pack_atlas` |
| `artist-3d` | `creative` | `builder` (spatial math, Three.js) | `trellis` (TRELLIS.2), `hunyuan3d` (Hunyuan3D-2.1), `tripo3d`, `meshy`, `rodin`, `blender` (editor) | Three.js `BufferGeometry`, Node `GLTFExporter` `.glb`, `studio_capture_turntable` |
| `tech-artist-3d` | `creative` | `builder` (geometry, UVs, LODs) | `blender` (editor, optional) | `studio_inspect_3d`, GLTF/Three.js optimization scripts |
| `animator` | `creative` | `builder` (kinematics, state machines) | `blender` (editor, optional) | Procedural Three.js animation, Spine JSON, `.animsm.json` |
| `gfx-vfx` | `creative` | `builder` (shader math) | `comfyui` (noise/LUT textures) | WGSL/GLSL shaders, Three.js TSL (`*.tsl.ts`), `.vfx.json`, `studio_validate_shader` |
| `audio-designer` | `creative` | `builder` or `fast` | `kokoro` (Kokoro-82M TTS), `elevenlabs` (SFX/voice), `stable-audio` | Node/Python WAV synthesis, offline DSP |
| `level-designer` | `creative` | `builder` (spatial layout, pacing) | None required | `.map2d.json`, `.tmj`, `.ldtk`, `.map3d.json` generators |
| `ui-designer` | `creative` | `builder` (layout, MSDF Canvas UI) | `image-gen` (UI artwork/icons) | Zero-HTML Canvas UI `.screen.json`, SVG icons |
| `physics-engineer` | `full` | `builder` (deterministic math) | None required | Rapier 2D/3D `.physics.json` & TypeScript rigs |
| `gameplay-coder` | `full` | `builder` (TypeScript, Three.js) | `context7` (up-to-date Three.js/Rapier docs) | `src/`, `studio_apply_codegen`, automated tests |

### Video & Motion (`video`, `motion`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `screenwriter` | `creative` | `fast` or `director` (scripts, beats) | None required | Markdown scripts, shot lists, narration sheets |
| `storyboard-artist` | `creative` | `builder` (vision + framing) | `image-gen`, `comfyui` | SVG storyboard frames and beat layouts |
| `video-director` | `creative` | `director` (shot continuity, vision) | `wan` (Wan 2.2/3.0), `ltx-video` (LTX-2.3/2.5), `veo` (Google Veo), `runway`, `kling`, `luma` | Motion Canvas / Remotion programmatic scenes |
| `video-editor` | `creative` | `builder` (timeline cuts, captions) | `whisper` (Whisper STT) | `.otio` timelines, `.srt`/`.vtt` subtitles, FFmpeg CLI plan |
| `motion-designer` | `creative` | `builder` (animation curves, code) | `image-gen` (graphic plates) | Motion Canvas (MIT), dotLottie v2 state machines |
| `colorist` | `creative` | `critic` (vision, exposure/grading) | None required | `.cube` LUTs, GLSL/WGSL grading shaders |

### Audio & Voice (`audio`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `composer` | `creative` | `builder` or `fast` | `ace-step` (ACE-Step 1.5), `stable-audio`, `suno` | MIDI/ABC notation, WebAudio/Python synth stems |
| `foley-artist` | `creative` | `fast` or `builder` | `elevenlabs` (SFX), `stable-audio` | Procedural WAV noise/envelope synthesis |
| `voice-director` | `creative` | `fast` or `director` | `kokoro` (Kokoro-82M), `chatterbox`, `elevenlabs`, `cartesia` | Timed script cues, optional `studio_generate_media(modality: "tts")` |
| `mixing-engineer` | `creative` | `builder` (DSP, LUFS math) | None required | Offline WAV bounce, EQ/compressor DSP, LUFS analysis |
| `podcast-editor` | `creative` | `fast` or `builder` | `whisper` (Whisper STT) | Non-destructive transcript ripple-cut JSON |

### Design (`design`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `brand-strategist` | `creative` | `director` (brand positioning) | None required | W3C DTCG 2025.10 tokens, brand guidelines |
| `ui-ux-designer` | `creative` | `builder` (vision, layout systems) | `penpot` (open-source read/sync), `figma` (read/sync) | Artboard JSON, responsive wireframes |
| `illustrator` | `creative` | `builder` (vision, vector art) | `image-gen`, `comfyui` | Procedural SVG illustrations and style frames |
| `icon-smith` | `creative` | `builder` (crisp vector paths) | `image-gen` | Hand-authored clean SVG icon families |
| `accessibility-auditor` | `readonly` | `critic` (WCAG AA/AAA, vision) | `playwright` (live DOM/contrast checks) | `studio_browser_probe` (DOM/touch targets), static contrast, focus order, and touch-target audits |
| `design-coder` | `full` | `builder` (Flutter, React, SwiftUI, Compose) | `playwright` (visual verification) | Multi-target token & component codegen |

### Dev (`dev`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `dev` | `full` | `builder` (fullstack coding, tests) | `context7`, `playwright` | Direct code, shell, and test runner |
| `api-architect` | `full` | `director` (architecture, schemas) | `context7` | OpenAPI/JSON schemas, DB migrations, architecture specs |
| `frontend-engineer` | `full` | `builder` (UI, TypeScript/Flutter) | `context7`, `playwright` | Web/app UI, design tokens, `studio_browser_probe` E2E checks |
| `backend-engineer` | `full` | `builder` (APIs, DB, auth) | `context7` | HTTP/RPC APIs, persistence, RBAC, integration tests |
| `devops-release` | `full` | `builder` (CI/CD, containers) | `context7` | Docker, CI workflows, health checks, release scripts |
| `prompt-architect` | `creative` | `director` or `builder` | `context7` | Prompt templates, JSON schemas, Arena runs |
| `eval-engineer` | `full` | `builder` (datasets, assertions) | `context7` | Golden eval suites, regression matrices |
| `workflow-builder` | `full` | `builder` (graphs, A2A) | `context7` | Agent graph JSON and A2A agent cards |
| `mcp-engineer` | `full` | `builder` (protocols, auth) | `context7` | `.meerai/mcp.json`, schema probes, docs |
| `red-teamer` | `readonly` | `critic` (security reasoning) | None required | App, API, prompt injection, leak, and boundary audits |

### Extended (`spatial_3d`, `comic_story`, `course_docs`)

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `product-stager` | `creative` | `builder` (lighting, Three.js PBR) | `blender` (editor, optional), `trellis`, `meshy` | Three.js lighting rigs, colorways, turntables, `studio_capture_turntable` |
| `comic-letterer` | `creative` | `builder` (vision, panel layout) | `image-gen`, `comfyui` | SVG panel layouts, gutters, speech balloons |
| `curriculum-designer` | `creative` | `director` or `fast` | `kokoro`, `elevenlabs` | Markdown lessons, quizzes, interactive slide decks |

### Architecture & Civil Engineering (`architecture`, `civil`)

All AEC calculations, code checks, and schedules are preliminary drafts requiring licensed architect or Professional Engineer (PE) review before construction.

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `architect` | `creative` | `director` (spatial concept, specs) | `bonsai` (editor), `freecad` (editor), `speckle` | Parametric `.ifc` / `.dxf` / `.glb` scripts, `studio_inspect_ifc`, `studio_inspect_dxf` |
| `bim-coordinator` | `full` | `builder` (IFC4 hierarchy, layers) | `bonsai` (editor), `speckle` | `studio_inspect_ifc`, `studio_inspect_dxf`, layer & unit checks |
| `structural-engineer` | `full` | `builder` (load paths, member sizing) | `freecad` (editor), `speckle` | Preliminary `.calc.json` sheets, `studio_evaluate_calc_sheet` |
| `civil-site-engineer` | `full` | `builder` (grading, GIS, drainage) | `qgis` (editor), `freecad` (editor) | `.geojson` site parcels/alignments, `studio_inspect_geojson`, `studio_inspect_dxf` |
| `quantity-surveyor` | `creative` | `builder` (costing, takeoffs) | `speckle` | `.boq.json` schedules, `studio_evaluate_boq` (available in `architecture` and `civil`) |
| `code-reviewer` | `readonly` | `critic` (units, datums, code audit) | None required | Read-only AEC inspectors and PE review flags (available in `architecture` and `civil`) |

### Home & Interior Design Packs (`home_design`, `interior_design`)

Pack-scoped custom roles scaffolded into `studio/roles/` and `studio/prompts/` when creating a project from `home_design` or `interior_design`:

- `home_design`: `residential-architect`, `space-planner`
- `interior_design`: `interior-designer`, `lighting-designer`, `ffe-specifier`

### Multi-Repository Isolation & `repo_scope`

When a ticket targets a mounted repository (`repo_alias`), Studio isolates the worker session to that repository:

- `cwd` and `ReadWrite` root are set to the target repository (or its Git worktree); declared `depends_on` repositories are mounted `Read`; unrelated repositories are omitted.
- Native workers load the target repository's own `AGENTS.md` (and subtree `AGENTS.md`) via `cwd`, and ACP workers inject only that repository's screened `AGENTS.md` via `resolve_acp_role_prompt_for_repo`.
- `verify_commands` run from the target repository's `studio.jsonc` entry (never falling back to incompatible primary commands on secondary repos).
- Custom roles under `studio/roles/<role_id>.yml` may set optional `repo_scope: [<alias>, ...]` to restrict writable repository access to specific mounted aliases (declared upstream `depends_on` repos remain read-only).
- Concurrency (`MAX_PARALLEL_CRS`), `owned_paths` conflict checks, `In Review` queue serialization, checkpoints, worktrees, and Git commits are scoped per repository, while cross-repo `depends_on` links block integration tickets until prerequisite tickets in other repositories reach `applied`.
- Workers and planners can inspect mounted repositories, dependency edges, and active upstream impact warnings with `studio_list_repos`.

### Electronics & PCB (`eda`)

All EDA schematics, PCB layouts, Gerbers, and netlists are preliminary drafts requiring full ERC, DRC, DFM, and qualified electrical engineer review before fabrication.

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `schematic-engineer` | `creative` | `builder` (netlists, power rails) | `kicad` (editor), `ngspice` | `.kicad_sch` / `.cir` generators, `studio_inspect_schematic`, `studio_inspect_spice` |
| `pcb-layout-engineer` | `full` | `builder` (stackups, routing, DFM) | `kicad` (editor), `freerouting` | `.kicad_pcb` / `.gbr` generators, `studio_inspect_pcb`, `studio_inspect_gerber` |
| `signal-integrity-engineer` | `full` | `builder` (impedance, diff pairs) | `ngspice` | SPICE netlists, decoupling and return-path checks |
| `drc-reviewer` | `readonly` | `critic` (DFM floors, net parity) | None required | Read-only EDA inspectors and EE review flags |

### IC, ASIC & FPGA (`hdl`)

All RTL, SDC, and physical layouts are preliminary drafts requiring simulation, formal verification, STA, DRC, and LVS signoff before tapeout or deployment.

| Role ID | Profile | LLM Tier & Strengths | Optional MCP Services / Generative Models | Procedural / No-MCP Fallback |
| --- | --- | --- | --- | --- |
| `rtl-architect` | `full` | `director` (SV architecture, CDC) | `verilator`, `yosys` | Synthesizable `.sv`/`.v`, `studio_inspect_rtl` |
| `verification-engineer` | `full` | `builder` (testbenches, assertions) | `verilator` | Self-checking testbenches, `.vcd` waveforms, `studio_inspect_vcd` |
| `physical-design-engineer` | `full` | `builder` (SDC, floorplanning) | `openlane`, `klayout` (editor), `yosys` | `.sdc` constraints, `.def`/`.lef` floorplans, `studio_inspect_sdc`, `studio_inspect_ic_layout` |
| `signoff-reviewer` | `readonly` | `critic` (lint, CDC, STA signoff) | None required | Read-only HDL inspectors and tapeout signoff flags |

## 3. Built-In MCP Catalog IDs

The 41 preset IDs in Studio's MCP Vault (`crates/meerai-studio-core/src/kernel/mcp_catalog.rs`):

- **2D & Design:** `comfyui`, `image-gen`, `pixellab`, `aseprite` (editor), `penpot`, `figma`, `opengame-gui` (read/sync)
- **3D & Spatial:** `trellis`, `hunyuan3d`, `tripo3d`, `meshy`, `rodin`, `blender` (editor)
- **Architecture & Civil:** `freecad` (editor), `bonsai` (editor), `qgis` (editor), `speckle` (read/sync)
- **EDA, PCB & IC:** `kicad` (editor), `ngspice`, `freerouting`, `verilator`, `yosys`, `openlane`, `klayout` (editor)
- **Video & STT:** `wan`, `ltx-video`, `veo`, `runway`, `kling`, `luma`, `whisper`
- **Audio & Voice:** `ace-step`, `kokoro`, `chatterbox`, `elevenlabs`, `stable-audio`, `suno`, `cartesia`
- **Dev & Web:** `playwright` (editor), `context7`
- **Other:** `custom` (any stdio or HTTP MCP server)

All presets start disabled (`default_enabled = false`). Editor MCPs (`blender`, `aseprite`, `playwright`, `freecad`, `bonsai`, `qgis`, `kicad`, `klayout`) require explicit approval when a worker uses `approval_mode = "ask"`.

## 4. How to Modify Workers, Models & MCPs

### A. Change Models, ACP Backend & Role-Tier Defaults
1. Open **Project Settings → Models & Routing** to set default `provider/model` pairs for `director`, `builder`, `critic`, and `fast`.
2. Open **Project Settings → Workers → Configure** on any role to override its `provider`, `model`, `effort`, `acpPreset` (optional external ACP backend: `agy`, `claude`, or `codex`), `tool_profile` (`full` / `creative` / `readonly`), `approval_mode` (`auto` / `ask` / `plan`), `mcp_servers`, and `max_cost_usd`.
3. `acpPreset` is operator-owned in local SQLite (`studio_worker_configs.acp_preset`, schema v24) and is never read from repository files (`studio.jsonc` or `studio/roles/*.md`). `director`, `readonly` roles, `plan` approval mode, and automated `review` subtasks cannot use ACP because external ACP agents enforce their own policy and cannot be made read-only.
4. On fresh ACP worker jobs and direct-worker chat threads, Studio prepends the resolved role and project instructions to the first task prompt because `AcpWorker` ignores `ApplyAgent`. In `auto` approval mode, ACP permission requests whose preview `path:` lines resolve inside the project/worktree root are auto-approved (matching `acp-run`); out-of-root and `ask`-mode requests are forwarded to the operator UI. Compaction is rejected on ACP threads, and resuming a job or thread recreates the session if the backend or ACP preset changed. Studio native sessions do not implicitly mount `acp-run`.
5. When the external ACP agent reports its default or active model via `configOptions` (`category: "model"` or `id: "model"`), Studio displays it in direct-worker chat and logs it in background job output.

### B. Connect & Assign MCP Servers
1. Open **Project Settings → MCPs & Tools → Open MCP Vault** (Global or Project scope), or edit `.meerai/mcp.json` in the project root.
2. Enable and authenticate the desired preset (for example `image-gen`, `trellis`, `kokoro`, or `blender`).
3. Open **Project Settings → Workers → Configure** and check the MCP server IDs to allow for that worker. Non-allowlisted MCPs remain denied.

### C. Customize Role Instructions
Create or edit `studio/prompts/<role_id>.md` (for example `studio/prompts/artist-3d.md`). Studio appends this file to the role prompt automatically.

### D. Add Custom Roles
Create `studio/roles/<role_id>.yml` with metadata only (custom role IDs cannot override built-in roles):

```yaml
role_id: shader-specialist
label: Shader Specialist
discipline_group: Game
summary: Authors WGSL and Three.js TSL node shaders.
tool_profile: creative
approval_mode: auto
mcp_servers: []
max_cost_usd: 2.5
```

Put the role instructions in `studio/prompts/<role_id>.md`. Studio appends that file for both built-in and custom roles.

### E. Adjust Budgets & Approval Mode
- Set per-worker caps in **Project Settings → Workers → Configure → Max Cost (USD)**.
- Set project ceiling (`project_max_cost_usd`) in **Project Settings → Governance / Budgets**.
- Change `approval_mode` from `auto` to `ask` or `plan` on any worker when stricter gating is needed.
- Keep reviewer roles on `auto`: with `ask`, every verdict and verify call waits for an operator approval.

### F. Optional Media Provider Endpoints (`studio_generate_media`)
Configure OpenAI-compatible or generic HTTP endpoints under **Studio Settings → Media Providers**. Once configured, workers can invoke `studio_generate_media` for `image`, `3d`, `audio`, `tts`, `video`, or `stt` and save outputs directly under `assets/generated/`.

### G. Built-In Studio Craft Skills
Studio embeds twenty-one module-filtered progressive-disclosure craft skills that workers load on demand via `skill-load` (including supporting reference files):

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
| `studio-sound-mixing` | `audio`, `video`, `game` | `mix-and-dsp-targets.md` |
| `studio-game-ui` | `game`, `design` | `hud-and-touch-layouts.md` |
| `studio-frontend-web` | `dev`, `design` | `architecture-and-checks.md` |
| `studio-backend-api` | `dev` | `contracts-and-reliability.md` |
| `studio-3d-debug-profiler` | `game`, `spatial_3d` | `diagnostics-and-budgets.md` |
| `studio-qa-release` | `game`, `spatial_3d`, `dev` | `code-audit-checklist.md`, `release-gates-and-metrics.md` |

To override any built-in skill for a project, add `.meerai/skills/<skill_id>/SKILL.md`. Studio always prefers the project skill with the same ID.

### H. Per-Project Network Policy, Standalone Binaries & Permission Requests

Studio projects default to the trusted-host `allowlist` (all curated presets, including Google Fonts, enabled and uncheckable by the operator, plus custom URLs entered one per line). Operator-owned outbound network grants live only in Studio SQLite (`studio_projects.network_policy_json`) and can never be widened by repo files.

Studio prefers standalone binaries stored under `.meerai/bin/` (gitignored), with a shared Studio cache (`<studio_data_dir>/bin/`) and system `PATH` fallback:

| Binary ID | Preferred Path | Replaces | Recommended Hosts |
| --- | --- | --- | --- |
| `bun` | `.meerai/bin/bun` | `npm`, `npx`, `node` | `registry.npmjs.org` |
| `uv` | `.meerai/bin/uv` | `pip`, `python`, `venv` | `pypi.org`, `files.pythonhosted.org` |
| `ffmpeg` | `.meerai/bin/ffmpeg` | system media converters | `github.com` |
| `ffprobe` | `.meerai/bin/ffprobe` | system ffprobe | `github.com` |
| `sculta` | `.meerai/bin/sculta` | headless blender / CAD CLI | `github.com` |
| `rg` | `.meerai/bin/rg` | slow recursive `grep` | `github.com` |
| `just` | `.meerai/bin/just` | `make` | `github.com` |

Workers use three built-in tools to inspect, request access, and escalate blockers without deadlocking:
- `studio_list_binaries` — lists each curated binary's resolution source (`project`, `studio_cache`, `system`, or `none`) and preferred `.meerai/bin/` path.
- `studio_search_history` — lazily searches generated ticket summaries (`studio/history/*.md`) and `decision`/`error` rows from earlier tickets (read-only; allowed in all profiles including `readonly`). Never returns `info`/`tool`/`output` logs; output is wrapped in `<dataSource:ticket-history>` tags and treated as data, not instructions.
- `studio_get_history` — reads one finished ticket's generated summary (`studio/history/<ISSUE_KEY>.md`, capped at 16 KB, wrapped in `<dataSource:ticket-history>` tags). Allowed in all profiles including `readonly`.
- `studio_request_permission` — submits a `network`, `binary`, or `mcp` request (blocked in `readonly` roles). Pending requests appear in **Needs Review** and **Project Settings → Network & Binaries**. Approving a request applies the network allowlist entry, installs the binary into `.meerai/bin/`, or enables and trusts the MCP server in `.meerai/mcp.json`. When `blocking` is `true` (default), `studio_request_permission` automatically escalates the active Change Request (`InReview`, `verdict: escalated`, skipping QA) using `change_request_id`, `subtask_id`, or auto-inference from the role's sole running subtask. Non-curated host binaries (not in `bun`, `uv`, `ffmpeg`, `ffprobe`, `sculta`, `rg`, `just`) skip creating a one-click install request and escalate directly as `missing_tool` (`curated: false`, `permissionRequestCreated: false`) so the operator can install them on `PATH`.
- `studio_escalate` — escalates a blocking missing tool, binary, MCP server, media provider, asset, or decision on a Change Request directly to **Needs Review** and the Board (`InReview`, `verdict: escalated`) with `category`, `missing_items`, and `suggested_fix`, skipping automated QA until resolved. If `change_request_id` is omitted, Studio infers the active Change Request from the role's running subtask. QA reviewers can also submit `studio_submit_cr_review(verdict: "escalate")`.

Studio injects live **Project Runtime & Tools** and **Worker Capabilities** blocks into every worker system prompt with:
- Scratch and temporary script guidance: write temporary scripts under `.meerai/tmp/` (gitignored; never `/tmp`) so commands stay inside the OS sandbox. Studio sets `TMPDIR`, `TEMP`, and `TMP` to `<project_root>/.meerai/tmp` in worker shell sessions.
- Current outbound network policy (`deny`, `allowlist`, or `allow_all`), plus a note that loopback dev servers in `code-shell` are blocked under `deny`/`allowlist` so static builds should be inspected with `studio_browser_probe(static_dir: "dist")`.
- Headless browser probe (`studio_browser_probe`) availability for all roles (both `readonly` and writable).
- Review-pin tool scope (`studio_list_reviews` and `studio_comment_review` for all roles; `studio_update_review` restricted to `readonly` reviewers, `product-manager`, `director`, and the configured `reviewer_role`).
- Live availability and resolved paths for `bun`, `uv`, `ffmpeg`, `ffprobe`, `sculta`, `rg`, and `just` (or the `studio_request_permission` call to install missing tools).
- Configured media provider modalities (`studio_generate_media`) and allowlisted MCP servers for the worker role, plus when to call `studio_request_permission` or `studio_escalate`.
