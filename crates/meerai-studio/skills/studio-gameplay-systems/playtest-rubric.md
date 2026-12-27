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

| Quality Tier | Target FPS | Draw Calls | Triangles | Shadow Map | Pixel Ratio Cap |
| --- | --- | --- | --- | --- | --- |
| `low` | `60` | `<= 60` | `<= 50k` | Off / `512` | `1.0` |
| `med` | `60` | `<= 150` | `<= 250k` | `1024` | `1.5` |
| `high` | `60` | `<= 300` | `<= 800k` | `2048` | `2.0` |

## 3. Desktop and Touch Browser Probe Checklist

Run `studio_browser_probe` against the loopback server (`http://127.0.0.1:<port>`) across both viewports:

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
