# Studio Three.js Gameplay Systems

Build deterministic, playable, testable Three.js and 2D web games with clean state machines, Rapier physics parity, responsive HUDs, strong game feel, and automated playtest hooks.

## 1. Fixed-Timestep Loop and Seeded Determinism

- **Accumulator loop:** Clamp incoming frame `dt` (`<= 0.1 s`) and step simulation at a fixed `1 / 60 s` timestep so physics and scoring behave identically across 60 Hz, 120 Hz, and headless captures.
- **Seeded PRNG:** Use one explicit integer seed (overridable via `?seed=<n>`) for spawns, loot, terrain noise, and particle bursts. Avoid bare `Math.random()` in simulation logic.
- **Decoupled simulation:** Keep game state, collision rules, and scoring inside pure TypeScript modules independent from Three.js/PixiJS/Phaser mesh updates.

## 2. Three.js Scene, Lighting & Resource Hygiene

- **Color & tone mapping:** Set `outputColorSpace = SRGBColorSpace`, load albedo/emissive maps in sRGB and normal/roughness/metalness/AO in `NoColorSpace`, and apply ACES Filmic or AgX tone mapping.
- **IBL & shadows:** Generate a `PMREMGenerator` environment map matching the sky mood; tighten directional shadow frustums to playable bounds and tune `normalBias`.
- **Disposal:** Explicitly call `.dispose()` on geometries, materials, textures, and render targets when unloading levels or restarting scenes.

## 3. Explicit Game State Machine & Game Feel

- Model top-level flow as a narrow enum: `title` -> `playing` -> `paused` -> `gameover` (plus `victory`).
- Restarting from `gameover` or `paused` resets entities, timers, scores, object pools, and PRNG cleanly with zero page reload.
- **Juice checklist:** Input buffering (`80–120 ms`), coyote time (`80–120 ms`), hitstop freeze frames (`30–80 ms`) on heavy impacts, decaying directional camera shake, knockback impulses, and frame-locked SFX transients.
- **2D web engines (`PixiJS` / `Phaser` / Canvas2D):** Pool bullets, particles, and floating text objects; separate physics/collision groups cleanly; keep sprite atlases packed with `studio_pack_atlas`.

## 4. Deterministic Playtest and QA Hooks

Expose a small debug interface on `window.__MEERAI_STUDIO__`:

- `setCamera(preset)` — jump to named inspection views without manual mouse dragging.
- `setQuality(tier)` — switch between `low`, `med`, and `high` pixel-ratio and shadow budgets.
- `step(dtSec)` — advance simulation deterministically for automated frame capture and bot playtests.
- `getState()` — return active camera, quality tier, seed, elapsed time, draw calls, triangles, and gameplay state summary.

Load `playtest-rubric.md` for desktop (`1280x720`) and mobile/touch (`390x844`) browser probe checklists, performance scorecards, and bot playtest criteria.
