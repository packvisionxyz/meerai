# Studio Procedural Lit Pixel Art

Build crisp, lit, layered 2D pixel art scenes, loops, UI screens, and game views procedurally without hand-painted sprite sheets. Use `studio-2d-sprites` for AI-generated sprite sheets, chroma keying, pixel-grid recovery, tilemaps, and atlas packing.

## 1. Medium Laws

- **Integer pixel grid:** Render to a low-resolution offscreen canvas (for example `320x180` or `480x270`) and upscale strictly by nearest-neighbor integer factors. Avoid anti-aliased sub-pixel drift or mixed texel sizes.
- **Structured palette:** Use cohesive hue-shifted OKLab color ramps (cooler shadows, warmer highlights, `shade_gap >= 0.04`), quantize final lit colors cleanly to the active ramp, and apply temporal hysteresis (`dE 0.02`) across animated frames to eliminate shimmer.
- **Depth planes:** Compose back-to-front parallax layers (sky, far ridges, midground architecture, hero plane, foreground silhouettes) with independent haze and scroll ratios.

## 2. Procedural Surface Model

Represent every surface with separable buffers instead of painting flat pixels directly:

- **Shape / coverage:** Crisp integer silhouettes and bevelled edges.
- **Albedo:** Base unlit material color with subtle micro-texture breakup.
- **Normal / height:** Directional slope encoding (top lip, left/right bevel, concave crease) for dynamic response.
- **Material flags:** Roughness/gloss, emissivity, translucency (light-through), and cast-shadow height.

## 3. Programmatic 2D Lighting Pass and Painted Depth Option

Compute final pixels in a deferred 2D lighting pass (WebGL2 or offscreen Canvas):

1. Directional key sun/moon light with hemisphere sky fill.
2. Local lamp/ember pools with inverse-square or smooth-radius falloff.
3. Projected contact and cast shadows between depth planes.
4. Atmospheric haze interpolation based on plane depth.
5. Specular glints on water/metal, subtle emissive bloom, and final palette snap.

For painted 2.5D/HD-2D backdrops, pair an unlit color painting with aligned flat-grey depth and emissive glow maps. Ship opaque RGB and glow as separate textures—never pack glow inside PNG/WebP alpha because Safari/WebKit zeroes RGB wherever `alpha == 0` under premultiplied compositing.

## 4. Motion and Loop Alignment

- Use cyclical integer-aligned motion operators (sway, bob, flicker, drift, parallax wrap).
- Align every cycle period to an exact divisor of total loop duration so frame `N` wraps seamlessly into frame `0`.
- Snap final camera-relative actor positions rather than rounding camera and actor independently, so moving cameras do not cause 1 px jitter.

## Verification

1. Capture the four diagnostic passes (albedo, normals, light mask, final lit) into `studio/renders/` following [diagnostics.md](diagnostics.md).
2. Check frame `0` against frame `N` for seamless looping, zero orphan pixels, zero sub-pixel mixing, and zero camera-relative actor shimmer.
3. Report internal resolution, upscale factor, palette ramp count, and any remaining pixel defects.

## References

- [diagnostics.md](diagnostics.md) — diagnostic buffer passes, structural pixel defect rules, camera-relative snapping check, and recommended internal resolutions.
