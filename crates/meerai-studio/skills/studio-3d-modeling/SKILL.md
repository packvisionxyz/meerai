# Studio 3D Modeling and Procedural Assets

Build clean, game-ready and staging-ready 3D meshes procedurally in Three.js or through optional headless Blender (`bpy`) workflows.

## 1. Conventions and Coordinate Standards

- **Units and axes:** 1 unit = 1 meter, `+Y` up, `-Z` forward, right-handed coordinate frame.
- **Grounded pivots:** Place prop and character pivots at bottom center (`y = 0`) so placement and physics alignment stay consistent.
- **Naming:** Use snake_case names matching asset paths under `assets/models/` (for example `lantern_post.glb`).
- **Source as truth:** Keep procedural generators or `.blend` files authoritative; never hand-edit exported `.glb` binaries. Record source, tool, model/seed, license, parent, owner pick, and hash beside external or generated assets.

## 2. Procedural Three.js Pipeline (No External DCC Required)

1. **Block out in flat gray first:** Validate silhouette, thickness (window reveals, overhangs, arch undersides, sign backs), and functional variety before adding textures. Load [detail-and-props.md](detail-and-props.md) for street/building anatomy, close-up prop construction (baskets, wheels, barrels, awnings, fruit piles), and bevel ramps.
2. **Compose geometry:** Build forms from `LatheGeometry`, `ExtrudeGeometry` (with bevels), `TubeGeometry`, `Shape`, and merged `BufferGeometry` on integer snap grids (`1 m`, `2 m`, `4 m`).
3. **Compute normals cleanly:** Recompute smooth or creased normals explicitly; split sharp edges exceeding `35–45 deg` so specular highlights do not pillow.
4. **Calibrate materials:** Pack PBR materials within calibrated metallic/roughness ranges from [topology-and-pbr.md](topology-and-pbr.md).
5. **Export deterministically:** Run `bun` scripts with `GLTFExporter` (or `uv run` scripts under `.meerai/tmp/`) into `assets/models/`.
6. **Reference-image reconstruction:** When rebuilding a 2D concept or photo as procedural Three.js TypeScript, follow the 6-stage quality-gated pipeline in [img2threejs-workflow.md](img2threejs-workflow.md) and inspect both the reference and turntable PNGs with `code-read_file`.
7. **Precision CAD CLI (`sculta`):** For watertight hard-surface or mechanical `.glb`/`.obj`/`.step` parts, request the curated `sculta` binary via `studio_request_permission(kind: "binary", target: "sculta")` (or run `bunx sculta-3d`). Sculta is headless, pure Rust, and requires no MCP trust setup.
8. **Optional Blender bridge:** For hero sculpting or complex booleans, use optional Blender MCP or headless `bpy` scripts ([blender-bpy-bridge.md](blender-bpy-bridge.md)). On a single machine, run heavy GPU jobs (renders, bakes, generation) one at a time in a queue.

## Verification

1. Run `studio_inspect_3d` on every exported `.glb`/`.obj`/`.ply`/`.spz` to check node, mesh, material, animation, and splat counts against budgets.
2. Run `studio_capture_turntable` with `asset_id` to render 6-angle shaded PNGs into `studio/renders/`.
3. Check ground contact in code (not by eye alone), bevel catchlights, inverted normals, floating bases, and silhouette readability at play distance. For screenshot-only reviews, separate visible defects from unverified hypotheses without inventing counts or measurements.
4. Register verified meshes in TypeScript via `studio_apply_codegen`. Report asset provenance, triangle counts, and any contact or LOD gaps.

## References

- [detail-and-props.md](detail-and-props.md) — architectural reveals/eaves/arches/cobblestones, close-up hero prop recipes, multi-point sloped grounding, material bevel ramps, and screenshot-only discipline.
- [topology-and-pbr.md](topology-and-pbr.md) — quad flow, bevels, UV texel density, LOD budgets, and PBR ranges.
- [blender-bpy-bridge.md](blender-bpy-bridge.md) — optional headless Blender `bpy` exit-code/depsgraph/BVH guards, 5.2+ API shifts, modifier stack, and `.glb` export traps.
- [img2threejs-workflow.md](img2threejs-workflow.md) — 6-stage quality-gated pipeline for reconstructing a 2D reference image into editable procedural Three.js TypeScript.
