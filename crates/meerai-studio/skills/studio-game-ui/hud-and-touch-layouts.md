# Genre HUD Templates, Touch Controls, and Foldables

## 1. Genre HUD Placement Reference

| Genre | Top-Left | Top-Right | Bottom-Left | Bottom-Right |
| --- | --- | --- | --- | --- |
| Action / Third-Person | Health / Stamina bars | Score / Wave / Pause | Movement (touch) | Ability / Attack pads |
| First-Person / Shooter | Compass / Objective | Minimap / Pause | Armor / Health | Ammo / Reload |
| Platformer / Arcade | Hearts / Lives | Score / Timer / Mute | Left / Right pad (touch) | Jump / Dash pads |
| Racing / Flight | Position / Lap | Speed / Time / Pause | Steer pad (touch) | Boost / Brake |
| Strategy / Builder | Resources | Tech / Turn / Pause | Selection card | Minimap / Actions |

## 2. Mobile Touch Control Ergonomics

- **Preferred schemes:** Try tap/drag-to-move, swipe/flick, pull-back aim, auto-move with timed actions, one-thumb play, or contextual interact before adopting a virtual joystick.
- **Fallback virtual thumbstick:** Floating origin under thumb down, `40–56 px` visual travel, primary action `64–72 px`, secondary actions `48–56 px`, spaced `>= 12 px` apart, 2–3 action buttons max. Hide touch controls when a controller connects.
- **Prevent browser hijacks:** Apply `touch-action: none`, `user-select: none`, and `-webkit-touch-callout: none` on the game container.
- **Desktop visibility:** Show touch controls only when `(pointer: coarse)` or touch input is active.

## 3. Foldable Pose Matrix

| State | Layout Behavior |
| --- | --- |
| Closed (compact outer display) | Full playable game in compact layout; no cropped HUD |
| Book (fold upright) | Nothing vital on the fold; play on one half, map/inventory on the other |
| Tabletop (fold across) | Scene on upper half, touch controls on lower half |
| Fully open (either orientation) | Reveal more world or secondary panel instead of stretching phone UI |
| Transition between poses | Pause live play, cancel active touches, resize native render target, resume on clear tap |

Drive layout from size classes and OS fold regions rather than raw hinge angles. Keep gameplay playable without a hinge sensor.

## 4. Micro-Feedback and Motion Hygiene

- Pulse score/currency counters subtly (`scale 1.12 -> 1.0` over `120 ms`) on gains.
- Flash damage vignettes (`< 220 ms`, soft outer gradient) instead of blinding full-screen fills.
- Use `font-variant-numeric: tabular-nums` on every live timer, speedometer, and score readout.
- Keep number-formatting precision identical across title, HUD, and results screens (for example, do not display 3 decimals on results and 1 on title).
- On shared/kiosk devices, provide a session reset that clears the current run and player data while preserving accessibility settings and separate saves.
- Keep overlay enter/exit transitions snappy (`120–200 ms`) and interruptible so Pause and Restart respond immediately.

## 5. Zero-HTML MSDF Canvas UI Checklist

- Render text from an embedded `.ttf`-backed MSDF/SDF font atlas or crisp rasterized glyph atlas at native resolution (avoid hand-coded blocky bitmap fonts unless pixel art is explicitly specified).
- Draw rounded panels, pills, borders, and drop shadows with a **single-quad 2D SDF shader** (`sdRoundedBox` + `fwidth` anti-aliasing) or single-pass 9-slice quads—never stitch overlapping translucent corner caps over a center rectangle, which leaves dark vertical seams.
- Keep UI out of scene post-processing (bloom/grain/vignette) unless the UI lives diegetically in 3D space.
- Update pointer hit-testing rectangles on resize and keep layout specs in `.screen.json`.
