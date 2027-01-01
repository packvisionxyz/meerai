# Studio WGPU Native & Web

Build engine-free 3D and 2D games in Rust using `wgpu`, `winit`, `glam`, and `bytemuck` for native desktop and browser WASM/WebGL2.

## Core Rules

1. **Stay minimal:** Use thin hardware and math crates (`wgpu`, `winit`, `glam`, `bytemuck`) instead of heavy ECS engines unless the project constitution requires one.
2. **Pin versions:** Keep `wgpu = "24.0.5"` and `winit = "0.30.9"` aligned with `Cargo.toml` so API calls stay consistent across iterations.
3. **One probe contract:** Keep `window.__MEERAI_STUDIO__` (`setCamera`, `setQuality`, `step`, `getState`) wired in `index.html` so `LoopbackStaticServer` and `studio_browser_probe` work against `dist/`.
4. **Asset-first `.glb` over raw vertex arrays:** Author hero props, buildings, and characters as `.glb` via headless Blender `bpy`, `sculta`, `studio_generate_media(modality: "3d")`, or `src/bin/mesh_gen.rs` and load them via the `gltf` crate. Use inline `MeshBuilder` only for simple primitives or when `CONSTITUTION.md` forbids external asset files, and enforce crease normals, recessed openings, and geometry-health unit tests ([wgsl-visual-recipes.md](wgsl-visual-recipes.md)).
5. **Minimum rendering quality floor:** Enable 4x MSAA (or FXAA when downlevel WebGL2 disallows multisample resolve), a directional shadow map or analytic contact shadows, ACES Filmic tone mapping (avoid naive Reinhard washout), height + distance atmospheric fog, procedural surface breakup or baked vertex AO, and a dedicated unlit VFX particle pipeline ([wgsl-visual-recipes.md](wgsl-visual-recipes.md)).
6. **Single-quad SDF HUD and crisp fonts:** Draw rounded pills, cards, borders, and drop shadows via a single-quad 2D SDF shader (never stitched overlapping translucent quads). Use embedded `.ttf` MSDF/SDF or crisp rasterized glyph atlases, and add dark drop shadows or contrast plates behind sky-overlaid floaters.
7. **Authoring Render-in-the-Loop (RITL):** Lock reference imagery in `assets/concepts/` first. Build `dist/`, inspect desktop/mobile captures via `studio_browser_probe` (using `grid_overlay` and `filmstrip_frames` for animated FX), fix the worst visual defects, and run `1–3` refinement passes before handoff.
8. **Follow layout rules:** Match WGSL 16-byte uniform alignment and WebGL2 downlevel limits detailed in [wgpu-and-wgsl.md](wgpu-and-wgsl.md).

## Verification

- Validate WGSL shaders with `studio_validate_shader` (`naga`) and `studio_probe_shader` (time-sweep PNG).
- Run `cargo clippy --all-targets` and `cargo test` (including mesh geometry-health checks) for native verification.
- Run `just web` (requires `wasm32-unknown-unknown` and `wasm-bindgen`) and probe `dist/` with `studio_browser_probe` across hero, band, and overlay states.

## References

- [wgpu-and-wgsl.md](wgpu-and-wgsl.md) — Pinned `wgpu` 24 / `winit` 0.30 API, WGSL alignment, and WASM build rules.
- [wgsl-visual-recipes.md](wgsl-visual-recipes.md) — `naga`-validated WGSL blocks for ACES/fog/breakup surfaces, unlit SDF VFX particles, single-quad SDF UI panels, stylized sky/stars, and safe inline Rust geometry rules.
