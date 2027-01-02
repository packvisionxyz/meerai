# Studio Shader Craft and Procedural VFX

Author clean, modular, budget-aware shaders and zero-asset procedural VFX across Three.js WebGPU (TSL), Rust `wgpu` (WGSL), and WebGL2 (GLSL).

## 1. Core Principles

- **Match the project runtime:** Author reusable node graphs in `assets/vfx/*.tsl.ts` for `ts_webgpu`, standalone `*.wgsl` pipelines for `rust_gpu`, and `*.glsl` ES 3.00 helpers for WebGL2. Keep shader math cleanly separated from runtime glue.
- **Unlit VFX pass separation:** Render dust puffs, sparks, shockwaves, trails, and glows on a dedicated unlit pipeline (additive or premultiplied alpha). Never run scene diffuse lighting on stylized particles—lit white dust and yellow sparks turn muddy gray or olive.
- **Temperature-ramp color over life:** Transition particles from a bright hot core through a saturated midtone to a cool or dark fadeout instead of lowering alpha on one flat color.
- **Analytic SDF particle shapes:** Prefer 2D SDF multi-lobe cartoon puffs, crisp shockwave rings, 4-point star sparkle glints, and slash arcs over single blurry radial blobs.
- **ACES Filmic / AgX tone mapping:** Use ACES Filmic or AgX instead of naive Reinhard (`c / (c + 1)`), which desaturates stylized colors and washes out highlights.
- **Zero-asset procedural defaults:** Generate noise ramps, soft particles, ribbons, rings, and LUTs procedurally at runtime before reaching for external PNGs or heavy textures.
- **Single-responsibility modules:** Split math helpers, noise/fBM, SDF primitives, color/tone mapping, and lighting into small composable functions instead of copying monolithic shader blocks across effects.
- **Deterministic animation:** Drive shaders with bounded time uniforms, explicit seed constants, and smooth looping phases (`sin(t * TAU)`) so captures stay reproducible.
- **Overdraw and shimmer guards:** Overlapping transparent sprites are costly at native resolution—shape cards tightly and discard early (`alpha < 0.01`). Keep distant foliage mass and color stable so thinning alpha cutouts do not shimmer in motion.

## 2. Stylized Water Architecture

- **Depth absorption:** Sample scene depth or bed height to blend shallow aqua into deep saturated water.
- **Shoreline swash and foam:** Push wave fronts toward the bank, break crest foam over shallow depth, add thin animated run-up sheets, and darken wet sand that dries between sets.
- **Obstacle contact foam:** Compute signed distance or depth delta around rocks, pilings, and hulls to spawn persistent foam rings and wakes behind moving bodies.
- **Reflections and sun glints:** Sync sky tint, fog, exposure, and sun specular streaks with the active scene rig.
- **Buoyancy and flow queries:** Share identical wave/current math on CPU (for floaters and drifting props) and GPU (for surface displacement). Offload shoreline distance-field baking to a Web Worker to avoid frame stalls.
- **Quality tiers:** Expose `low`, `medium`, and `high` switches scaling planar reflection resolution, foam octaves, and sample counts.

## 3. Layered VFX Part Composition and Audio Sync

- Compose complex VFX (spells, hits, auras, explosions) from modular timed parts (core flash, shockwave ring, sparks, trailing ribbon, ground decal, distortion pulse) instead of one monolithic emitter.
- Structure every effect into three timeline phases with explicit curve shaping: **Anticipation** (charge or telegraph), **Impact / Peak** (silhouette punch, peak luminance, and SFX transient alignment), and **Dissipation** (smoke or ember fadeout).
- Align peak phase keyframes directly to measured SFX hit timestamps so visuals and audio land on the same frame.

## 4. Flipbook and Multi-Engine Export

- When targeting 2D games, Canvas HUDs, or external engines (Godot, Unity, Unreal) without porting custom shaders, render deterministic transparent PNG flipbooks (`4x4`, `6x6`, or `8x8` grids) on a fixed timestep.
- For pixel-art FX, cool and shrink sparks/slashes across a hot-to-cold palette ramp instead of fading via partial alpha. Align effect spawn time to gameplay contact with `spawnAt = hitAt - impactMs`.
- Save matching JSON timing metadata (`fps`, `cols`, `rows`, `frameCount`, `loop`) next to each flipbook sheet, or pack individual frames with `studio-pack_atlas`. Use `studio-2d-sprites` for chroma keying, alpha hygiene, and sprite-sheet slicing.

## Verification

1. Validate standalone WGSL/GLSL/VFX assets with `studio-validate_shader` (`naga`-backed) and run the project build (`bun run build` or `just web`) to catch TSL/WGSL/TypeScript errors.
2. Check shader syntax, uniform naming, division-by-zero and NaN guards (`pow(max(x, 1e-4), p)`/`sqrt(max(x, 0.0))`/safe `normalize`), and loop bounds.
3. Run a **4-frame time-sweep RITL pass** using `studio-probe_shader` (2x2 time-sweep PNG) or `studio-browser_probe(filmstrip_frames: 4..6)` spanning anticipation, peak impact, and dissipation. Inspect alpha seams, muddy lit particles, z-fighting, distant foliage shimmer, and bloom blowout across `1–2` self-refinement rounds before handoff.
4. Report validated assets, GPU tier ceilings from [vfx-budgets.md](vfx-budgets.md), refinement passes run, and any unverified target GPUs.

## References

- [terminology.md](terminology.md) — visual-effect and material recipe atlas with shader formulas and tunable uniforms.
- [vfx-recipes.md](vfx-recipes.md) — multi-pass procedural recipes (ember carbonization, basalt spikes, vertex shatter, volumetric fire, heat haze, wet surfaces, shared noise atlas, combat VFX kit).
- [vfx-budgets.md](vfx-budgets.md) — GPU load tier ceilings and `.vfx.json` metadata fields.
