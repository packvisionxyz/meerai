# Gameplay QA and Playtest Rubric

Score playable Three.js and 2D web game builds against these measurable gates before moving a Change Request to `in_review`.

## 1. Smoke-Test Gates (Must Pass)

- **Zero runtime errors:** Zero uncaught exceptions, rejected promises, or WebGL/WebGPU validation errors during load, play, pause, and restart.
- **First-frame readiness:** Title or hero scene renders within target budget with no blank canvas or missing assets.
- **State transitions:** `title -> playing -> paused -> playing -> gameover -> title` complete cleanly with no leaked listeners or duplicate entities.
- **Deterministic replay:** Two runs with identical `?seed=<n>` and identical `step(dtSec)` sequences produce matching positions and scores.
- **Resource hygiene:** Repeatedly restarting or switching scenes shows stable geometry/texture counts (no unbounded disposal leaks).

## 2. Performance Scorecard (1080p Reference)

| Quality Tier | Target FPS | Draw Calls | Triangles | Shadow Map | Pixel Ratio Cap |
| --- | --- | --- | --- | --- | --- |
| `low` | `60` | `<= 60` | `<= 50k` | Off / `512` | `1.0` |
| `med` | `60` | `<= 150` | `<= 250k` | `1024` | `1.5` |
| `high` | `60` | `<= 300` | `<= 800k` | `2048` | `2.0` |

## 3. Desktop & Touch Browser Probe Checklist

Run `studio_browser_probe` against the loopback dev server (`http://127.0.0.1:<port>`) across both viewports:

- **Desktop (`1280x720`):** Confirm HUD legibility, keyboard controls, pause/resume shortcut, and canvas aspect framing.
- **Mobile / Touch (`390x844`):** Confirm touch controls remain reachable (`>= 44x44` hit targets), zero horizontal overflow, and readable typography.
- **WebGL/Console:** Assert zero console errors and zero failed local asset requests (`404`/`500`).

## 4. Automated Bot Playtest Protocol

1. Boot the app with `?seed=42&cam=hero&quality=med`.
2. Start play, capture initial HUD and world frame into `studio/renders/`.
3. Drive synthetic movement/action inputs across fixed `step(1 / 60)` intervals for 300–600 ticks.
4. Assert position changes, collision boundaries hold (no floor/wall tunneling), and score/state updates respond to events.
5. Verify juice/feel cues trigger on impacts (hitstop duration, VFX spawn, audio bank event).
6. Trigger pause, resume, and restart; verify timers freeze while paused and state resets cleanly on restart.
7. Log draw calls and triangles from `window.__MEERAI_STUDIO__.getState()` against the scorecard above.
