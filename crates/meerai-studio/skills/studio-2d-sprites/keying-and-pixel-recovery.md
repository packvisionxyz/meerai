# Soft-Matte Keying, Alpha Hygiene, and Pixel-Grid Recovery

Reference algorithms, empirical constants, and numerical gates for keying 2D sprite frames, recovering real pixel grids from generated images, locking OKLab palettes, and building code-drawn fallbacks.

## 1. Key Selection and Soft-Matte Extraction

| Step / Parameter | Value / Rule | Purpose |
| --- | --- | --- |
| Subject overlap check | `<= 0.5%` subject px with key dominance `>= 40` | Reject key colors that clash with costume/hair/FX |
| Border-ring estimation | Per-frame median of outer border ring | Tracks codec and generator key drift (e.g., `(235, 21, 175)`) |
| Pink-ground restoration | Trigger when border median is `> 100 RGB` from `#FF00FF` | Repairs tinted or washed backgrounds before keying |
| Weighted-YCbCr matte | `w_chroma = 0.2`, `t_bg = 18`, `t_fg = 40` | Clean soft edge ramp without binary stair-stepping |
| Enclosed key pockets | Remove interior key regions `>= 16 px` | Clears trapped key color inside arm/leg/weapon loops |
| Auto edge vs interior despill | Interior despill only if `<= 0.5%` key-material overlap | Preserves intended magenta/green details |
| Protected colors | OKLab `--protect-color`, tolerance `0.03` | Keeps accents close to the key intact |
| Temporal alpha hysteresis | Hold band `0.4–0.6`, max delta `0.25`/frame | Stops edge boil (warn above `5.7` flips/pair) |

- Edge unmix semi-transparent fringe pixels against the measured border key color rather than multiplying alpha over raw key RGB.
- Re-check residue after keying: `opaque_key_px == 0` (`alpha >= 128` within RGB `48` of key) and `outer_ring_spill_fraction <= 0.01` (outer ring leaning `> 20` toward key).

## 2. Alpha Hygiene and Sheet Slicing

- Zero stray faint haze with `alpha <= 4` and drop detached faint islands lacking any `alpha >= 32` neighbor within 2 px.
- Compute bounding boxes, heights, and foot contact at `alpha > 16` so faint fringe pixels never distort scale or anchors.
- When slicing sheets containing props, FX, or icons, group 8-connected components (`alpha > 16`) by cell **ownership** rather than deleting non-largest components. Keep detached sparks, handles, and floating accessories attached to their owning cell.
- Apply shared scale profiles across sibling sheets (`max_profile_scale_drift <= 0.08`). Use `preserve` for already-registered sheets, `registered` for aligned effect bursts, and `fit` only for independent icons/props.

## 3. Pixel-Art Recovery Finishes

Pick one finish mode across the entire cast. Never ask an image model directly for an exact pixel grid.

### `hd` (Smooth High-Resolution)
- Premultiplied box downscale directly onto an anchor-pinned output grid.
- Preserve smooth anti-aliased silhouettes and straight-alpha PNG output for atlas packing.

### `hibit` (Crisp Hi-Bit Cel-to-Pixel)
1. Prompt for flat, lineless 3-tone cel art on a clean key color (no dark ink outlines, no gradients, no noise).
2. Downscale with `8x8` supersampled majority vote (`coverage = 0.45`).
3. Apply temporal hysteresis across video frames (`80%` winner hold, `33%` opaque hold).
4. Clean isolated single pixels while preserving high-contrast eyes and glints (`>= 0.22 OKLab L` delta).
5. Enforce binary alpha (`0`/`255`) and generate an optional 1 px outer outline from the dominant saturated hue clamped to `OKLab L = 0.22`.

### `pixel-look` (True 1x Sprites)
1. Generate the redraw beside a known pixel/hibit ruler at `1536x1024` (minimum cell size `>= 8 px`, or `>= 7 px` beside a ruler).
2. Recover the generator's irregular block grid via **FFT of edge profiles + comb refinement** (fallback: autocorrelation). Reject clean-grid assumptions unless boundary score `>= 0.5`, `>= 90%` of blocks stay uniform within `24` levels, and reconstruction mismatch `<= 5%`.
3. Snap cells with elastic walk (`>= 8 px` cells) or bent lattice (`< 8 px`). If detected block aspect ratio differs by `> 4%`, double the lowest-cost rows or columns to restore square logical pixels.
4. Draw cast members beside the approved master for consistent height ratio. Apply pose edits only to changed cells and repaint torn video frames selectively rather than re-running the whole clip.

## 4. OKLab Palettes and Video Color Lock

- Learn cast palettes with **OKLab k-means++**, reserving key/transparent slot (`tRNS` index `255` for indexed PNG) and skipping redundant colors within `dE <= 0.03`.
- Space tone ramps by `--shade-gap 0.04` in OKLab so adjacent shades stay distinguishable at play scale.
- Freeze base colors in `palette-lock.json` when adding new characters or skins so existing sprites never churn.
- Apply temporal palette hysteresis (`margin = 4e-4` squared OKLab, `dE = 0.02`) across frames to kill dithering flicker.
- Generate runtime or baked variants (`hitflash`, `frozen`, `silhouette`, `skin`) via palette LUT swaps.
- **5-band chroma-only lock (video sprites):** Split character height into 5 overlapping vertical bands and lock median OKLab `a/b` chroma while preserving lightness `L`. This halves boot/limb hue flicker without posterizing shading.

## 5. Code-Drawn 2D Fallback Rules (`art_source: "code"`)

Use only when requested or when no media provider is configured:

- **Declarative `PixelSpec` JSON:** Author layers, poses, RLE spans, palette variants, and `solid`/`selout` 4-neighbor outlines. Gate with: `0` partial alpha, `0` off-palette pixels, `0` outline gaps, `<= 10` L-corners per frame, and half-cycle duplicate check (`IoU < 0.95`).
- **Portable SVG profile:** Use an integer `viewBox`, `class="c-NAME"` styling, and attribute `rotate(a cx cy)`. Omit `<text>`, `feTurbulence`, `mix-blend-mode`, and CSS transform hacks so Chromium, WebKit, and resvg render identically.
- **Pixel FX ramps:** Cool and shrink sparks/slashes across a hot-to-cold palette ramp instead of fading via partial alpha.
