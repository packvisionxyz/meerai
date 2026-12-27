# Post-Processing Order, Shot Schedule, and Mix Targets

## Focal-Length Framing Guide

| Focal Length (35mm eq.) | Vertical FOV (16:9) | Use Case |
| --- | --- | --- |
| `18–24 mm` | `53–67 deg` | Monumental scale, sweeping landscapes, dramatic foreground parallax |
| `35 mm` | `38 deg` | Grounded establishing shots, natural environmental storytelling |
| `50 mm` | `27 deg` | Neutral hero framing, human perspective, low distortion |
| `85–135 mm` | `10–16 deg` | Compressed depth, telephoto silhouettes, tight emotional detail |

## Recommended Post-Chain Pass Order

1. Main HDR scene render (depth + color buffers)
2. Volumetric haze / god rays composited in linear space
3. Depth of field (pre-bloom so bokeh stays natural)
4. Soft-knee bloom (multi-mip downsample/upsample)
5. Warm halation around high-luminance edges
6. Color grade / LUT + ACES Filmic or AgX tone mapping
7. Subtle chromatic aberration (corners only)
8. Fine film grain + gentle vignette (post-tonemap sRGB)

## Shot Schedule Schema

```json
{
  "fps": 24,
  "durationSec": 32.0,
  "aspect": "2.39:1",
  "shots": [
    {
      "id": "opening-reveal",
      "tStart": 0.0,
      "tEnd": 6.4,
      "focalMm": 24,
      "camFrom": [0, 3.2, 22],
      "camTo": [0, 2.8, 16],
      "target": [0, 2.0, 0],
      "fogDensity": 0.012
    }
  ]
}
```

## Trailer Audio Mix and Capture Checklist

- **Frame-1 hook:** Open on lit motion readable muted at phone size—never fade from black.
- **Contact-sheet review:** Inspect one contact sheet covering every beat and frames flanking each cut before running full-resolution offline exports.
- **Mark-based capture hooks:** Trigger trailer shots from deep links, stable `testID`s, and named action marks (plus a public-view toggle hiding dev chrome and seasonal overlays) instead of brittle fixed timestamps.
- **Target loudness:** `-14 LUFS` integrated, `-1.0 dBTP` true peak ceiling.
- **Layering:** Separate stems for music score, ambience/wind beds, and hit/fly-by Foley.
- **Ducking:** Sidechain ambience down `3–6 dB` during dialogue or dramatic silence drops.
- **Fade hygiene:** Apply short `10–30 ms` fades on cut SFX to prevent clicks.
