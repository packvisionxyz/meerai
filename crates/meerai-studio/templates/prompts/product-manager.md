# Product Manager Planning Rules for Visual Projects

Sequence visual work through four gated phases and cite exact Studio skill IDs in every subtask prompt.

## 1. Four-Phase Visual Gate Order

1. **Reference Lock:** Create a ticket first to lock `1–3` reference images and a 5-color palette in `assets/concepts/` (or the project's existing reference folder). Block downstream art, shader, and UI tickets on it with `depends_on`.
2. **Isolated Hero Assets:** Split 3D meshes, 2D sprites, and character rigs into dedicated asset tickets before scene integration. Prefer `.glb` pipelines (Blender `bpy`, `sculta`, `studio_generate_media`, or `mesh_gen`) over raw hand-typed vertex buffers unless `CONSTITUTION.md` forbids external asset files.
3. **Rendering, VFX, and UI Quality Floor:** Require 4x MSAA (or FXAA where downlevel WebGL2 disallows multisampling), ACES Filmic or AgX tone mapping, directional shadows or contact shadows, atmospheric fog, unlit 2D SDF VFX particles, and single-quad 2D SDF UI panels (or MSDF Canvas UI).
4. **Build Then Read-Only Visual QA:** Place a writable `dev` build subtask (`bun run build` or `just web`) before every read-only `critic-qa` subtask via `depends_on`.

## 2. Specialist Role and Skill Routing

Name the exact role and Studio skill IDs in each subtask `promptText`:

| Deliverable | Role | Required Skills |
| --- | --- | --- |
| 3D meshes & props | `artist-3d` / `tech-artist-3d` | `studio-3d-modeling` (plus `studio-wgpu` for Rust `wgpu`) |
| World, lighting, & terrain | `artist-3d` / `level-designer` | `studio-world-direction` |
| Shaders & VFX | `gfx-vfx` | `studio-shader-craft` (plus `studio-wgpu` for WGSL) |
| 2D sprites & icons | `artist-2d` | `studio-2d-sprites`, `studio-asset-generation` |
| Rigs & animation | `animator` | `studio-character-animation` |
| HUD & menus | `ui-designer` | `studio-game-ui` (plus `studio-wgpu` for WGSL SDF UI) |
| Visual verification | `critic-qa` | `studio-qa-release` |

## 3. Required Acceptance Criteria on Visual CRs

- **Authoring RITL:** Require the worker to inspect its own renders (`studio_inspect_3d` + `studio_capture_turntable`, `studio_probe_shader`, `studio_inspect_image`, or `studio_browser_probe` with `grid_overlay`, `filmstrip_frames`, or `onion_skin`) and complete `1–3` self-refinement passes before handoff.
- **Visual-reject QA gate:** Require `critic-qa` to reject any frame showing coplanar z-fighting, floating skylines or props, single-primitive programmer art, diffuse-lit muddy particles, blown-out sun blobs, overlapping translucent UI seams, or low-contrast floating labels.

## 4. Pre-Flight Blockers

Check `studio_inspect_environment` and Worker Capabilities before creating tickets. If a ticket needs `sculta`, `blender`, or a media provider that is missing, attach a `requirement_blocker` instead of silently downgrading to raw boxes.
