# Studio QA & Release Verification

Run reproducible visual, functional, responsive, and build-packaging gates before shipping a Three.js game, spatial experience, or web app.

## 1. Release Verification Sequence

1. **Clean production build:** Run `bun run build` (`bun` is on `PATH`; request it with `studio_request_permission(kind: "binary", target: "bun")` if missing) with zero TypeScript or bundler errors. Verify relative asset paths (`base: './'` in Vite) so static sub-path hosting works without `404`s.
2. **Bundle & asset check:** Confirm no missing textures, GLBs, WASM files, or oversized accidental dev dependencies inside `dist/`.
3. **Browser smoke probe (`studio_browser_probe`):** Serve the **built** `dist/` output on loopback (`http://127.0.0.1:<port>`), capture screenshots at desktop (`1280x720`, `device_scale_factor: 1`) and mobile (`390x844`, `mobile: true`, `device_scale_factor: 2`), and assert zero console errors, zero uncaught exceptions, and zero failed network requests.
4. **Temporal flicker & frame-time check:** Pass `burst_frames: 12` to detect pixel flicker reversals and tile pops (LOD swaps), and `measure_frame_times_ms: 1500` with `target_fps: 60` to grade `p99_ms`, `1% low FPS`, and hitches.
5. **Canvas-pixel health check:** Verify rendered frames are not blank, solid-color, or washed out by measuring non-background variance, color entropy, and edge density (`release-gates-and-metrics.md`).
6. **Deterministic bot playtest:** Drive `window.__MEERAI_STUDIO__.step(1/60)` with a fixed `?seed=<n>`, assert movement/collision/scoring/pause/restart transitions, and confirm identical state hashes across two identical runs.
7. **Visual baseline review:** Store approved hero frames under `studio/renders/baseline/` and file anchored review pins via `studio_create_review` for any visual regression or blocker before release sign-off.

## 2. Evidence & Coverage Rules

- Separate what was **measured** (from tool runs), **observed** (seen in renders), and **assumed**. Report any skipped or failed probe as a coverage gap instead of a pass.
- For fixed enumerable QA sweeps (routes, screens, assets, or shaders), prove count-in equals count-out rather than sampling.

## 3. Hard Fail Conditions (Block Release)

- Any uncaught JS exception, rejected promise, or WebGL/WebGPU validation error.
- Blank canvas, solid-black bloom blackout, or near-zero color entropy on title/hero screen.
- Missing asset (`404`) when loading from built `dist/` under a sub-path.
- Clipped HUD controls or horizontal scroll overflow on `390x844` mobile viewport.
- Memory/geometry count climbing across repeated restart cycles.

Load `release-gates-and-metrics.md` for canvas-pixel heuristics, static-hosting checks, and sign-off report format.
