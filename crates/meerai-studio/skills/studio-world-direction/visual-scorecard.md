# 10-Category Visual Quality Scorecard and Material Budgeting

Quantitative art-direction critique rubric and rendering-budget guide for upgrading 3D scenes from flat prototypes to polished production visuals.

## 1. 10-Category Visual Scorecard (Score Each 0–2, Target >= 16/20)

| # | Category | 0 (Prototype) | 1 (Acceptable) | 2 (Polished) |
| --- | --- | --- | --- | --- |
| 1 | Silhouette and Composition | Primitive blocks, weak focal point | Clear subject, basic framing | Strong layered silhouettes, balanced rule-of-thirds |
| 2 | Lighting and Key-Fill Ratio | Flat ambient or harsh unmotivated sun | Key + fill separation | Crisp warm/cool ratio, grounded contact shadows |
| 3 | Sky, Atmosphere, and Fog | Solid background color | Simple gradient + distance fog | Sky dome/scattering, height mist, synced horizon tint |
| 4 | PBR Material Wear | Uniform matte/glossy color | Base textures + metallic/roughness | Edge wear, AO grime, panel seams, roughness breakup |
| 5 | Ground and Surface Continuity | Naked flat plane | Tiled texture with minor repeats | Blended macro noise, decals, contact darkening |
| 6 | Foliage and Scatter Density | Bare or grid-aligned props | Instanced scatter | Slope/height masking, scale/yaw jitter, wind sway |
| 7 | Hero Asset Detail | Bare boxes/cylinders | Multi-part procedural forms | Chamfered bevels, fasteners, trim detail, emissive accents |
| 8 | Water / Specular Response | Flat opaque sheet | Animated normal scroll | Depth absorption, shore foam, sky-matched glints |
| 9 | Post-Chain and Color Grade | Raw un-tonemapped output | ACES/AgX + basic bloom | Controlled bloom, subtle vignette, grade, dither |
| 10 | Frame-Time and Visual Cleanliness | Aliasing, acne, pops, or < 30 fps | Minor issues, ~60 fps | Zero acne/z-fighting/pops, steady budget |

## 2. `InstancedMesh` and LOD Budgeting

- Use `InstancedMesh` for every repeated asset category (`>= 12` copies): foliage tufts, rocks, lampposts, crates, debris.
- Store per-instance color tint variations (`setColorAt`) and deterministic scale/yaw jitter from the active world seed.
- Pair hero props (`> 2k` tris) with simpler LOD1/LOD2 meshes using `THREE.LOD` distances tuned to camera fog falloff.
- Keep unique PBR material count low by sharing trim sheets and packed ORM (Occlusion/Roughness/Metallic) textures.

## 3. Targeted `onBeforeCompile` / TSL Material Extensions

Extend standard PBR materials instead of replacing full lighting shaders from scratch:

- **Three.js WebGPU (`ts_webgpu`):** Extend `MeshStandardNodeMaterial` / `MeshPhysicalNodeMaterial` with modular TSL nodes (`colorNode`, `roughnessNode`, `normalNode`, `positionNode`).
- **WebGL2 fallback:** Inject compact, version-guarded `onBeforeCompile` snippets for wind sway, triplanar blending, wetness darkening, or height grime while preserving Three.js shadows, IBL, and fog.
- Assign a unique `customProgramCacheKey` when using `onBeforeCompile` variants so unrelated materials never collide in the shader cache.

## 4. Automatic Rejection Triggers

Reject any frame regardless of numeric score when any of these defects appear:

- Coplanar z-fighting, flickering seams, or notched bevel edges on platforms, walls, or trims.
- Floating background skylines, buildings, trees, or props disconnected from ground or horizon mist.
- Bare single-primitive programmer art (one sphere + one cylinder trees, flat solid boxes, faceted icosphere clouds).
- Diffuse-lit muddy particles, blown-out radial sun blobs, or oversized blurry star dots.
- Overlapping translucent UI seams or unreadable low-contrast labels over bright skies.
- Missing contact shadows or flat ambient illumination flattening subject depth.
