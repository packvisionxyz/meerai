# Weathered Hero Materials, Atmosphere, and WebGL Bug Catalogue

Reference for avoiding flat tech-demo shading and diagnosing common Three.js / WebGL / WebGPU glitches during visual QA.

## 1. Weathered Hero PBR Layering

Never leave hero surfaces at uniform constant roughness or albedo:

- **Edge wear & chamfers:** Reduce roughness slightly and shift albedo toward exposed base metal or lighter substrate along beveled edges using curvature, height, or vertex-color masks.
- **AO cavity grime:** Darken crevices and ground-contact bands (`y < 0.35 m`) with procedural fBM multiplied against ambient occlusion.
- **Panel seams & fasteners:** Break large silhouettes into recessed panel lines using normal/bump maps or trim-sheet detail instead of flat solid planes.
- **Vertical rain streaks & rust bleeds:** Blend stretched vertical noise (`uv.x * 12, uv.y * 2`) beneath ledges, vents, and bolts to anchor scale.
- **Roughness breakup:** Modulate roughness across at least `+/- 0.12` around the material target so specular highlights fracture naturally across the frame.

## 2. Volumetric Clouds, Scattering & Height Fog

- **Cloud layers:** Raymarch 2–4 noise octaves with Henyey-Greenstein forward scattering when facing the sun; keep step counts capped (`16–32`) and use blue-noise jitter to hide banding.
- **Height fog:** Combine exponential distance fog with vertical falloff (`exp(-max(0, y - baseY) * heightFalloff)`) so valleys collect mist while peaks stay crisp.
- **Sky sync:** Drive fog horizon color, hemisphere sky fill, and PMREM environment tint from the same sun-azimuth function so dusk/dawn transitions never clash.

## 3. Iterative Visual-Reference QA Loop

1. Capture hero, wide, closeup, and overhead frames into `studio/renders/` via `studio_browser_probe` (or `studio_capture_turntable` for mesh specs).
2. Inspect silhouette separation, horizon contrast, contact shadows, specular roll-off, and color grade against the look brief.
3. Log concrete visual defects as anchored pins via `studio_create_review` (include camera preset and timestamp).
4. Adjust lighting, fog, roughness, or grading curves in small targeted passes and re-capture until every blocker pin clears.

## 4. Deterministic Offline 4K Frame Export

- Expose `window.__MEERAI_STUDIO__.renderAt(timeSec)` driving camera, particles, foliage wind, and shader uniforms strictly from `timeSec`.
- Step at fixed `1 / 24` or `1 / 30` s per frame, read back PNG/WebP frames into `.meerai/tmp/frames/`, and encode with opt-in `ffmpeg` (`-framerate 24 -c:v libx264 -pix_fmt yuv420p -crf 16 -movflags +faststart`).
- Never mix wall-clock `performance.now()` or unseeded `Math.random()` inside offline capture frames.

## 5. Three.js / WebGL Bug Catalogue

| Symptom | Root Cause | Fix |
| --- | --- | --- |
| Striped shadow acne on lit faces | Insufficient shadow bias or overly loose shadow camera | Tighten directional shadow frustum; set `bias = -0.0005` and `normalBias = 0.02..0.05`. |
| Floating "peter-panned" shadows | Excessive `bias` offset or elevated pivot | Lower `bias`, rely on `normalBias`, and verify mesh base sits at `y = 0`. |
| Flickering overlapping transparent layers | `depthWrite: true` on alpha planes or wrong draw order | Set `depthWrite: false`, sort back-to-front, or use `alphaTest` cutouts for foliage. |
| Washed-out, milky textures | Color texture loaded as linear or double-gamma output | Tag albedo/emissive maps `SRGBColorSpace`; tag normal/roughness/metalness/AO `NoColorSpace`. |
| Plastic glowing white highlights | Unclamped HDR bloom with low threshold | Raise bloom threshold `>= 1.0`, use soft knee, and apply ACES Filmic or AgX tone mapping. |
| Meshes suddenly vanish at screen edge | Vertex shader displacement exceeds CPU bounding sphere | Expand `geometry.boundingSphere` or set `mesh.frustumCulled = false` on hero displaced meshes. |
| Growing GPU memory on scene reload | Geometries, materials, or render targets left undisposed | Traverse disposed groups and call `.dispose()` on geometries, materials, textures, and PMREM targets. |
| Banding in dark skies or fog gradients | 8-bit quantization across smooth luminance ramps | Add subtle screen-space blue-noise/triangular dither (`+/- 0.5 / 255.0`) before sRGB output. |
| Deprecated Three.js timing or shadow API warnings | Legacy `THREE.Clock` or `PCFSoftShadowMap`, or missing WebGPU init | Use `THREE.Timer`, `PCFShadowMap`, and call `await renderer.init()` before first WebGPU render. |
