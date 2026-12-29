# Reference-Image-to-Procedural-Three.js Workflow

Six-stage, quality-gated pipeline (adapted from `img2threejs`) for reconstructing a 2D reference image as an editable, animation-ready Three.js `THREE.Group` factory in TypeScript.

## Stage 1 — Blockout

- Read the reference image directly with `code-read_file` before writing geometry code.
- Lock overall bounding ratios (height : width : depth), symmetry plane, and silhouette landmarks in a single config object.
- Build coarse primitives inside a named `THREE.Group` factory with bottom-center grounded pivot (`y = 0`).
- Name every semantic sub-group (`body`, `head`, `arm_left`, `wheel_front`, `door`) so downstream animation and inspection stay readable.

## Stage 2 — Structural

- Replace bounding boxes with primary load-bearing assemblies, openings, recessed reveals, and joints.
- Give thin shells real thickness (walls, hoods, panels, visors, straps) so parallax holds from oblique angles.
- Place local pivots at true rotation axes (hinges, shoulders, axles, turrets) before parenting children.

## Stage 3 — Form

- Sculpt secondary silhouettes with `LatheGeometry`, `ExtrudeGeometry` (with material-matched bevels), `TubeGeometry`, `Shape`, and deformed `BufferGeometry`.
- Split sharp edges exceeding `35–45 deg` and recompute normals so flat faces never pillow.
- Check side, rear, and three-quarter silhouettes (not just the front reference angle) to infer coherent unseen volume.

## Stage 4 — Material and Surface

- Define one shared PBR material table (named semantic materials) calibrated against [topology-and-pbr.md](topology-and-pbr.md).
- Layer procedural `CanvasTexture`/`DataTexture` detail (grain, panels, rivets, wear) or vertex-color breakup instead of flat solid colors.
- Keep colors and roughness parameterized so callers can re-theme variants without rebuilding geometry.

## Stage 5 — Lighting and Interaction

- Render inspection shots under neutral three-point studio lighting (key, fill, rim) against a mid-gray backdrop so albedo and roughness stay truthful.
- Return structured handles from the factory (`{ root, parts, materials, setState, update(dt), dispose }`) for animation, emissive pulses, articulated doors/wheels, and clean GPU disposal.

## Stage 6 — Optimization and Visual Self-Correction

1. Merge static meshes that share a material while keeping animated parts separate.
2. Export or inspect counts via `studio_inspect_3d` against the asset budget in [topology-and-pbr.md](topology-and-pbr.md).
3. Render matched angles via `studio_capture_turntable` (or `studio_browser_probe(static_dir: "dist")`).
4. Visually inspect the reference image alongside the rendered PNGs using `code-read_file`.
5. Fix identity-defining silhouette or proportion defects first; polish micro-detail and surface wear only after silhouette passes.
6. Run the checks again after each pass and report remaining visual gaps honestly.
