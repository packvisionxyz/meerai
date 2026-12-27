# Release Gates, Canvas-Pixel Metrics, and Static Hosting

## 1. Canvas-Pixel Health Heuristics

When inspecting captured screenshots automatically (via `studio_browser_probe`, `bun`, or `uv run` scripts under `.meerai/tmp/`), check these signals to catch silent rendering failures:

| Metric | Healthy Range | Failure Signal | Likely Cause |
| --- | --- | --- | --- |
| Non-background pixel ratio | `>= 0.25` (hero view) | `< 0.05` | Camera aimed away, empty scene, or failed GLB load |
| Unique color bins (quantized) | `>= 24` | `<= 3` | Solid clear color, NaN bloom blackout, or unlit silhouette |
| Shannon color entropy | `>= 2.5 bits` | `< 0.8 bits` | Blank, blown-out white, or pitch-black frame |
| Luminance mean (`0..255`) | `35..200` | `< 12` or `> 245` | Broken exposure, double-gamma, or missing sky/lights |
| Edge density (Sobel gradient) | `>= 0.03` | `< 0.005` | Flat untextured frame or blurred/missing geometry |
| Flicker reversal hotspots (`burst_frames`) | `0` tiles > `0.5%` | Repeating tile reversals | Z-fighting, shimmering alpha, or unclamped temporal noise |
| Frame-time `p99` (`measure_frame_times_ms`) | `<= 1.1x` frame budget, `0` hitches | `> 1.1x` budget or hitch > `1.6x` budget and `p50` | GC stalls, shader compile stutter, or GPU overdraw |

## 2. Static-Hosting and Packaging Checklist

- Configure `base: './'` in `vite.config.ts` so relative `./assets/...` and `./wasm/...` URLs resolve under nested paths.
- Avoid hard-coded root paths like `/assets/models/hero.glb` (use `./assets/...` or Vite-resolved URLs).
- Confirm `dist/index.html` opens cleanly with zero external CDN runtime requirements for core gameplay.
- Exclude `studio/renders/`, `.meerai/`, and raw source `.blend`/`.psd` files from `dist/`.
- Verify release builds ignore debug launch flags and contain zero unused placeholder data rows.

## 3. Visual-Regression Baseline Protocol

- Save deterministic reference captures with fixed `?seed=42&cam=<preset>&quality=med` at `1280x720` and `390x844`.
- Re-capture after lighting, shader, UI, or dependency upgrades and compare pixel diff heatmaps (Studio Review diff view).
- Flag intentional art-direction updates explicitly before overwriting baselines.

## 4. Release Sign-Off Report Template

Include in the final Change Request handoff note:

- **Build:** command, exit status, total `dist/` size, largest JS chunk, build id.
- **Probe:** desktop and mobile screenshot paths under `studio/renders/`, console error count (`0`), failed request count (`0`).
- **Metrics:** non-bg ratio, luminance mean, entropy, draw calls, triangles, `p50`/`p95`/`p99`/worst frame time, hitch count.
- **Playtest:** seed, ticks executed, state transitions verified (`title -> playing -> paused -> gameover -> title`), save-corruption check.
- **Open pins and gaps:** remaining `studio_create_review` items (`0` blockers) and any untested devices or human checks.
