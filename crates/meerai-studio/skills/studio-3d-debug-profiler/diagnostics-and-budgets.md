# 3D Diagnostics, Memory Audits, and Optimization Budgets

## 1. Fast Symptom-to-Cause Matrix

| Symptom | Most Likely Cause | Immediate Fix |
| --- | --- | --- |
| Entire frame flashes solid black with bloom on | `NaN` or `Infinity` propagating through bloom mip chain | Clamp HDR output (`clamp(col, 0.0, 32.0)`), guard `pow`/`sqrt`/`normalize`/divides in shaders. |
| Blank canvas with zero JS errors | Zero-height container, camera inside mesh, or context lost | Assert `canvas.clientWidth > 0 && clientHeight > 0`; listen for `webglcontextlost`. |
| Blurry or clipped render after window resize | Missing composer resize or stale DPR | Resize renderer and every `EffectComposer`/render target together at native pixels. |
| Smooth average FPS but visible hitches | GC spikes, shader compile, texture upload, or queued GPU stall | Inspect worst interval and consecutive misses; hoist scratch vectors; warm shaders behind title. |
| First cast of an effect freezes briefly | Cold shader compilation or first-frame upload | Precompile passes and draw scratch warm-up frames during load; test cold vs warm start twice. |
| Player keeps moving after Alt-Tab | `keydown` set state without `blur` reset | Clear active input map on `window` `blur` and `visibilitychange`. |
| Cloned characters share one pose | Used `gltf.scene.clone(true)` on `SkinnedMesh` | Switch to `SkeletonUtils.clone(gltf.scene)` so each entity owns its skeleton. |
| Growing VRAM on level reload | Undisposed geometries, materials, textures, or PMREM targets | Traverse removed groups and call `.dispose()` on all owned GPU resources. |
| Pixel-bound uncertainty | Unclear whether GPU fragment or CPU/draw calls dominate | Briefly halve render scale as a probe only; if speed jumps, cut overdraw/passes, then restore native. |

## 2. Draw-Call, Memory, and Idle Checklist

- **Merge static geometry:** Combine repeated static props sharing a material (`BufferGeometryUtils.mergeGeometries`).
- **Instance scatter:** Replace hundreds of individual grass/rock/tree meshes with `InstancedMesh` (one draw call per species/material).
- **Texture sizing:** Keep web/mobile diffuse/ORM maps `512–1024 px` (`2048 px` max for hero closeups); share a single packed noise atlas across VFX.
- **Shadow cost:** Disable `castShadow` on small clutter, particles, and distant LODs; tighten shadow camera bounds to the active play area.
- **Post-processing budget:** Prefer `HalfFloatType` render targets; disable expensive DOF/AO passes on `low` tier.
- **Thermal and idle check:** Run a 5-minute active scene and a 5-minute idle/background check on real mobile hardware (unplugged, fixed brightness); confirm timers, audio, and renders quiet when hidden or static.

## 3. Native-Resolution Downscaler Audit

Audit these common silent downscalers before blaming shaders or geometry for blur:

- `Math.min(devicePixelRatio, 2)` or fixed `pixelRatio = 1` caps.
- Three.js omitting `renderer.setPixelRatio(window.devicePixelRatio)` (defaults to `1x`).
- React Three Fiber `<Canvas>` default `dpr={[1, 2]}` or `<AdaptiveDpr>` / `PerformanceMonitor` lowering pixel ratio silently.
- Babylon.js missing `engine.setHardwareScalingLevel(1 / window.devicePixelRatio)`.
- PixiJS omitting `resolution: window.devicePixelRatio, autoDensity: true`.
- PlayCanvas `maxPixelRatio` caps or undersized `EffectComposer` / post-processing render targets.
- Use `ResizeObserver` with `device-pixel-content-box` for exact native pixel dimensions. Pixel-art games keep the small internal canvas integer-scaled and mark it intentionally (`native-res-ok: pixel art`) while rendering crisp UI/text at native pixels.

## 4. Adaptive-Quality State Machine (Native-Resolution First)

Drive quality tiers, post-passes, shadows, and refresh pacing before ever touching pixel scale:

- **Initial tier call:** Skip the first `~1 s` of startup, take the median frame time over the next `3 s`, and derive thresholds from detected display refresh (estimate from median frame gap, snap to standard rates, ignore gaps `> 250 ms`). Example pitfall: a fixed `21 ms` threshold clears `100 Hz` half-rate (`20 ms`) but collides with `90 Hz` half-rate (`~22.2 ms`).
- **Area-scoped hysteresis:** Inside an area, only step **down** (`> 10%` late frames in a `1 s` window or `~8` consecutive late frames). Attempt one step **up** only on entering a new area, at most twice.
- **Settle and failure cap:** Wait `~600 ms` settle cooldown after every change, and cap below any tier that failed twice.
- **High-refresh displays (`> 90 Hz`):** Try half-rate pacing before cutting visual quality, retrying full rate after a growing number of clean windows so one hitch cannot pin half-rate.
- **Verification hooks:** Add a slow-machine toggle (burns fixed time per frame) to exercise the controller, log draw calls and triangles per asset class before/after every asset edit, and unit-test the controller on recorded frame sequences with one isolated hitch plus dense-to-light transitions. Report sample size, percentile convention, presented frame intervals (vs CPU submission), and startup/memory cost moved by warm-up.

## 5. Production Bundle Hygiene

- Check build output sizes after `bun run build` (`dist/assets/*.js`).
- Keep unused Three.js addons, debug GUIs, and dev-only harnesses out of the main entry chunk (use dynamic `import()` behind dev build flags).
- Ensure WASM physics/decoder assets load cleanly with relative paths (`base: './'`) under static hosting.
