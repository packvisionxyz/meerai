# Studio WGPU Native & Web

Build engine-free 3D and 2D games in Rust using `wgpu`, `winit`, `glam`, and `bytemuck` for native desktop and browser WASM/WebGL2.

## Core Rules

1. **Stay minimal:** Use thin hardware and math crates (`wgpu`, `winit`, `glam`, `bytemuck`) instead of heavy ECS engines unless the project constitution requires one.
2. **Pin versions:** Keep `wgpu = "24.0.5"` and `winit = "0.30.9"` aligned with `Cargo.toml` so API calls stay consistent across iterations.
3. **One probe contract:** Keep `window.__MEERAI_STUDIO__` (`setCamera`, `setQuality`, `step`, `getState`) wired in `index.html` so `LoopbackStaticServer` and `studio_browser_probe` work against `dist/`.
4. **Procedural GLB assets:** Generate parametric meshes with `src/bin/mesh_gen.rs` into `assets/models/*.glb` and inspect them with Studio's turntable rasterizer.
5. **Follow layout rules:** Match WGSL 16-byte uniform alignment and WebGL2 downlevel limits detailed in [wgpu-and-wgsl.md](wgpu-and-wgsl.md).

## Verification

- Validate WGSL shaders with `studio_validate_shader` (`naga`).
- Run `cargo clippy --all-targets` and `cargo test` for native checks.
- Run `just web` (requires `wasm32-unknown-unknown` and `wasm-bindgen`) and probe `dist/` with `studio_browser_probe`.

## References

- [wgpu-and-wgsl.md](wgpu-and-wgsl.md) — Pinned `wgpu` 24 / `winit` 0.30 API, WGSL alignment, and WASM build rules.
