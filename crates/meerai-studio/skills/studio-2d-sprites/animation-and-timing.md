# 2D Sprite Animation, Video QC Gates, and Packaging

Empirical framing targets, clip QC thresholds, gate-to-prompt fix clauses, loop/retime math, 60 Hz tick rules, and engine pivot conversions for 2D sprites.

## 1. Master-Still Framing and Per-Action Video Canvases

On a `1024x1024` neutral master still:

| Class | Target Subject Height | Top Margin |
| --- | --- | --- |
| `hero` | `788 px` | `138 px` |
| `mob` | `471 px` | `406 px` |
| `boss` | `728 px` | `221 px` |
| `prop` | `614 px` | `205 px` |

Cast lineup targets relative to hero: `hero: 1.0`, `mob: <= 1.0`, `boss: ~2.0`, `spirit: ~1.0`.

Per-action image-to-video canvas setup:

| Action Group | Canvas Aspect | Framing / Pinning |
| --- | --- | --- |
| `idle`, `walk`, `run`, `hurt` | `1:1` square | Centered; pin end frame to start frame on `idle` |
| `attack`, `cast` | `16:9` wide | `6%` root lead behind actor for forward lunge/reach; pin end frame on `attack` |
| `jump`, `victory` | `3:4` tall | `34%` overhead headroom so apex never clips top edge |

## 2. Video-to-Sprite QC Gates and Fix Clauses

Cap automatic retakes at **3 rounds**. Match each failed gate to the targeted prompt fix clause rather than rewriting the whole prompt:

| Gate | Passing Threshold | Targeted Fix Clause |
| --- | --- | --- |
| Area drift | `0.72–1.32x` master | `lock-camera-distance`, keep body scale constant |
| Cross-action scale drift | `body_scale_cv <= 0.08` | Match master framing margin and shared scale profile |
| Grounded feet drift | `<= 5%` height (`<= 10%` run) | `feet-ground-line` (never `feet-planted` on runs, which freezes stride) |
| Zoom / camera drift | `<= 8%` one-shot (`<= 10%` loop) | `static-locked-camera`, zero dolly/pan/zoom |
| Frame edge touches | `0` edge contacts | Increase canvas headroom/lead margin |
| Foreign hue bleed | `<= 2%` foreign px (`chroma > 0.05`, `>= 0.06` OKLab `ab`) in `<= 15%` frames | `no-extras`, remove FX trails/glows/dust, keep pure key background |
| Direction flip | Consistent facing | `never-turn`, keep profile locked with **NEAR / FAR** limbs |
| Weapon / prop morph | Silhouette consistent | `weapon-shape`, repeat exact handle/blade geometry from `identity_recap` |

## 3. Registration, Loop Selection, and One-Shot Retiming

- **Registration by construction:** Save the exact forward placement transform from master still to provider canvas. Apply one fixed inverse transform to every extracted frame. Never crop and resize each frame by its own bounding box (causes pumping scale and pins airborne feet). Allow `--lock feet` only on strictly grounded actions.
- **Harmonic stride loop selection:** Fit stride period by harmonic least squares with a **half-period guard**: reject single-step loops when mirror/same-leg similarity ratio `< 1.10`. Warn on half-cycle duplicates (`IoU >= 0.95`).
- **Idle closure:** Select the loop span minimizing `pose_delta + 0.5 * velocity_delta` (fallback: pingpong). Cap calm-span drift at `3%` (idle) or `5%` (gait). Dedupe held identical frames (`diff <= 1.2/255`).
- **One-shot auto-retime:** Trim slow-motion dead holds using motion energy to hit responsive game lengths: `attack ~0.7 s` (hit at `40%` + `80 ms` hold), `jump ~0.9 s`, `hurt ~0.5 s`.
- **Zero-slide walk stride:** Measure actual planted-foot displacement per cycle directly from accepted frames so gameplay advances animation phase by `distance / stride`.

## 4. 60 Hz Tick Authoring and State Transitions

- **Tick durations:** Author frame durations in integer 60 Hz ticks. Avoid `80 ms` per frame (uneven `5, 5, 4, 5` ticks causes visible stutter).
- **Loop policies:** `cycle` for idle/walk/run, `pingpong` only for symmetrical breathing/floating (never walks), `oneshot` for attacks/jumps/hurt/death (never reverse-play an attack for recovery).
- **Gameplay event markers:** Emit `tell`, `hit`, `active_end`, `cancel`, `chain`, `impact`, `hold`, `step_l`, and `step_r` from the shared clip timeline.
- **Telegraph and hit-stop:** Keep enemy telegraphs `>= 28` ticks (`~467 ms` at 60 Hz) from `tell` to `hit`. Standard hit-stop: `4–6` ticks normal, `8` guard-break, up to `18` boss.
- **Transition dissolves:** Crossfade via single-draw premultiplied compositing or a `4x4` Bayer dither pattern. Drawing two `50%` alpha sprites dips combined opacity to `75%` and flashes background through the body.

## 5. Packaging, Packed-Alpha Video, and Pivot Table

- **Primary atlas:** Pack lossless PNG atlases (`<= 4096 px`) with `studio-pack_atlas` (padding `2`, extrude `1`). Emit `.sprite.json` with shared `anchor_px` and event markers.
- **Animated video sprites (optional mobile/large FX):**
  - VP9-alpha WebM for Chromium/Firefox; side-by-side **packed-alpha H.264 MP4** for Safari/iOS WebGL compositing.
  - Closed GOP aligned to loop length. Tiers: `actor 320@24`, `prop 384@12`, `fx 512@30`.
  - Decoded-vs-atlas verification: `alpha MAE <= 3.5/255` (bg median `<= 1`, fg median `>= 253`), `RGB MAE <= 12/255`, duration delta `<= 2 ms`, loop seam ratio `<= 1.10x` source.

| Runtime / Format | Pivot / Anchor Convention | Conversion from `anchor_px = (ax, ay)` on `(w, h)` |
| --- | --- | --- |
| `studio-pack_atlas` (TexturePacker JSON) | Normalized top-left | `(ax / w, ay / h)` |
| `studio-pack_atlas` (libGDX `.atlas`) | Bottom-left pixel offsets | `(ax, h - ay)` |
| Aseprite JSON | Slice pivot (top-left px) | `(ax, ay)` |
| Phaser / PixiJS | Normalized top-left | `(ax / w, ay / h)` |
| Godot 4 `SpriteFrames` / `AnimatedSprite3D` | Center offset | `(ax - w / 2, ay - h / 2)` (flip Y for 3D) |
| Unity Sprite | Normalized bottom-left | `(ax / w, (h - ay) / h)` |
