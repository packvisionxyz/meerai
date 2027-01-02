# Studio Gameplay Systems

Build deterministic, playable, testable Three.js and 2D web games with clean clocks, crisp controls, consistent motion, resilient recovery, and automated playtest hooks.

## 1. Fixed-Timestep Loop, Determinism, and Clocks

- **Accumulator loop:** Clamp incoming frame `dt` (`<= 0.05–0.1 s`), drop backlog after hidden tabs or stalls, and step rules at a fixed `1 / 60 s` timestep so physics and scoring match across 60 Hz, 120 Hz, and headless captures.
- **Three separate clocks:** Run gameplay timers, cooldowns, spawns, and scripted waits on a **rules clock** that freezes on pause. Give menus their own **menu clock**, and time loads and network calls on the **real clock**.
- **Seeded PRNG and pure simulation:** Use one explicit integer seed (`?seed=<n>`) and keep game state, collision rules, and scoring inside pure TypeScript modules independent from renderer objects.
- **Single-function run reset:** Model top-level flow as a narrow enum (`title -> playing -> paused -> gameover` / `victory`). Build every fresh run from one constructor function instead of clearing fields one by one so newly added state cannot leak across retries.

## 2. Controls, Movement, and Camera

- **Actions, not raw keys:** Track `held`, `pressed`, and `released` action sets. Clear `pressed` and `released` only after a rules step reads them so sub-frame taps survive and multi-step frames fire each press once.
- **Ownership and browser guards:** Give UI priority over gameplay input, keep held keys spent while held after closing a menu, release all holds on window `blur` or hidden tabs, leave browser-reserved shortcuts unbindable, and ignore a second `Escape` for `~300 ms` after exiting fullscreen.
- **Input buffering and jump math:** Buffer eligible actions on the rules clock (`0.13–0.16 s`; evasive actions override other buffered presses). Derive jump gravity and launch speed from height and apex time (`g = 2h / t^2`, `v = g * t`), with `~0.10 s` coyote time and `~45%` early-release speed cut.
- **Collision and moving supports:** Sub-step so no step moves more than `40%` of body radius. Push bodies sideways off rejected slopes so step-up never climbs them. Step moving supports before riders, add support displacement once, and render both at the same interpolation fraction.
- **Camera:** Smooth follow axes with `1 - exp(-rate * dt)` so response is independent of frame rate. Snap on respawn or teleport and clear interpolation history.

See [systems-and-controls.md](systems-and-controls.md) for starting values, recovery tables, and co-op contracts.

## 3. Game Feel, Recovery, and Co-op

- **Hit-stop and shake:** Freeze the rules step for `40–50 ms` (light), `75–90 ms` (heavy), or `120 ms` (kill) without accumulating backlog; keep particles and HUD animating. Drive screen shake from squared trauma on smooth decaying noise, excluded from HUD and damage numbers.
- **Warnings and flash safety:** Use separate entry and exit hysteresis thresholds derived from incoming damage percentiles so alarms never flicker or fire only on lethal hits. Cap flashes at `2–3/s` and provide a steady reduced-motion alternative.
- **Recovery and atomic saves:** Aim for `~1 s` from defeat to control. Write saves to a sibling temp file, flush, read back to check, then swap while keeping the last good copy. Version saves, migrate on a copy, and keep damaged saves intact instead of silently starting a new game.
- **Scripted waits and co-op:** Offer hold-to-skip (`~0.9 s`, ignoring the first `~1 s`) with explicit completion/skip/timeout exits. For co-op, keep host authority, numbered inputs, bounded fair-evasion rewind, session-key seat reservation, and idempotent reward grants.

## 4. Playtest Hooks and Debug Isolation

Expose a small debug interface on `window.__MEERAI_STUDIO__`:

- `setCamera(preset)` — jump to named inspection views.
- `setQuality(tier)` — switch between `low`, `med`, and `high` budgets.
- `step(dtSec)` — advance simulation deterministically for captures and bot tests.
- `getState()` — return camera, quality tier, seed, elapsed time, draw calls, triangles, and gameplay state summary.

Load debug menus, jump-to-state checkpoints, and cheats behind a dev build flag so release builds ignore debug flags. Disable saving the moment a cheat or jump tool modifies run state.

## Verification

1. Add deterministic unit tests for a sub-frame tap, one press across multiple rules steps, focus loss while held, a slope just past the climb limit, a moving support at mismatched refresh rates, pause freeze longer than every cooldown, warning hysteresis, and corrupted save handling.
2. Run `studio-browser_probe` on desktop (`1280x720`) and mobile (`390x844`) following [playtest-rubric.md](playtest-rubric.md).
3. Report **measured** metrics (draw calls, triangles, frame times, state hash parity), **observed** captures, and **untested** hardware or human-feel questions.

## References

- [systems-and-controls.md](systems-and-controls.md) — detailed starting numbers for input buffers, movement kinematics, hit-stop, hysteresis, atomic saves, scripted-wait exits, and co-op rejoin contracts.
- [playtest-rubric.md](playtest-rubric.md) — smoke-test gates, quality-tier performance scorecard, browser probe checklist, and automated bot playtest protocol.
