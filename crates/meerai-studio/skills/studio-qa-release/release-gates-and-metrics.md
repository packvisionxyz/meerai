# Release Gates, Canvas-Pixel Metrics, and Static Hosting

## 1. Canvas-Pixel Health Heuristics

When inspecting captured screenshots automatically via Studio's built-in Rust oracle tools (`studio_browser_probe`, `studio_inspect_image`, `studio_compare_renders`, `studio_inspect_3d`, `studio_probe_shader`, `studio_inspect_audio`), check these signals to catch silent rendering and DSP failures:

| Metric | Healthy Range | Failure Signal | Likely Cause |
| --- | --- | --- | --- |
| Non-background pixel ratio | `>= 0.25` (hero view) | `< 0.05` | Camera aimed away, empty scene, or failed GLB load |
| Unique color bins (quantized) | `>= 24` | `<= 3` | Solid clear color, NaN bloom blackout, or unlit silhouette |
| Shannon color entropy | `>= 2.5 bits` | `< 0.8 bits` | Blank, blown-out white, or pitch-black frame |
| Luminance mean (`0..255`) | `35..200` | `< 12` or `> 245` | Broken exposure, double-gamma, or missing sky/lights |
| Edge density (Sobel gradient) | `>= 0.03` | `< 0.005` | Flat untextured frame or blurred/missing geometry |
| Flicker reversal hotspots (`burst_frames`) | `0` tiles > `0.5%` | Repeating tile reversals | Z-fighting, shimmering alpha, or unclamped temporal noise |
| Frame-time `p99` (`measure_frame_times_ms`) | `<= 1.1x` frame budget, `0` hitches | `> 1.1x` budget or hitch > `1.6x` budget and `p50` | GC stalls, shader compile stutter, or GPU overdraw |
| 2D sprite key residue (`studio-2d-sprites`) | `opaque_key_px == 0`, spill `<= 1%` | Residue `> 0` or spill `> 1%` | Drifted key or skipped edge unmix/despill |
| 2D pixel-art alpha & palette | `partial_alpha == 0`, `off_palette == 0` | Blended alpha or stray colors | Downscaled with bilinear instead of grid/majority snap |
| 2D animated loop seam | `decoded_seam <= 1.10x` source | Visible pop at loop wrap | Bad stride period, open GOP, or non-looped FX tail |

## 2. Static-Hosting, Packaging, and Indie Store Readiness

- Configure `base: './'` in `vite.config.ts` so relative `./assets/...` and `./wasm/...` URLs resolve under nested paths.
- Avoid hard-coded root paths like `/assets/models/hero.glb` (use `./assets/...` or Vite-resolved URLs).
- Confirm `dist/index.html` opens cleanly with zero external CDN runtime requirements for core gameplay.
- Exclude `studio/renders/`, `.meerai/`, and raw source `.blend`/`.psd` files from `dist/`.
- Verify release builds ignore debug launch flags, play audio cleanly, and contain zero unused placeholder data rows.
- Check UI across **three screen sizes** (small, common, large), run one fresh unguided review on the packaged build (label as self-check when solo), and test save migrations on **disposable copies of supported old saves** covering upgrade, interruption, repeat load, and rollback.
- **Web portals / Itch.io:** Keep initial download small, unlock Web Audio on first tap, recover from `webglcontextlost`, and respect portal rules on external links and ads.
- **Steam / Steam Deck:** Account for store review and coming-soon lead times, automate depots via `SteamCMD` VDFs, author distinct capsule art per ratio (never crop one image across all slots), wire Steam Input glyphs and per-OS Auto-Cloud paths, and meet Deck floors (`>= 9 px` text at `1280x800`, crisp sleep/wake, Proton check, zero external launchers).
- **Release & monetization hygiene:** Promote the exact QA-tested build (never rebuild), keep worldwide availability enabled (stores auto-hold regulated territories), supply reviewer unlocks/test accounts, verify age-rating territory status immediately after submission, compute net revenue after store fees and variable AI/server costs, avoid Day-0 paywalls, treat `unknown` entitlement as a third state beside `paid`/`free`, and keep refunds atomic without deleting lapsed subscriber progress.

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
