# 3D Diagnostics, Memory Audits & Optimization Budgets

## 1. Fast Symptom-to-Cause Matrix

| Symptom | Most Likely Cause | Immediate Fix |
| --- | --- | --- |
| Entire frame flashes solid black with bloom on | `NaN` or `Infinity` propagating through bloom mip chain | Clamp HDR output (`clamp(col, 0.0, 32.0)`), guard `pow`/`sqrt`/`normalize`/divides in shaders. |
| Blank canvas with zero JS errors | Zero-height container, camera inside mesh, or context lost | Assert `canvas.clientWidth > 0 && clientHeight > 0`; listen for `webglcontextlost`. |
| Blurry or clipped render after window resize | Missing composer resize or unclamped/stale DPR | Resize renderer AND every `EffectComposer`/render target; cap DPR per quality tier. |
| Player keeps moving after Alt-Tab | `keydown` set state without `blur` reset | Clear active input map on `window` `blur` and `visibilitychange`. |
| Cloned characters share one pose | Used `gltf.scene.clone(true)` on `SkinnedMesh` | Switch to `SkeletonUtils.clone(gltf.scene)` so each entity owns its skeleton. |
| Stutter every few seconds | GC spikes from per-frame `new THREE.Vector3()` allocations | Hoist scratch vectors/quaternions/matrices to module or class fields. |
| Growing VRAM on level reload | Undisposed geometries, materials, textures, or PMREM targets | Traverse removed groups and call `.dispose()` on all owned GPU resources. |

## 2. Draw-Call & Memory Audit Checklist

- **Merge static geometry:** Combine repeated static props sharing a material (`BufferGeometryUtils.mergeGeometries`).
- **Instance scatter:** Replace hundreds of individual grass/rock/tree meshes with `InstancedMesh` (one draw call per species/material).
- **Texture sizing:** Keep mobile/web diffuse/ORM maps `512–1024 px` (`2048 px` max for hero closeups); reuse a single packed noise atlas across VFX.
- **Shadow cost:** Disable `castShadow` on small ground clutter, particles, and distant LODs; tighten shadow camera bounds to the active play area.
- **Post-processing budget:** Prefer `HalfFloatType` render targets; disable expensive DOF/AO passes on `low` quality tier.

## 3. Production Bundle Hygiene

- Check build output sizes after `bun run build` (`dist/assets/*.js`).
- Keep unused Three.js addons, debug GUIs, and dev-only test harnesses out of the main entry chunk (use dynamic `import()` for optional debug panels).
- Ensure WASM physics/decoder assets load cleanly with relative paths (`base: './'`) under static hosting.
