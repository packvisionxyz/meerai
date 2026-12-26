# Studio Shader Craft and Procedural VFX

Author clean, modular, budget-aware shaders and zero-asset procedural VFX targeting Three.js WebGPU (TSL) with WebGL2/GLSL fallback.

## Core Principles

- **TSL-first for Three.js WebGPU:** Author reusable node graphs in `assets/vfx/*.tsl.ts` when targeting `threejs_webgpu`; keep standalone WGSL (`*.wgsl`) and GLSL ES 3.00 (`*.glsl`) helpers cleanly separated from runtime glue.
- **Zero-asset procedural defaults:** Generate noise ramps, soft particles, ribbons, rings, and LUTs procedurally at runtime before reaching for external PNGs or heavy textures.
- **Single-responsibility modules:** Split math helpers, noise/fBM, SDF primitives, color/tone mapping, and lighting into small composable functions. Avoid copying monolithic shader blocks across effects.
- **Deterministic animation:** Drive shaders with bounded time uniforms, explicit seed constants, and smooth looping phases (`sin(t * TAU)`) so captures stay reproducible.

## Stylized Water Architecture

When building stylized ponds, lakes, rivers, or coastlines:

- **Depth absorption:** Sample scene depth or bed height to blend shallow aqua into deep saturated water.
- **Shoreline swash and foam:** Push wave fronts toward the bank, break crest foam over shallow depth, add thin animated run-up sheets, and darken wet sand that dries between sets.
- **Obstacle contact foam:** Compute signed distance or depth delta around rocks, pilings, and hulls to spawn persistent foam rings and wakes behind moving bodies.
- **Reflections and sun glints:** Sync sky tint, fog, exposure, and sun specular streaks with the active scene rig.
- **Buoyancy and flow queries:** Share identical wave/current math on CPU (for floaters and drifting props) and GPU (for surface displacement). Offload shoreline distance-field baking to a Web Worker to avoid frame stalls.
- **Quality tiers:** Expose `low`, `medium`, and `high` switches scaling planar reflection resolution, foam octaves, and sample counts.

## Layered VFX Part Composition and Audio Sync

- Compose complex game VFX (spells, hits, auras, explosions) from modular timed parts (core flash, shockwave ring, sparks, trailing ribbon, ground decal, distortion pulse) instead of one monolithic emitter.
- Structure every effect into three timeline phases with explicit curve shaping: **Anticipation** (charge or telegraph), **Impact / Peak** (silhouette punch, peak luminance, and SFX transient alignment), and **Dissipation** (smoke or ember fadeout).
- Align peak phase keyframes directly to measured SFX hit timestamps so visuals and audio land on the same frame.

## Flipbook and Multi-Engine Export

- When targeting 2D games, Canvas HUDs, or external engines (Godot, Unity, Unreal) without porting custom shaders, render deterministic transparent PNG flipbooks (for example `4x4`, `6x6`, or `8x8` = 64-frame grids) on a fixed timestep.
- Save matching JSON timing metadata (`fps`, `cols`, `rows`, `frameCount`, `loop`) next to each flipbook sheet, or pack individual frames with `studio_pack_atlas`.

## References

- Load `terminology.md` for the visual-effect and material recipe atlas with shader formulas and tunable uniforms.
- Load `vfx-recipes.md` for multi-pass procedural recipes (ember carbonization, basalt spikes, vertex shatter, volumetric fire, heat haze, wet surfaces, shared noise atlas).
- Load `vfx-budgets.md` for GPU load tier ceilings and `.vfx.json` metadata fields.

## Verification

1. Validate standalone WGSL/GLSL/VFX assets with `studio_validate_shader` (`naga`-backed) and run `bun run build` (via `.meerai/bin/bun`) to catch TSL/TypeScript errors.
2. Check shader syntax, uniform naming, division-by-zero guards, and loop bounds.
3. Capture hero and grazing-angle screenshots into `studio/renders/` and inspect alpha seams, z-fighting, and bloom blowout.
