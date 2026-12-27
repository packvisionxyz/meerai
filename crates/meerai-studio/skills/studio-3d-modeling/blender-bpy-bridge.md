# Optional Blender `bpy` Bridge

Use Blender only when connected as an optional MCP server (`blender`) or installed locally. Every Studio project must remain buildable without Blender. Run heavy GPU renders and bakes one at a time in a queue.

## 1. Non-Destructive Modifier Stack Order

1. `MIRROR` (with clipping enabled) for symmetrical assets.
2. `BOOLEAN` (`EXACT` solver) for clean hard-surface cutouts.
3. `BEVEL` (angle limit `30 deg`, 2 segments, Harden Normals).
4. `WEIGHTED_NORMAL` (keep sharp edges clean without heavy subdiv).
5. `SUBSURF` only on organic hero forms requiring smooth curvature.

## 2. Deterministic Headless `bpy` Export Checklist

- Clear default cube, camera, and light before building scene geometry.
- Work on a copy of any `.blend` file not tracked in version control.
- Apply object scale (`bpy.ops.object.transform_apply(scale=True)`) before bevels, UV unwrap, or physics export.
- Run Smart UV Project with `island_margin=0.02` when baking procedural textures.
- Use `Principled BSDF` inputs directly (Base Color, Metallic, Roughness, Normal, Emission) so glTF exports losslessly.
- Export `.glb` with:
  - `export_format='GLB'`
  - `export_yup=True`
  - `export_apply=True` (apply modifiers)
  - `export_texcoords=True`, `export_normals=True`, `export_materials='EXPORT'`
- Inspect look-dev under **AgX** color management before exporting.

## 3. Post-Export Studio Verification

After exporting to `assets/models/<name>.glb`, run `studio_inspect_3d` and `studio_capture_turntable` so Studio indexes the asset and captures 6 verification angles under `studio/renders/`.
