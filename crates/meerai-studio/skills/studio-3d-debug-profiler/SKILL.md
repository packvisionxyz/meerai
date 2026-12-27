# Studio 3D Debug & Performance Profiler

Diagnose rendering failures, input/resize defects, NaN shader blackouts, memory leaks, and frame-time bottlenecks in Three.js and WebGL/WebGPU apps.

## 1. Triage Order (Fix Root Causes First)

1. **Runtime & console errors:** Check uncaught exceptions, rejected asset fetches (`404`/`500`), WebGL/WebGPU validation errors, and shader compile logs via `studio_browser_probe`.
2. **Blank canvas / black screen:** Verify canvas non-zero CSS/buffer size, camera `near`/`far` planes, look-at target, light intensity, and renderer tone-mapping/exposure.
3. **HDR bloom NaN blackout:** Guard every shader `pow(max(x, 0.0), p)`, `normalize(v)` (non-zero length check), `sqrt(max(x, 0.0))`, and division by `max(denom, 1e-5)` so one `NaN` pixel never wipes out an entire bloom mip chain.
4. **Resize & DPR drift:** Handle `ResizeObserver` / `resize` cleanly—update camera aspect, `updateProjectionMatrix()`, renderer size, and composer/post-processing render target dimensions at capped DPR (`<= 2.0`).
5. **Input & mobile defects:** Verify pointer-lock cancellation recovery, key-up cleanup on window `blur`, `touch-action: none`, and passive-false wheel handlers.
6. **Animation retargeting & skinning:** Confirm matching bone names/axes, `SkeletonUtils.clone` per character instance, and valid `frustumCulled` bounds on animated skinned meshes.

## 2. Quantitative Profiling (`renderer.info`)

Measure before and after every optimization inside `window.__MEERAI_STUDIO__.getState()`:

- `renderer.info.render.calls` (draw calls) and `triangles`.
- `renderer.info.memory.geometries` and `textures` across scene load -> play -> restart -> play cycles (must stabilize, never climb monotonically).
- Frame-time pacing via `studio_browser_probe` (`measure_frame_times_ms`, `target_fps`): judge `p99_ms`, `1% low FPS`, and hitch count rather than average FPS alone.
- Shader/post-processing pass count, shadow-map resolution, and pixel ratio.
- Production bundle size (`bun run build` chunk audit for accidental large imports or un-tree-shaken libraries).

## 3. Verification

Load `diagnostics-and-budgets.md` for symptom-to-fix tables, GPU/memory audit scripts, and optimization priorities. Capture before/after evidence into `studio/renders/` and log unresolved blockers with `studio_create_review`.
