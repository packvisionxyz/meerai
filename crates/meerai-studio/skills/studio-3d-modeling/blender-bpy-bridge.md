# Optional Blender `bpy` Bridge

Use Blender only when connected as an optional MCP server (`blender`) or installed locally. Every Studio project must remain buildable without Blender. Run heavy GPU renders and bakes one at a time in a queue.

## 1. Non-Destructive Modifier Stack Order

1. `MIRROR` (with clipping enabled) for symmetrical assets.
2. `BOOLEAN` (`EXACT` solver) for clean hard-surface cutouts.
3. `BEVEL` (angle limit `30 deg`, 2 segments, Harden Normals).
4. `WEIGHTED_NORMAL` (keep sharp edges clean without heavy subdiv).
5. `SUBSURF` only on organic hero forms requiring smooth curvature.

## 2. Deterministic Headless `bpy` Scripting and Traps

- Always launch headless scripts with `--python-exit-code 1` so Python exceptions fail CI instead of silently exiting `0`:
  ```sh
  blender -b --factory-startup --python-exit-code 1 -P build.py
  ```
- Clear default cube, camera, and light before building scene geometry. Work on a copy of any untracked `.blend` file.
- Store parametric dimensions, part positions, and parent supports in a separate data file from the builder script so scale edits stay one-line diffs.
- Prefer `bpy.data` and `bmesh` (for example `bmesh.ops.transform` to bake scale directly into mesh data) over `bpy.ops.*`, which depend on active/selected UI context and fail unpredictably in background mode.
- **Stale transforms:** Call `bpy.context.view_layer.update()` after moving objects before reading `matrix_world`.
- **Evaluated geometry:** `obj.data` holds pre-modifier vertices. Read evaluated meshes via `bpy.context.evaluated_depsgraph_get()` (`obj.evaluated_get(depsgraph)`) and verify physical part contact with `mathutils.bvhtree.BVHTree.overlap` and `find_nearest`.
- **Headless Cycles GPU and motion blur:** Explicitly select the GPU compute device in headless Cycles preferences or renders silently run on CPU. Never park hidden objects at the world origin with motion blur enabled—they streak across the frame on the unhide cut.
- **Blender 5.2+ API shifts:** Use `animation_data.action_slot` instead of `action.fcurves.new`, `BLENDER_EEVEE` instead of `BLENDER_EEVEE_NEXT`, Principled BSDF `Emission Color` / `Specular IOR Level`, and `scene.compositing_node_group` instead of `scene.node_tree`.

## 3. glTF Export Checklist

- Run Smart UV Project with `island_margin=0.02` when baking procedural textures.
- Use `Principled BSDF` inputs directly (Base Color, Metallic, Roughness, Normal, Emission) so glTF exports losslessly. Procedural shader graphs, constraints, drivers, and physics sims do not export cleanly—bake or rebuild them in-engine.
- **Shape-key trap:** `export_apply=True` cannot apply modifiers to meshes with shape keys. Settle/apply modifiers before adding shape keys, or export those meshes separately.
- Export `.glb` with:
  - `export_format='GLB'`
  - `export_yup=True`
  - `export_apply=True` (when mesh has no shape keys)
  - `export_texcoords=True`, `export_normals=True`, `export_materials='EXPORT'`
- Inspect look-dev under **AgX** color management before exporting.

## 4. Post-Export Studio Verification

After exporting to `assets/models/<name>.glb`, run `studio_inspect_3d` and `studio_capture_turntable` so Studio indexes the asset and captures 6 verification angles under `studio/renders/`.
