# Gameplay QA and Playtest Rubric

Score playable Three.js and 2D web game builds against these gates before moving a Change Request to `in_review`.

## 1. Smoke-Test Gates

- **Zero runtime errors:** Zero uncaught exceptions, rejected promises, or WebGL/WebGPU validation errors across load, play, pause, and restart.
- **First-frame readiness:** Title or hero scene renders within target budget with no blank canvas or missing assets.
- **State transitions:** `title -> playing -> paused -> playing -> gameover -> title` complete cleanly with zero leaked listeners or duplicate entities.
- **Deterministic replay:** Two runs with identical `?seed=<n>` and identical `step(dtSec)` sequences produce matching positions and scores.
- **Resource hygiene:** Repeated restarts and scene switches show stable geometry and texture counts with zero unbounded growth.
- **Debug isolation:** Release builds ignore debug URL flags and omit dev menus; any debug jump or cheat disables saving and marks the run ineligible for leaderboards.

## 2. Performance Scorecard (1080p Reference)

| Quality Tier | Target FPS | Draw Calls | Triangles | Shadow Map | Render Resolution |
| --- | --- | --- | --- | --- | --- |
| `low` | `60` | `<= 60` | `<= 50k` | Off / `512` | Native physical pixels |
| `med` | `60` | `<= 150` | `<= 250k` | `1024` | Native physical pixels |
| `high` | `60` | `<= 300` | `<= 800k` | `2048` | Native physical pixels |

Keep scene and UI at native physical pixels across all tiers (matching `studio-3d-debug-profiler`; integer-scaled pixel art is the sole exception). Adjust passes, shadows, LODs, and refresh pacing before ever touching pixel scale.

## 3. Desktop and Touch Browser Probe Checklist

Run `studio_browser_probe` with `static_dir: "dist"` (or `url` if a loopback server is already running) across both viewports:

- **Desktop (`1280x720`):** HUD legibility, keyboard controls, pause/resume shortcut, and canvas aspect framing.
- **Mobile / Touch (`390x844`):** Touch controls reachable (`>= 44x44 pt` iOS / `48x48 dp` Android), zero horizontal overflow, and readable typography.
- **WebGL and console:** Zero console errors and zero failed local asset requests (`404`/`500`).

## 4. Automated Bot Playtest Protocol

1. Boot the app with `?seed=42&cam=hero&quality=med`.
2. Start play and capture initial HUD and world frames into `studio/renders/`.
3. Drive synthetic movement and action inputs across fixed `step(1 / 60)` intervals for 300–600 ticks.
4. Assert position updates, collision boundaries (no floor/wall tunneling), and score/state transitions.
5. Check feel cues trigger on impacts (hitstop duration, VFX spawn, audio bank event).
6. Trigger pause, resume, and restart; confirm rules timers freeze while paused and state resets cleanly on restart.
7. Run a quick jump-to-state check from a clean profile and from a checkpoint save, then verify both match on reset.
8. Log draw calls, triangles, and frame times from `window.__MEERAI_STUDIO__.getState()` against the scorecard above.

## 5. Three-Bot Taxonomy, Life Disruptions, and Human Playtests

- **Three-bot taxonomy:** Run a **random bot** (crashes and dead ends), a **greedy bot** (dominant strategies), and a **careful bot** (finishability). Judge balance from their spread; never tune gameplay to beat or flatter a bot.
- **Life-disruption matrix:** Test incoming interrupt/call, sleep/wake, dropped network, pulled controller, full disk, system clock jump, and updating over an older save.
- **Five-person silent playtest:** Watch five newcomers silently with zero hints. Trust actions over words and reported problems over suggested fixes. Close with one question: "Would you play again now?"
- **Release-build checks:** Verify audio actually plays in the packaged release build (bundlers silently drop sound files). Expose `?t=<seconds>` deterministic seek and clay/wireframe debug pass toggles behind dev flags.

## 6. Content-Driven Debug Tool Registry and Drop-Off Hygiene

- **Typed registry:** Auto-build debug tools (`place`, `button`, `toggle`, `slider`, `choice`) from content tables with stable IDs/groups and idempotent hot-reload registration. Wrap the step function so cheat-triggered events reach UI/VFX/audio without polluting rules. Snapshot before/after each tool; reset-to-defaults preserves bindings and the current run.
- **Debug-tool invariants:** Test that every content item has a tool and that running each tool from multiple starts survives serialize/deserialize in memory with nothing inside a wall.
- **Bot-generated checkpoints:** Let a seeded bot produce real checkpoint saves for jump-to-state; regenerate on content edits and fail on stale saves.
- **Debug clock and impairment:** Support pause, time scale, single fixed step, step-by-seconds, stalled-frame step drop (when no frame draws for a few seconds), collision/danger overlays, and delay/jitter/loss simulation.
- **Privacy-safe tester reports and drop-off math:** Offer an opt-in preview+copy report (section time, deaths, help shown, bounded transitions, expected outcome, tester notes) stripping account IDs, chat, credentials, raw inputs, and personal paths. Compute drop-off using **players who reached the area** as the denominator over equal windows, separate quitting/crashing/completing/idle/returning, treat censored sessions as unknown, and never claim a fix from a drop-off chart alone.
