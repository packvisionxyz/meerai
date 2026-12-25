# Procedural VFX Load Tiers and Budgets

Label every reusable VFX module and `.vfx.json` asset with an explicit GPU load tier so scenes stay predictable across desktop and laptop GPUs.

## Tier Ceilings (1080p Reference)

| Tier | Target Frame Cost | Active Particles | Extra Draw Calls | Fragment Samples / px | Allowed Techniques |
| --- | --- | --- | --- | --- | --- |
| `low` | `<= 0.3 ms` | `<= 200` | `1–2` | `<= 4` | Additive ribbons, analytic gradients, vertex sway, simple Fresnel |
| `medium` | `<= 1.2 ms` | `<= 1,500` | `2–5` | `<= 12` | Procedural noise dissolve, soft depth-fade particles, 3–4 octave fBM, planar foam |
| `high` | `<= 3.0 ms` | `<= 8,000` | `5–10` | `<= 32` | Raymarched volumes, multi-pass refraction/blur, full-screen post chains |

## Recommended `.vfx.json` Metadata

```json
{
  "id": "ember-burst",
  "gpu_tier": "medium",
  "emitter_count": 3,
  "max_particles": 900,
  "shader_ref": "assets/vfx/ember-burst.tsl.ts",
  "audio_cue_ms": 180,
  "parts": [
    { "id": "charge-ring", "phase": "anticipation", "tStart": 0.0, "tEnd": 0.18, "curve": "ease_in" },
    { "id": "core-flash", "phase": "impact", "tStart": 0.18, "tEnd": 0.32, "curve": "snap_out" },
    { "id": "ember-trail", "phase": "dissipation", "tStart": 0.2, "tEnd": 1.4, "curve": "ease_out" }
  ],
  "flipbook": {
    "cols": 8,
    "rows": 8,
    "fps": 30,
    "frame_px": 256
  },
  "uniforms": {
    "colorCore": "#ffb347",
    "colorEdge": "#ff3d00",
    "lifetimeSec": 1.4
  }
}
```

## Optimization Checklist

- Prefer instanced meshes or GPU compute buffers over per-particle CPU objects.
- Keep transparent overdraw stacked layers minimal; fade alpha to zero early (`alpha < 0.01`).
- Guard `pow(x, y)` against negative `x` and `normalize(v)` against zero-length vectors.
- Reuse shared noise/LUT textures across emitters instead of regenerating per instance.
- Provide a quality-tier fallback for every `high` effect.
