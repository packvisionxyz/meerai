# Studio Three.js Gameplay Systems

Build deterministic, playable, testable Three.js games with clean state machines, Rapier physics parity, responsive zero-HTML HUDs, and automated playtest hooks.

## 1. Fixed-Timestep Loop and Seeded Determinism

- **Accumulator loop:** Clamp incoming frame `dt` (for example `<= 0.1 s`) and step simulation at a fixed `1 / 60 s` timestep so physics and scoring behave identically across 60 Hz, 120 Hz, and headless captures.
- **Seeded PRNG:** Use one explicit integer seed (overridable via `?seed=<n>`) for spawns, loot, terrain noise, and particle bursts. Avoid bare `Math.random()` in simulation logic.
- **Decoupled simulation:** Keep game state, collision rules, and scoring inside pure TypeScript modules independent from Three.js mesh updates.

## 2. Explicit Game State Machine

Model top-level flow with a narrow enum state machine:

- `title` -> `playing` -> `paused` -> `gameover` (plus `victory` if applicable).
- Every transition runs through one handler that manages input bindings, audio mute/ducking, timers, and HUD overlays.
- Restarting from `gameover` or `paused` resets entities, scores, timers, pooled VFX, and PRNG state cleanly without reloading the page.

## 3. Physics, Camera, and Input Ergonomics

- **Rapier 60 Hz parity:** Match collider dimensions and restitution/friction values to `.physics.json` rigs validated by Studio.
- **Input buffering and coyote time:** For action/platformer games, add short jump/attack buffers (`80–120 ms`) and coyote time (`80–120 ms`) for responsive controls.
- **Camera feel:** Smoothly damp follow cameras, clamp pitch angles, prevent clipping through floor/walls, and expose named presets (`?cam=hero|wide|closeup|overhead`).
- **HUD:** Keep menus, score counters, and touch controls legible across `16:9` and `9:16` viewports; follow zero-HTML MSDF Canvas UI conventions when targeting `threejs_webgpu` game specs.

## 4. Deterministic Playtest and QA Hooks

Expose a small debug interface on `window.__MEERAI_STUDIO__`:

- `setCamera(preset)` — jump to named inspection views without manual mouse dragging.
- `setQuality(tier)` — switch between `low`, `med`, and `high` pixel-ratio and shadow budgets.
- `step(dtSec)` — advance simulation deterministically for automated frame capture and bot playtests.
- `getState()` — return active camera, quality tier, seed, elapsed time, draw calls, triangles, and optional gameplay state summary.

Load `playtest-rubric.md` for smoke-test checks, performance scorecards, and bot playtest criteria.
