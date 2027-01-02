# Studio 3D Debug and Performance Profiler

Diagnose rendering failures, input and resize defects, NaN shader blackouts, memory leaks, first-use hitches, and frame-time bottlenecks in Three.js and WebGL/WebGPU apps.

## 1. Triage Order (Fix Root Causes First)

1. **Runtime and console errors:** Check uncaught exceptions, rejected asset fetches (`404`/`500`), WebGL/WebGPU validation errors, and shader compile logs via `studio-browser_probe`.
2. **Blank canvas / black screen:** Check non-zero CSS and buffer size, camera `near`/`far` planes, look-at target, light intensity, and tone-mapping exposure.
3. **HDR bloom NaN blackout:** Guard every shader `pow(max(x, 0.0), p)`, `normalize(v)` (non-zero length check), `sqrt(max(x, 0.0))`, and division by `max(denom, 1e-5)` so one `NaN` pixel cannot wipe out a bloom mip chain.
4. **Resize and DPR drift:** Observe the canvas with `ResizeObserver` using `device-pixel-content-box` to avoid fractional-DPR blur and catch monitor/zoom changes. Update camera aspect, `updateProjectionMatrix()`, renderer size, and composer render targets together at native physical pixels.
5. **Input and mobile defects:** Check pointer-lock recovery, key-up cleanup on window `blur`, `touch-action: none`, and passive-false wheel handlers.
6. **Animation and skinning:** Check bone names/axes, `SkeletonUtils.clone` per character instance, and `frustumCulled` bounds on animated skinned meshes.

## 2. Native Resolution and Real Optimization

Draw the scene and UI at the display's native pixels. Treat resolution reduction as a diagnostic probe, not a default performance fix:

- Use a brief temporary resolution drop only to separate pixel-bound bottlenecks (overdraw, heavy fragment shaders, post-processing) from CPU/geometry bottlenecks, then restore native pixels.
- Optimize real causes first: instancing, LODs, shadow frustum tightening, fewer full-screen passes, zero per-frame allocations, and shader warm-up. Only bloom, blur, ambient occlusion, and volumetric fog should use smaller buffers when free of visible halos.
- On static or idle screens, verify zero unnecessary frames are submitted so mobile devices stay cool and quiet.

## 3. Profiling, Warm-up, and Adaptive Quality

Measure before and after every change with no other heavy GPU work running:

- Record `renderer.info.render.calls`, `triangles`, and `renderer.info.memory.{geometries,textures}` across `load -> play -> restart -> play` (must stabilize, never climb).
- Measure frame intervals via `studio-browser_probe` (`measure_frame_times_ms`, `target_fps`). Inspect median, `p95`, `p99`, worst frame, and consecutive missed frames—a single 1-in-100 spike escapes nearest-rank `p99`.
- Warm up shader passes and draw a few meshes per frame to a scratch target behind the title screen. Compare the same action cold vs warm to catch first-use hitches.
- Derive adaptive-quality thresholds from detected display refresh (`1000 / Hz`) with separate step-down and recovery margins and a settle cooldown so scenes do not oscillate. See [diagnostics-and-budgets.md](diagnostics-and-budgets.md) for the full state machine and silent-downscaler audit list.

See [diagnostics-and-budgets.md](diagnostics-and-budgets.md) for symptom-to-fix matrices, draw-call audits, and bundle checks.

## Verification

1. Capture matched before/after renders into `studio/renders/` proving visual quality held at native resolution.
2. Report hardware/GPU name, resolution rendered, before/after `p50`/`p95`/`p99`/worst frame times, hitch count, draw calls, triangles, and memory deltas across restarts.
3. File unresolved blockers with `studio-create_review` and note untested target devices explicitly.

## References

- [diagnostics-and-budgets.md](diagnostics-and-budgets.md) — symptom-to-cause matrix, cold/warm hitch triage, draw-call/memory audit checklist, and production bundle hygiene.
