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

## 2. Three-Scale Wear and Wetness Rules

- **Three scales:** Layer broad color/wear shift, then seams and tool marks, then fine grain. Stop micro-detail before it nears one pixel at play distance to avoid shimmering.
- **Caused wear:** Drive masks from world shape and gravity—water collects low, dust sits in shelter, hands polish grips, sun fades top faces, rust bleeds down from bolts.
- **Wetness state:** Wet is not varnish. Dampness darkens porous stone and lowers roughness slightly; standing puddles hide underlying grain while high points remain dry.
- **Roughness first:** Roughness variation sells realism more than albedo detail. Keep base colors in a narrow middle linear range with zero baked shadows or highlights.
- **Moving-light check:** Judge every hero material under a moving light and grazing angle, not a single static beauty camera.
