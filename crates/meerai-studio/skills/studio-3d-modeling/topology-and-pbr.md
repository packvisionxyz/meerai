# Topology, UVs, LODs, and PBR Calibration

## 1. Hard-Surface and Organic Topology Rules

- **Silhouette first:** Spend triangles on curved outer outlines and bevels; collapse flat interior spans.
- **Material-matched chamfers:** Match bevel radius to real material (`0.005–0.02 m` typical); cut stone, planed timber, and rolled steel do not share one radius.
- **Clean manifold shells:** Avoid zero-area degenerate triangles, overlapping coplanar faces (z-fighting), and inverted winding.
- **Architectural thickness:** Give window reveals, roof edges, arch undersides, and thin props real depth so parallax holds as the camera shifts.
- **Deforming joints:** Keep 3 edge loops around elbows, knees, and shoulders so skeletal bends hold volume.

## 2. LOD Triangle Budgets

| Asset Class | LOD0 (Hero) | LOD1 (Mid) | LOD2 (Far) | Texture Atlas |
| --- | --- | --- | --- | --- |
| Small prop | `300–1,500` | `150–600` | `<= 200` | `512 px` |
| Hero weapon / gadget | `3k–12k` | `1.5k–4k` | `<= 1k` | `1024–2048 px` |
| Character | `8k–30k` | `4k–12k` | `1k–3k` | `2048 px` |
| Architecture module | `500–4k` | `200–1.5k` | `<= 500` | `1024 px` trim |

## 3. UV Texel Density and Packing

- Maintain consistent texel density across sibling assets (for example `512 px/m` props, `1024 px/m` hero closeups).
- Leave `4–8 px` gutter padding between UV islands at `1024–2048 px` to prevent mipmap bleed.
- Align hard UV seams along physical material boundaries or occluded underside edges.

## 4. Physically Based Roughness and Metallic Ranges

| Material | `metalness` | `roughness` | Linear Albedo Range |
| --- | --- | --- | --- |
| Fresh painted plastic | `0.0` | `0.25–0.45` | `0.05–0.85` |
| Weathered concrete / stone | `0.0` | `0.78–0.95` | `0.15–0.55` |
| Raw wood | `0.0` | `0.62–0.85` | `0.10–0.45` |
| Wet asphalt / puddles | `0.0` | `0.06–0.28` | `0.02–0.08` |
| Bare brushed steel / aluminum | `1.0` | `0.18–0.38` | `0.56–0.92` |
| Aged / oxidized iron | `0.6–0.9` | `0.52–0.78` | `0.22–0.42` |
| Gold / brass | `1.0` | `0.14–0.32` | Warm specular |
| Frosted glass (transmissive) | `0.0` | `0.18–0.35` | `transmission >= 0.8` |

## 5. Ground Contact and Provenance Checks

- Verify support height in code against the actual surface mesh or collider (bounding boxes alone only approximate tilted or curved parts).
- Store a provenance record beside external or generated assets: source, tool/model, prompt/seed, license, parent, owner pick, and hash.

## 6. Automated Geometry-Health and Visual Rejection Checklist

- **Numeric health gates:** Zero degenerate zero-area triangles, zero inverted face normals, zero NaN/Inf vertices, zero coplanar z-fighting overlaps, and `abs(floor_offset_y) <= 0.01 m` for grounded assets.
- **Turntable visual reject triggers:** Rebuild before handoff if any angle shows flat-shaded faceted organic spheres (clouds, tree canopies, rocks), flat-sticker window/door quads with no jamb/sill depth, floating bases or disconnected skylines, notched or overlapping bevel strips, or uniform solid colors lacking cavity/height AO and roughness breakup.
