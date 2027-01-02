# Pose Guides and Hand-Protected Garment Masks

## 1. Proportion and Framing Checks

Close-up portraits hide head-to-shoulder distortion that breaks full-body takes. Configure `PoseProportionSpec` to match the cast reference plate:

| Field | Adult Default | Failure Condition |
| --- | --- | --- |
| `head_height_ratio` | `0.13` | Head over `0.72 * shoulder_width_ratio` reads as a bobblehead |
| `shoulder_width_ratio` | `0.24` | Under `head_height_ratio / 0.72` crowds facial framing |
| `height_norm` | `0.68` | Joints outside `[0.02, 0.98]` crop hands or feet |
| `ground_y` | `0.88` | Keeps feet anchored with margin for skirts or shadows |

## 2. Beat-Locked Gesture Order

Order cues chronologically on the locked audio timeline so each visual change reads as cause and effect:

1. Mark exact cue timestamps before rendering (`point_hair`, `point_blouse`, `point_skirt`, `open_arms`, `cheek_fists`, `hip_sway_left`, `hip_sway_right`).
2. Keep the base take in one continuous outfit and scrub `+-3` frames around every beat. Only spend compute on secondary outfit swaps once the bare gesture reads clearly on beat.
3. Let `evaluate_pose_guide_frame` apply natural segment phase lag (head leads slightly, torso follows, hands trail mid-transition while landing on exact cue coordinates).

## 3. Conditioning Settings and ControlNet Release

- **Frame rate:** Keep motion reference, pose guide, and output video at one constant frame rate (for example `24 fps`) with zero speed-ramping in post.
- **ControlNet window:** Stop pose conditioning near `85%` of generation steps or active range so sleeves, hair, and loose cloth settle with real inertia.
- **Prompt structure (3 jobs):**
  1. Lock tripod camera, soft lighting, background, and base wardrobe from frame zero.
  2. Describe hand cues in chronological order with trailing cloth inertia.
  3. Tie `2–3` subtle micro-expressions (blink, slight eyebrow lift, relaxed smile) to specific beats.

## 4. Overlapping Hand-Hole Masks for Garment Swaps

- Set `region` to `upper_garment`, `lower_garment`, or `full_outfit`.
- Keep `protect_head: true` and `protect_hands: true` so the base plate owns face, hair, hands, and background.
- Overlap sequential swap windows by `10–12` frames (for example `f75–130` and `f119–174`) so top-to-bottom wipes (`1–2` frames) trigger on the cleanest hand-sweep frame.
- Inspect `<window>_mask_preview.png` inline before calling Ref2VA. Tighten `hand_radius_norm` (`0.035–0.055`) if black hand cutouts bleed onto cuffs or collars and cause color halos.

## 5. Opening-Frame Flash and Final Mux

- Measure average luminance on a static background patch (wood, wall, floor) in frames `0–2`.
- Dim any brighter opening frames to match the steady-state plate before final muxing.
- Mux 48 kHz audio with `studio-render_timeline` and check `av_duration_delta_ms` so audio and video end together cleanly.
