# Studio 3D Modeling & Procedural Assets

Build clean, game-ready and staging-ready 3D meshes procedurally in Three.js or via optional headless Blender (`bpy`) MCP workflows.

## 1. Conventions & Coordinate Standards

- **Units & axes:** 1 unit = 1 meter, `+Y` up, `-Z` forward, right-handed coordinate frame.
- **Grounded pivots:** Place prop and character pivots at bottom center (`y = 0`) so placement and physics alignment stay trivial.
- **Naming:** Use snake_case names matching asset paths under `assets/models/` (for example `lantern_post.glb`).
- **Modular kits:** Build architectural pieces on integer snap grids (`1 m`, `2 m`, `4 m`) with shared trim textures.

## 2. Procedural Three.js Pipeline (No External DCC Required)

1. Compose silhouettes from `LatheGeometry`, `ExtrudeGeometry` (with bevels), `TubeGeometry`, `Shape`, and merged `BufferGeometry`.
2. Recompute smooth or creased normals explicitly; split sharp edges exceeding `35–45 deg` so specular highlights never pillow.
3. Pack PBR materials with calibrated metallic/roughness ranges (`topology-and-pbr.md`).
4. Export deterministic `.glb` binaries via `bun` scripts using `GLTFExporter` (or `uv run` Python scripts under `.meerai/tmp/`) into `assets/models/`.
5. For hero assets needing sculpting or complex booleans, delegate to optional Blender MCP or headless `bpy` scripts (`blender-bpy-bridge.md`).

## 3. Inspection & Multi-Angle Verification

1. Run `studio_inspect_3d` on every exported `.glb`/`.obj`/`.ply`/`.spz` to verify node, mesh, material, animation, and splat counts against project budgets.
2. Run `studio_capture_turntable` with `asset_id` to render 6-angle shaded mesh PNGs into `studio/renders/`.
3. Inspect silhouette readability, bevel catchlights, inverted normals, floating bases, and grounding contact shadows.
4. Register verified meshes in TypeScript via `studio_apply_codegen`.

## References

- `topology-and-pbr.md` — quad flow, bevels, UV texel density, LOD budgets, and PBR ranges.
- `blender-bpy-bridge.md` — optional Blender `bpy` modifier, boolean, UV, and `.glb` export patterns.
