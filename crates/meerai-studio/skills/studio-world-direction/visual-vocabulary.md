# Visual Diagnostic Vocabulary and Surface Wear

Translate vague complaints into a concrete cause and the buffer view that isolates it. Toggle the suspect pass on and off to verify its contribution.

## 1. Symptom-to-Buffer Diagnostic Table

| Complaint | Likely Cause | Diagnostic View |
| --- | --- | --- |
| "floaty", "stickers on the ground" | Missing contact shadows or ambient occlusion | Occlusion buffer alone |
| "flat", "no mood" | Weak key-to-fill ratio, missing fog or value structure | Grayscale thumbnail; fog alone |
| "plastic", "like a toy" | Uniform roughness, missing bevels, no wear | Roughness and normal buffers |
| "cheap overall" | Missing IBL, flat materials, no air or tone mapping | Lit view vs albedo alone |
| "blocky" | Coarse silhouette, missing chamfers | Flat gray, then wireframe |
| "blurry up close" | Low texel density, mip bias, streaming lag | Checker texture; mip view |
| "copy-paste" | Missing instance jitter, tiling, repeated silhouettes | Gray silhouettes against sky |
| "sparkles", "crawls" | Specular aliasing, thin geometry, shadow shimmer | Consecutive frames in motion |
| "too blurred / all sharp" | Depth of field or focal length | Depth buffer |
| "stiff", "robotic" | Rig, weight transfer, overlap, easing | Bones alone at half speed |
| "skating" | Foot slip or mismatched root motion | Foot against a ground mark |
| "things pop in" | LOD swap, streaming, culling bounds | LOD tint view |
| "lost / unclear path" | Composition, signposting, goal contrast | Thumbnail-size frame |

## 2. Three-Scale Wear and Three-State Wetness Workflow

- **Three scales:** Layer broad color/wear shift, then seams and tool marks, then fine grain. Stop micro-detail before it nears one pixel at play distance to avoid shimmering.
- **Caused wear:** Drive masks from world shape and gravity—water collects low, dust sits in shelter, hands polish grips, sun fades top faces, rust bleeds down from bolts.
- **Three-state wetness:** Inspect albedo, roughness, and normal buffers separately first, checking normal handedness and channel packing. Drive wetness from terrain lows, wheel ruts, and drainage slope across three explicit states: dry textured stone, damp darkened/lower-roughness stone, and thin water film/puddle that progressively flattens stone micro-normals with clean shoreline transition. Keep bare stone dielectric (`metalness = 0`, zero white specular filling all cracks). Inspect the **wetness mask alone** first to confirm road crowns and raised edges stay dry, then walk both with-light and backlit to verify reflections do not swim with the camera.
- **Roughness first:** Roughness variation sells realism more than albedo detail. Keep base colors in a narrow middle linear range with zero baked shadows or highlights.
- **Moving-light check:** Judge every hero material under a moving light and grazing angle, not a single static beauty camera.

## 3. LOD Pop Triage Tree

1. **Classify the pop:** Separate whole-building disappearance, detail-geometry snap, texture-sharpness pop, and shadow jump.
2. **Whole-building pop:** Check level streaming, instance bounding boxes, cull distance, and proxy/HLOD coverage.
3. **Detail pop:** Compare roofline, window-cutout, and base-footprint projections across LOD tiers to fix pivot, scale, or silhouette offset.
4. **Distance hierarchy:** Far preserves skyline and macro color blocks -> mid keeps door/window relief -> near adds tile lips, rivets, and weave.
5. **Walkthrough test:** Traverse the trigger route twice at real speed plus one fast turn, separating cold first-pass load from cached return with frame-time spikes and VRAM. Never hide pops by maxing all draw distances.

## 4. Controlled Single-Variable A/B Proof Protocol

- Preserve the original asset; swap **only** the tested mesh inside the same level with aligned pivot and world coordinates.
- Lock camera pose, FOV, sun direction, exposure, materials, output resolution, and quality tier. Wait for texture streaming and TAA/temporal stabilization before capturing identical-dimension raw frames.
- Include one **lateral-shift close-up** proving occlusion/parallax change and one play-view walkthrough along the same route for collision, LOD pop, and frame time.
- If composition, materials, lighting, or engine changed together, label the output a **whole-version comparison** and list every changed variable. Separate offline video playback FPS from real-time game FPS, and label offscreen-only results as offscreen data.
