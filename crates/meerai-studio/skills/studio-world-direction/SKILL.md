# Studio World Direction

A four-phase workflow for building grounded, atmospheric Three.js 3D worlds and staging scenes instead of flat tech demos.

## 1. Declaration and Look Brief

Before writing geometry or shaders, record a short look brief in `CONSTITUTION.md` or `assets/concepts/look-brief.json`:

- **Place and mood:** Specific biome, weather, and time of day.
- **Hero shot:** One memorable camera angle, subject distance, and focal length.
- **Lighting ratio:** Sun elevation, azimuth, key-to-fill color temperature split, and exposure.
- **Atmosphere:** Fog color, fog density or height falloff, and sky turbidity.
- **Color palette:** 3–5 dominant linear-safe swatches covering sky, terrain, hero, and accent light.

Load `presets.md` for starting numerical presets across common moods.
Load `visual-scorecard.md` for the 10-category visual quality critique rubric, `InstancedMesh`/LOD budgeting, and `onBeforeCompile`/TSL material extensions.

## 2. Reference Board

Gather real-world visual references for terrain silhouettes, foliage density, rock strata, water clarity, and lighting falloff:

- Save permissive-license photos or painted look frames under `assets/concepts/refs/`.
- Name each reference by the camera angle or system it anchors (for example `hero-dawn.jpg`, `water-shore.jpg`).
- Match observed value contrast and saturation rather than guessing neon defaults.

## 3. Layered Build Order

Build and inspect one layer at a time so lighting and scale errors surface early:

1. **Terrain and silhouette:** Establish elevation, horizon line, ground slope, and macro landmarks.
2. **Sky, sun, and fog:** Configure directional key light, hemisphere fill, atmospheric scattering or sky dome, tone mapping, and distance/height fog.
3. **Water and reflective planes:** Add depth coloring, reflections, shoreline blending, and animated normals tuned to the sky.
4. **Foliage and ground scatter:** Instance vegetation by slope/height mask with wind sway and color variation.
5. **Hero assets and props:** Ground contact shadows, weathered roughness variation, clear silhouette reads from the hero shot.
6. **Atmosphere and audio:** Volumetric dust/mist motes, birds/particles, and spatial ambient beds.

## 4. Multi-Camera Visual QA

Expose named camera presets via URL query parameters or debug hooks (`?cam=hero`, `?cam=wide`, `?cam=closeup`, `?cam=overhead`).

- Capture fixed angles into `studio/renders/` (via `studio_capture_turntable` for 3D staging specs or headless browser screenshots when running the web app).
- Inspect silhouette separation, horizon haze, contact grounding, specular glare, and frame-time stability.
- Treat the first finished scene as a draft: run a fresh blind critique (pass the captures and look brief without builder commentary) and name the single worst defect first before polish.
- Raise anchored review pins (`studio_create_review`) for visual defects before requesting final sign-off.
