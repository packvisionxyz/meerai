# Studio 3D Modeling and Procedural Assets

Build clean, game-ready and staging-ready 3D meshes across Three.js, Rust `wgpu`, C99 WebGL2, headless Blender (`bpy`), `sculta`, or AI-generated `.glb` workflows.

## 1. Conventions and Coordinate Standards

- **Units and axes:** 1 unit = 1 meter, `+Y` up, `-Z` forward, right-handed coordinate frame.
- **Grounded pivots:** Place prop and character pivots at bottom center (`y = 0`) so placement and physics alignment stay consistent.
- **Naming:** Use snake_case names matching asset paths under `assets/models/` (for example `lantern_post.glb`).
- **Source as truth:** Keep procedural generators or `.blend` files authoritative; never hand-edit exported `.glb` binaries. Record source, tool, model/seed, license, parent, owner pick, and hash beside external or generated assets.

## 2. Representation and Reference Lock

- **Reference lock first:** Lock `1–3` concept images or blueprints in `assets/concepts/` (and a 5-color palette) before writing geometry.
- **Prefer high-level tools over raw vertex arrays:** Default to parametric modeling—`studio-build_rigged_glb` (for bound bones, blended weights, and procedural clips), headless Blender `bpy` modifiers ([blender-bpy-bridge.md](blender-bpy-bridge.md)), `sculta` CAD CLI (`studio-request_permission(kind: "binary", target: "sculta")` or `bunx sculta-3d`), Three.js `LatheGeometry`/`ExtrudeGeometry`/`TubeGeometry`, or `studio-generate_media(modality: "3d")` remeshed to `.glb`. Avoid hand-typing raw `Vec<Vertex>` triangle buffers for hero or organic assets unless `CONSTITUTION.md` strictly forbids external asset files.

## 3. 3-Scale Silhouette and Ground Continuity Grammar

- **3-scale shape hierarchy:** Every hero asset needs **primary mass (~70%)**, **secondary structural breakup (~20%)** (overhangs, recesses, eaves, bevels, trim bands), and **tertiary accents (~10%)** (sills, vents, fasteners, lanterns, signage). Reject bare single-primitive placeholders (one sphere on one cylinder for trees, plain boxes, flat-shaded icosphere clouds).
- **Real opening depth:** Recess windows, doors, and panels into real jambs, lintels, and projecting sills; never stack coplanar decal quads `0.002` units over walls.
- **Organic clusters:** Build foliage, clouds, and rocks from multi-lobe smooth overlapping clusters or layered soft forms with consistent normals, never single faceted spheres.
- **Ground continuity:** Seat background buildings, trees, and props on a continuous ground plane or terrain apron fading into horizon fog—never leave props floating over sky.

## 4. Procedural Three.js Pipeline (No External DCC Required)

1. **Block out in flat gray first:** Validate silhouette, thickness (window reveals, overhangs, arch undersides, sign backs), and functional variety before adding textures. Load [detail-and-props.md](detail-and-props.md) for street/building anatomy, close-up prop construction, and bevel ramps.
2. **Compose geometry:** Build forms from `LatheGeometry`, `ExtrudeGeometry` (with bevels), `TubeGeometry`, `Shape`, and merged `BufferGeometry` on integer snap grids (`1 m`, `2 m`, `4 m`).
3. **Compute normals cleanly:** Recompute smooth or creased normals explicitly; split sharp edges exceeding `35–45 deg` so specular highlights do not pillow.
4. **Calibrate materials:** Pack PBR materials within calibrated metallic/roughness ranges from [topology-and-pbr.md](topology-and-pbr.md).
5. **Export deterministically:** Run `bun` scripts with `GLTFExporter` (or `uv run` scripts under `.meerai/tmp/`) into `assets/models/`.
6. **Reference-image reconstruction:** When rebuilding a 2D concept or photo as procedural Three.js TypeScript, follow the 6-stage quality-gated pipeline in [img2threejs-workflow.md](img2threejs-workflow.md) and inspect both the reference and turntable PNGs with `studio-inspect_image` or `studio-compare_renders`.
7. **Single-GPU queue:** On a single machine, run heavy GPU jobs (renders, bakes, generation) one at a time in a queue.

## 5. Authoring RITL and Per-Asset Turntable Sign-Off

- Inspect every hero asset in isolation before placing it in the scene using `studio-inspect_3d(render_contact_sheet: true, render_mode: "beauty"|"clay"|"wireframe")` and `studio-capture_turntable`.
- Compare renders side by side against `assets/concepts/` via `studio-compare_renders`. Fix silhouette, contact, or z-fighting defects first and run `1–3` self-critique refinement passes before opening a CR.

## Verification

1. Run `studio-inspect_3d` on every exported `.glb`/`.obj`/`.ply`/`.spz` to check triangle counts, geometry health, bounds, normals, and animation clips against budgets.
2. Run `studio-capture_turntable` with `asset_id` to inspect 6-angle shaded contact sheets (`beauty`, `clay`, `wireframe`) in `studio/renders/`.
3. Confirm ground contact in code (not by eye alone), bevel catchlights, zero inverted normals or coplanar z-fighting, 3-scale silhouette readability, and continuous background grounding. For screenshot-only reviews, separate visible defects from unverified hypotheses without inventing counts.
4. Register verified meshes via `studio-apply_codegen` (or Rust `gltf` loader). Report asset provenance, triangle counts, refinement passes, and any contact or LOD gaps.

## References

- [detail-and-props.md](detail-and-props.md) — architectural reveals/eaves/arches/cobblestones, close-up hero prop recipes, multi-point sloped grounding, material bevel ramps, and screenshot-only discipline.
- [topology-and-pbr.md](topology-and-pbr.md) — quad flow, bevels, UV texel density, LOD budgets, PBR ranges, and geometry-health rejection checks.
- [blender-bpy-bridge.md](blender-bpy-bridge.md) — optional headless Blender `bpy` exit-code/depsgraph/BVH guards, 5.2+ API shifts, modifier stack, and `.glb` export traps.
- [img2threejs-workflow.md](img2threejs-workflow.md) — 6-stage quality-gated pipeline for reconstructing a 2D reference image into editable procedural Three.js TypeScript.
