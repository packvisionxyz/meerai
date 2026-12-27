# Pixel Lighting Diagnostics and Look-Round Checklist

Use diagnostic passes during look-development so defects are spotted by layer instead of guesswork.

## Diagnostic Buffer Passes

Capture four views into `studio/renders/` on each look-round:

1. **Albedo only:** Verify material value separation and hue harmony without lights hiding muddy colors.
2. **Normals:** Verify beveled edges, foliage clusters, and cylindrical forms catch directional light accurately.
3. **Light and shadow mask:** Verify key direction readability, contact grounding, and lamp pool falloff.
4. **Final lit + palette-snapped frame:** Verify silhouette clarity, contrast focal point, and bloom restraint.

## Structural Defect Rules and Quantitative QA Targets

- **No sub-pixel mixing:** Never mix rotated/scaled floating-point sprites with crisp integer-grid tiles. Keep text/UI/crisp HUD layers at native display resolution when intentional.
- **No orphan pixels (with eye/glint guard):** Remove isolated single-pixel noise specks while preserving intentional high-contrast eyes and specular glints (`>= 0.22 OKLab L` delta against neighbors).
- **Exact pixel QA targets:** `0` partial alpha pixels (strictly binary `0`/`255`), `0` off-palette pixels, `0` outline gaps, and `<= 10` L-corners per frame.
- **Tile/strip seam check:** Reject both seam jumps (`> 1.25x` neighbor interior step) and `duplicate_edge` stutters (repeated border row/column causing a 1 px hitch).
- **No sliver planes:** Avoid 1–2 px tall horizontal parallax layers that strobe during camera motion.
- **No illegal black fills:** Reserve pure `#000000` for deep framing silhouettes or ink outlines; keep shadow fills tinted and legible.
- **Camera-relative snapping:** Compare snapping the final camera-relative position against rounding camera and actor independently during slow pans.
- **Loop seam check:** Compare frame `0` against frame `N` (exact diff or visual overlay) and confirm particles, clouds, waves, and lamps return smoothly to start state.
- **Safari alpha-channel guard:** Confirm emissive/glow masks ship as separate opaque RGB textures rather than packed inside PNG/WebP alpha channels.

## Suggested Low-Res Canvas Resolutions

| Format | Internal Resolution | 4x Scale |
| --- | --- | --- |
| Widescreen 16:9 | `320x180` | `1280x720` |
| Crisp Widescreen 16:9 | `480x270` | `1920x1080` |
| Vertical 9:16 | `180x320` | `720x1280` |
| Portrait / Icon Sheet | `128x128` | `512x512` |
