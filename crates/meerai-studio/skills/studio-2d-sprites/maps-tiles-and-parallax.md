# 2D Maps, Autotiles, Prop Packs, and Parallax Staging

Look-first world building, prop extraction contracts, seamless autotiles, collision/navigation proofs, parallax coverage math, and 2.5D/HD-2D painted-depth plates.

## 1. Look-First Anti-Sameness Setup

- Pick 3–4 genuinely distinct visual manners on one small scene corner before generating full map packs.
- Separate prompt fields into `manner` (how it is painted/rendered), `place` (what exists), and `without` (bans). Mix lighting/time/material axes intentionally to avoid generic defaults.
- Paint terrain tiles, prop packs, and 2.5D plates with **even, unlit albedo lighting** so runtime lamps, shadows, and time-of-day grading do not fight baked shadows.

## 2. Prop-Pack Classification and Occlusion Contract

Classify every prop before batching it into a sheet:

| Class | Geometry / Aspect Rule | Sheet Strategy |
| --- | --- | --- |
| `compact_prop` | Near-square footprint, `aspect <= 1.6:1` | Batch onto regular sheets |
| `tall_or_large` | Height/width `> 1.6:1` (trees, towers, lamps) | Generate individually or in dedicated tall frames |
| `wide_or_long` | Span `> 1.6:1` (bridges, fences, counters) | Dedicated wide frames or modular cap/mid strips |
| `structural_edge` | Walls, cliffs, ledges aligning to tile grid | Autotile / strip builder, never random prop scatter |

- Extract off-grid props with auto-bounding boxes and measure ground-line `anchor_px` at the base contact band (`alpha > 16`).
- Snap pixel prop sheets with FFT block-size recovery; warn if detected `block_size` drifts `> +-15%` from sheet median.
- Define **trunk/base-only collision footprints** (`basis: prop_px`, scaled once, mirrored via `flip_x`). Never collide actors against tree canopies or upper roof overhangs.
- Tag each prop with `occlusion_class` (`low`, `tall`, `foreground`) and `occupant_policy` (`y_sort`, `rear_shift_and_fade`, `static_front`, `static_back`). Sort actors and props by world ground-line `sortY`.

## 3. Terrain Tiles, Autotiles, and Edge-Seam Proof

- Resize seamless source tiles using wrap-aware sampling so opposite edges stay continuous.
- Supported layouts: Wang-16 (2-terrain corner/edge), 81-tile (3-material transitions), Blob-47 (classic side/top-down enclosure), and bevel/cap platform strips (left-cap, repeating middle, right-cap) with verified solid surface row.
- Build procedural autotiles with a **plateau-kernel blend** and prove `0` pixel mismatches against an exhaustive global render of the same neighbor combinations. Keep `repetition_index <= 0.35`.
- Run **`edge_seam_report`** across every tile edge and strip join: reject both `seam` jumps (`> 1.25x` neighbor interior step) and `duplicate_edge` stutters (repeated identical border row/column causing a 1 px hitch when tiling).

## 4. Navigation, Collision, and Map Exports

- Derive physics, collision, render sorting, and debug overlays from one canonical blocking set (solid tiles + explicit rects + scaled/mirrored prop footprints + material zones).
- **Top-down reachability:** Sample a 9-point actor footprint ellipse on a grid cell `max(1, round(radius / 2))` and run thin-gap BFS requiring `corridor > 2 * actorRadius + cell`.
- **Portals:** Use reciprocal intent-based portals with a `latch` flag so crossing into a room never immediately bounces the actor back.
- **Side-scroll platforms:** Validate every jump gap against the real parabolic jump arc and enforce solid deck thickness `>= colliderSubstep + 1` (minimum `4 px`) to prevent tunneling.
- Export clean structured layouts for Tiled 1.10 (`.tmj`/`.tsj`), Godot 4.3 `TileMapLayer`, LDtk 1.5.3, or Studio `.map2d.json`.

## 5. Parallax Coverage and 2.5D / HD-2D Painted Plates

- **Pivot-aware coverage formula:** For viewport width `W`, minimum camera zoom `z_min`, camera horizontal travel `[c_min, c_max]`, and parallax factor `p`, size each layer width `D` so edges never expose empty canvas:
  `D >= W / z_min + |p| * (c_max - c_min)`
- Sweep `4:3`, `16:9`, and `19.5:9` aspect ratios. Conform sky/horizon backdrops with `ground-fit` alignment, and lock pixel-art parallax cameras to whole integer zooms.
- **Masked ambient video loops:** Animate only masked regions (water, swaying leaves, torch flicker) over a frozen static plate using forward-overlap loops and an x264 wrap-QP ladder. Gate with `decoded_seam <= 1.0`, `outside_delta == 0`, and `mean_opacity >= 0.07`.
- **2.5D / HD-2D painted depth maps:** Pair one unlit color painting with an aligned flat-grey depth map and a separate emissive/glow map. Keep UV-normalized ground polygons aligned with actor slots and verify day/night edits stay localized (`edit_locality_check`). Never pack glow or emissive channels inside PNG/WebP alpha: Safari/WebKit zeroes RGB wherever `alpha == 0` under premultiplied compositing. Ship opaque RGB + separate glow map.
