# Studio 2D Sprites and Tilemap Pipelines

Build production-ready 2D character sprite sets, video-to-sprite animations, chroma-keyed sheets, pixel-grid assets, autotiles, prop packs, and parallax maps packed for web and engine runtimes. Use `studio-pixel-lighting` for procedural deferred 2D lighting buffers and `studio-character-animation` for 3D GLTF or 2D Spine 4.2 cutout rigs (`.spine.json`).

## 1. Route Selection and Master-Still Lock

- **Mode A (API / Multi-Reference):** Author a custom `#FF00FF` mannequin `.pixelspec.json` and render it with `studio-render_pixel_spec` (or use a reference in `assets/references/`), restyle via `studio-generate_media(modality: "image", reference_paths: [style_ref, mannequin_png])` (supports Gemini/Nano Banana and OpenAI `/images/edits`), then extract with `studio-extract_sprite_sheet`.
- **Mode B (Zero-API Web Relay):** When no media API/MCP is configured and custom illustrated art is required, render a custom mannequin with `studio-render_pixel_spec`, then call `studio-escalate(category: "missing_media_provider", drop_path, reference_paths, prompt_text)`. Resume with `studio-extract_sprite_sheet` once the operator drops the raw PNG.
- **Mode C (Offline LLM Self-Generation):** Author `<name>.pixelspec.json` (ASCII `pixels` and/or layered `shapes`, custom palette, animations, and `mirrors`) directly in the project and render via `studio-render_pixel_spec` into `.png`, `.sprite.json`, and `.atlas` (`art_source: "pixelspec"`).
- **Primary video pipeline:** Generate one `studio-generate_media(modality: "video")` clip per character action from an approved master still.
- **Deterministic processing:** Run `studio-extract_sprite_sheet` (built-in pink-safe flood-fill keying, virtual-grid sampling, auto-mirror, binary alpha, QA metrics), `uv run` Python scripts under `.meerai/tmp/`, or `studio-pack_atlas` (padding `2`, extrude `1`).
- **Master-still lock:** Approve one flat-lit neutral master still per character on a clean flat key (`#FF00FF`, or green/blue for pink/purple designs) using class framing margins (`hero`, `mob`, `boss`, `prop`). Fix near-misses with single-change edits rather than re-rolling. Repeat a verbatim `identity_recap` in every downstream clip prompt.
- **Sheets vs clips:** Use sprite sheets for FX, icons, and compact props. Use one clip per action for character locomotion and attacks. Name side-view limbs **NEAR / FAR** (never left/right) to stop half-cycle swaps.
- **Reference-first beats blind code drawing:** For complex organic characters, props, or icons, prefer image generation/restyle -> deterministic extraction (`Mode A`, `Mode B`, or `vtracer` + `svgo`) over asking an LLM to hand-code complex vector or Canvas paths blind.
- **Layered semantic SVG + targeted-path RITL (`Mode C` / SVG):** When code-drawn 2D is required, organize SVG elements into named semantic layers (`<g id="silhouette">`, `base_fill`, `shading`, `highlights`, `outline`), render to PNG, inspect via `studio-inspect_image`, and patch only faulty groups across `1–2` refinement rounds so stable layers stay intact.
- **Code-drawn fallback:** Use procedural `PixelSpec` JSON, portable SVG, Canvas2D FX, or procedural Wang/Blob autotiles only when requested or when no media provider is configured. Disclose `art_source: "code"` in the manifest.

## 2. Keying, Alpha Hygiene, and Registration

- Reject key colors overlapping `> 0.5%` of subject pixels at channel dominance `>= 40`.
- Apply border-ring per-frame key estimation, pink-ground drift restoration (`> 100 RGB` from `#FF00FF`), soft-matte edge unmixing, enclosed key-pocket removal (`>= 16 px`), automatic edge/interior despill, and temporal alpha hysteresis (`0.4–0.6` hold band).
- Zero faint `alpha <= 4` haze and detached islands without `alpha >= 32` within 2 px. Measure geometry at `alpha > 16`. Slice overlapping sheets by 8-connected component ownership rather than deleting small parts.
- Register video frames by construction: store the exact forward transform from master to provider canvas and apply one fixed inverse transform to every frame (never per-frame bounding-box crop/resize). Share one `anchor_px` root and keep cross-action scale drift within `+-8%`.

Load [keying-and-pixel-recovery.md](keying-and-pixel-recovery.md) for matte thresholds, pixel-grid recovery, OKLab palettes, and code-drawn fallback rules.

## 3. Pixel-Art Recovery, Finishes, and Timing

- Request flat lineless 3-tone cel art rather than asking an image model directly for a logical pixel grid.
- Pick one finish per cast: `hd` (premultiplied box downscale on an anchor-pinned grid), `hibit` (`8x8` majority-vote downscale + auto 1 px outline at `OKLab L = 0.22`), or `pixel-look` (redraw beside a pixel ruler + FFT/comb edge-profile grid snap + block-aspect repair).
- Quantize to OKLab spaced palettes (`shade_gap >= 0.04`) with temporal hysteresis (`dE 0.02`) and 5-band vertical chroma-only color locking so video limbs do not boil. Keep pixel-art alpha strictly binary (`0`/`255`).
- Author clip durations in 60 Hz ticks (avoid uneven 80 ms `5/5/4/5` stutter), enforce `>= 28`-tick (`~467 ms`) enemy telegraphs from `tell` to `hit`, reject half-period single-step gait loops (`mirror/same < 1.10`), and blend state dissolves with single-draw premultiplied or 4x4 Bayer-dither transitions.

Load [animation-and-timing.md](animation-and-timing.md) for canvas framing, video QC gates, fix-clause tables, loop selection, retiming, and engine pivot conversions.

## 4. 2D Maps, Autotiles, Props, and Parallax

- Test 3–4 genuinely distinct visual manners on one small corner before full production. Paint even, unlit albedos so runtime lighting stays clean.
- Classify props before batching: keep `> 1.6:1` tall/wide objects out of square sheets. Store trunk-only footprints (`basis: prop_px`, never canopy colliders) separate from `occlusion_class` (`low`/`tall`/`foreground`), `occupant_policy`, and `sortY` ground-line sorting.
- Build Wang-16, 81-tile, or Blob-47 autotiles with plateau-kernel seam proofs (`0` mismatches vs global render, `repetition_index <= 0.35`). Check side-scroll cap/middle platform strips with `edge_seam_report` to catch both `> 1.25x` seam jumps and `duplicate_edge` 1 px stutters.
- Validate navigation with a 9-sample actor ellipse and thin-gap BFS (`corridor > 2 * r + cell`), reciprocal intent portals, and side-scroll deck thickness (`>= colliderSubstep + 1`). Verify pivot-aware parallax coverage (`D >= W/z_min + |p|*(c_max - c_min)`) across `4:3`, `16:9`, and `19.5:9`. For 2.5D/HD-2D painted depth plates, ship separate opaque RGB and glow maps (Safari zeroes RGB where `alpha == 0` in PNG/WebP).

Load [maps-tiles-and-parallax.md](maps-tiles-and-parallax.md) for prop-pack rules, autotile math, navigation checks, ambient plate loops, and engine map exports.

## Verification

1. Run numeric QA gates: `opaque_key_px == 0`, `outer_ring_spill <= 1%`, `body_scale_cv <= 0.08`, `feet <= 5%` (`10%` run), `edge_touches == 0`, `partial_alpha == 0` and `off_palette == 0` (pixel art), and `decoded_seam <= 1.10x` source.
2. Keep every sprite/tile deliverable marked `needs-visual-review` until contact sheets and 1x/game-scale captures over light, dark, and checker backgrounds in `studio/renders/` are inspected (via `studio-browser_probe` for runtime views).
3. Report exact measured gate values, atlas/export paths, `art_source`, and any remaining frames needing repaint or visual sign-off.

## References

- [keying-and-pixel-recovery.md](keying-and-pixel-recovery.md) — soft-matte keying, pink-ground drift repair, alpha hygiene, `hibit`/`pixel-look` grid recovery, OKLab palettes, chroma-only lock, and code-drawn fallback rules.
- [animation-and-timing.md](animation-and-timing.md) — master-still framing, per-action video canvases, QC gates, gate-to-fix clauses, loop/retime rules, 60 Hz ticks, packed-alpha video, and pivot tables.
- [maps-tiles-and-parallax.md](maps-tiles-and-parallax.md) — look-first manners, prop-pack contracts, autotile seam proofs, ellipse navigation, parallax coverage math, ambient loops, and painted depth/glow maps.
