# Procedural VFX and Material Recipes (TSL / WGSL / GLSL)

Reusable multi-pass shader recipes for game materials, spells, destruction, and atmospheric distortion without external texture packs.

## 1. Ember Carbonization and Burn Front

Drive progression with a uniform `burnProgress` in `[0, 1]`:

- Sample 2-octave fBM `n` in object space so burn edges stick to moving geometry.
- **Unburned:** normal PBR albedo/roughness when `n > burnProgress + edgeWidth`.
- **Charred band:** darken albedo to charcoal (`0.03`), raise roughness to `0.92`, lower metallic to `0.0`.
- **Ember seam:** compute `seam = smoothstep(burnProgress + glowWidth, burnProgress, n)`; output HDR orange-gold (`vec3(4.5, 1.2, 0.15) * seam`) with flickering noise pulse.
- **Cutout:** `discard` (or alpha mask) when `n < burnProgress`; add rising spark particles sampled along the seam band.

## 2. Extruded Basalt and Crystal Spikes

For erupting terrain, magic spikes, or ice formations:

- Build a low-poly tapered prism or Voronoi column mesh with explicit vertical UV `v in [0, 1]` from base to tip.
- Displace vertices along base normal using `staggeredEaseOutBack(clamp((uTime - delay) / riseDur, 0, 1))`.
- Tint tips cooler/brighter (crystalline rim via Fresnel `pow(1 - NdotV, 3.0)`) and darken crevices near `v = 0` with magma or frost emissive cracks.
- Set `frustumCulled = false` or expand the bounding sphere to full deployed height so spikes never pop off-screen.

## 3. Vertex Shatter and Chunk Burst

- Split geometry into disconnected triangle/voronoi chunks, storing each chunk's centroid `aCenter` and deterministic random axis `aRand` as vertex attributes.
- On impact `t >= 0`, translate each chunk outward along `normalize(aCenter)` with gravity `-0.5 * 9.81 * t * t`, rotate around `aRand`, and scale down smoothly during the final 30% of lifetime.
- Zero runtime mesh-boolean stalls; all shards draw in one instanced/batched draw call.

## 4. Volumetric Fire and Smoke Plumes

- Layer 6–12 camera-facing soft billboards or a single raymarched bounding box with radial falloff and rising domain-warped fBM (`p.y -= uTime * riseSpeed`).
- Map temperature `heat` through a blackbody ramp: white-yellow core (`> 0.85`) -> bright orange (`0.55`) -> deep red (`0.28`) -> opaque soot smoke (`< 0.18`).
- Soften intersections against solid geometry using a depth-buffer fade (`smoothstep(0.0, softRange, sceneDepth - fragDepth)`).

## 5. Screen-Space Heat Haze and Refraction

- Render opaque scene into a low-res half-resolution color target first.
- In the haze pass, sample scrolling dual-phase normal noise to offset screen UV by `offset = (noise - 0.5) * strength * mask`.
- Fade distortion smoothly at mask edges and screen borders (`smoothstep(0.0, 0.08, edgeDist)`) so refraction never pulls clamped garbage pixels from off-screen.

## 6. Wet-Surface Drying and Roughness Transitions

- Multiply dry albedo by `mix(1.0, 0.48, wetness)` (porosity darkening from internal reflection).
- Lerp roughness toward `0.06` in puddles/horizontal faces (`smoothstep(0.7, 0.95, worldNormal.y)`) while leaving vertical faces damp (`0.25–0.38`).
- Flatten micro-normal strength under standing water pools and add subtle animated concentric rain ripples driven by tiled cell hashes.

## 7. Procedural Noise-Atlas Generation

- Bake one seamless tileable `256x256` RGBA texture once at startup containing: `R` = value fBM, `G` = Perlin/simplex warp, `B` = Worley/Vorley cellular distance, `A` = high-frequency blue/white sparkle noise.
- Share this single bound atlas across water, fire, dissolve, clouds, and weather shaders to cut texture binds and keep startup deterministic.

## 8. AAA Combat VFX Architecture and 5-File Modular Kit

Keep combat, spell, muzzle-flash, shield, trail, and explosion effects cohesive by organizing them under `src/vfx/` with five small single-responsibility modules:

1. **`VfxTimeline.ts`** — phase scheduler driving `anticipation -> peak -> dissipation` curves with fixed-step updates and deterministic seeded lifetimes.
2. **`ProceduralVfxTextures.ts`** — startup generator baking reusable soft-particle masks, radial gradients, slash arcs, spark streaks, and the shared RGBA noise atlas.
3. **`VfxGeometry.ts`** — parametric ribbon, beam, dome, shard, and dynamic camera-facing lightning/trail buffer builders (zero per-frame allocations).
4. **`VfxShaders.ts`** — reusable NaN-safe GLSL/TSL snippets:
   - **Depth fade:** `clamp((sceneLinearDepth - fragLinearDepth) / max(softRange, 1e-4), 0.0, 1.0)` to erase hard card-to-floor seams.
   - **2-phase flowmap advection:** sample shifted by `fract(t)` and `fract(t + 0.5)` with triangle blending to hide looping resets.
   - **Color-ramp erosion:** multiply alpha against a noise threshold and map remaining energy through a blackbody/elemental palette ramp.
   - **SDF sigils & reticles:** crisp resolution-independent runes, warning rings, and target arcs using analytic signed distances.
   - **NaN guards:** wrap every `pow(max(x, 0.0), p)`, `sqrt(max(x, 0.0))`, and safe `normalize` before writing HDR output.
5. **`ImpactPostPass.ts`** — two-pass optical impact composer wiring a `DepthTexture` scene target + `HalfFloatType` selective bloom (clamped HDR) + brief radial shockwave/chromatic punch on heavy peaks.

## 9. Weapon Trails, Burst Sparks, and Bone Anchors

- Record ring-buffered tip/base world positions for sword/hand trails each fixed tick and triangulate with smooth UV fade along trail age.
- Use instanced burst and suction sparks (radial launch or inward charge) with velocity-aligned stretch instead of oversized square sprites.
- Anchor anticipation charges directly to character rig hand/weapon bone sockets so effects never lag behind fast animation frames.

## 10. Engine-Agnostic WGSL / GLSL Core Primitives

Reuse these compact formulas across both WGSL and GLSL fragment shaders (wrap every `pow` base in `max(x, 1e-4)` and `sqrt` in `max(x, 0.0)`):

- **ACES Filmic tone map (Narkowicz fit):** `clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0)`. Replaces Reinhard washout.
- **Unlit 4-point star sparkle glint:** `a = abs(local); sx = pow(max(1.0 - a.y * 4.2, 1e-4), 2.2) * (1.0 - smoothstep(0.0, 0.98, a.x)); sy = pow(max(1.0 - a.x * 4.2, 1e-4), 2.2) * (1.0 - smoothstep(0.0, 0.98, a.y)); core = 1.0 - smoothstep(0.0, 0.32, length(local)); mask = max(max(sx, sy), core);`.
- **Multi-lobe cartoon dust puff:** Take `min` of `5` offset circles (`c0..c4`) in `local in [-1, 1]` and threshold with `1.0 - smoothstep(-0.08, 0.06, d)` instead of one blurry Gaussian dot.
- **Crisp shockwave ring:** Expand `radius = mix(0.35, 0.86, life_t)` and narrow `half_w = mix(0.11, 0.04, life_t)`, then `1.0 - smoothstep(half_w * 0.45, half_w, abs(length(local) - radius))`.
- **Procedural cavity / surface breakup:** Multiply linear albedo by `mix(0.90, 1.08, fbm3(world_pos * 4.5))` and baked bottom-to-top height AO (`mix(0.65, 1.0, smoothstep(0.0, height, y))`) so flat solids gain depth.
- **Crisp sun disc + sub-pixel stars:** Render sun disc as `1.0 - smoothstep(0.028, 0.036, sd)` plus a tight outer halo (`pow(max(1.0 - sd / 0.28, 1e-4), 3.2) * 0.38`) instead of a giant bright wash. Jitter cell-hashed stars inside two high-frequency grids (`42` and `84`) with pinpoint falloff (`1.0 - smoothstep(0.015, 0.085, d)`).
