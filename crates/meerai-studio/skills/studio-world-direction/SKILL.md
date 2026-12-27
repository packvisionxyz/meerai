# Studio World Direction

A four-phase workflow for building grounded, atmospheric Three.js 3D worlds and staging scenes instead of flat tech demos. Use `studio-cinematic-threejs` for multi-shot trailers and film post-chains, and `studio-3d-modeling` for close-up prop or architectural mesh craft.

## 1. Declaration and Look Brief

Before writing geometry or shaders, record a short look brief in `CONSTITUTION.md` or `assets/concepts/look-brief.json`:

- **Place and mood:** Specific biome, weather, and time of day.
- **Hero shot:** One camera angle, subject distance, and focal length.
- **Lighting ratio:** Sun elevation, azimuth, key-to-fill color temperature split, and exposure.
- **Atmosphere:** Fog color, fog density or height falloff, and sky turbidity.
- **Color law:** 3–5 linear-safe swatches covering sky, terrain, hero, and accent light. Reserve danger and objective hues exclusively; draw danger marks above effects and below characters.

Compare three lighting setups side by side on one beat frame before locking the look. Fix hero or brand color drift in the **material**, never by tinting the key light.

Load [presets.md](presets.md) for starting numerical presets and [visual-vocabulary.md](visual-vocabulary.md) for diagnosing visual symptoms by buffer view.

## 2. Reference Board

Gather real-world visual references for terrain silhouettes, foliage density, rock strata, water clarity, and lighting falloff:

- Save permissive-license photos or painted look frames under `assets/concepts/refs/`.
- Name each reference by the camera angle or system it anchors (for example `hero-dawn.jpg`, `water-shore.jpg`).
- Match observed value contrast and saturation rather than guessing neon defaults. Measure at least one real dimension and work in real meters.

## 3. Layered Build Order

Build and inspect one layer at a time so lighting and scale errors surface early:

1. **Terrain and silhouette:** Establish elevation, horizon line, ground slope, and macro landmarks in flat gray. Check value hierarchy on a grayscale thumbnail before adding textures.
2. **Sky, sun, and fog:** Configure directional key light, hemisphere fill, atmospheric scattering or sky dome, tone mapping (`ACES` or `AgX`), and distance/height fog. For current Three.js APIs, use `THREE.Timer` instead of `THREE.Clock`, `PCFShadowMap` instead of `PCFSoftShadowMap`, and call `await renderer.init()` before the first render on WebGPU.
3. **Water and reflective planes:** Add depth coloring, reflections, shoreline blending, and animated normals tuned to the sky.
4. **Foliage and ground scatter:** Instance vegetation by slope/height mask with varied age, lean, wind sway (trunk -> branch -> leaf), and color tint.
5. **Hero assets and props:** Ground contact shadows, weathered three-scale roughness variation, and clear silhouette reads from the hero shot.
6. **Atmosphere and audio:** Volumetric dust/mist motes, particles, and spatial ambient beds.

Load [visual-scorecard.md](visual-scorecard.md) for the 10-category critique rubric, `InstancedMesh`/LOD budgeting, and `onBeforeCompile`/TSL material extensions.

## 4. Multi-Camera Visual QA and Blind Critique

Expose named camera presets via URL query parameters or debug hooks (`?cam=hero`, `?cam=wide`, `?cam=closeup`, `?cam=overhead`).

- Capture matched before/after frames from identical fixed angles into `studio/renders/` (via `studio_capture_turntable` or headless `studio_browser_probe`).
- Treat the first finished pass as a draft. For whole-scene passes, run a fresh **blind A/B critique**: pass unlabeled old and new captures plus the look brief (with no builder commentary) and ask for the top 5 defects worst first plus which frame won.
- Keep the new version only if it wins blind and holds frame budget. Cap polish and critic loops at 2–3 rounds before rebuilding another way or reporting remaining blockers.
- File anchored review pins (`studio_create_review`) for visual defects before sign-off.

## Verification

1. Confirm grayscale thumbnail readability, reserved color-law compliance, and grounded prop contact from hero and raking side views.
2. Score the scene against [visual-scorecard.md](visual-scorecard.md) (target `>= 16/20`).
3. Confirm blind A/B result (or note why skipped on a single-fault fix) and measured frame time stability.
4. Report matched frame paths, creative calls made, measured performance, and open defects.

## References

- [presets.md](presets.md) — starting lighting, fog, and exposure presets plus common-defect QA checklist.
- [visual-scorecard.md](visual-scorecard.md) — 10-category visual quality scorecard, `InstancedMesh`/LOD budgeting, and `onBeforeCompile`/TSL material extensions.
- [visual-vocabulary.md](visual-vocabulary.md) — symptom-to-buffer diagnostic atlas, three-scale wear rules, and wetness/material checks.
