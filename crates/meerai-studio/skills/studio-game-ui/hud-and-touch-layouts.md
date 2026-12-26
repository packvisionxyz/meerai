# Genre HUD Templates, Touch Controls & Ergonomics

## 1. Genre HUD Placement Reference

| Genre | Top-Left | Top-Right | Bottom-Left | Bottom-Right |
| --- | --- | --- | --- | --- |
| Action / Third-Person | Health / Stamina bars | Score / Wave / Pause | Movement stick (touch) | Ability / Attack pads |
| First-Person / Shooter | Compass / Objective | Minimap / Pause | Armor / Health | Ammo / Reload |
| Platformer / Arcade | Hearts / Lives | Score / Timer / Mute | Left / Right pad (touch) | Jump / Dash pads |
| Racing / Flight | Position / Lap | Speed / Time / Pause | Steer pad (touch) | Boost / Brake |
| Strategy / Builder | Resources | Tech / Turn / Pause | Selection card | Minimap / Actions |

## 2. Mobile Touch Control Ergonomics

- **Virtual thumbstick:** Floating origin under thumb down prevents awkward fixed-circle misses; clamp visual knob travel to `40–56 px`.
- **Action cluster:** Place primary action (`Jump` / `Fire`) largest (`64–72 px`) near the right thumb arc; keep secondary actions (`Dash` / `Reload`) `48–56 px` spaced at least `12 px` apart.
- **Prevent browser hijacks:** Apply `touch-action: none`, `user-select: none`, and `-webkit-touch-callout: none` on the game container.
- **Hide when idle on desktop:** Show touch controls only when a coarse pointer or touch event is detected (`(pointer: coarse)`).

## 3. Micro-Feedback & Motion Hygiene

- Pulse score/currency counters subtly (`scale 1.12 -> 1.0` over `120 ms`) on gains.
- Flash damage vignettes (`< 220 ms`, soft outer gradient) instead of blinding full-screen fills.
- Use `font-variant-numeric: tabular-nums` on every live timer, speedometer, and score readout.
- Keep overlay enter/exit transitions snappy (`120–200 ms`) so Pause and Restart feel instantaneous.

## 4. Zero-HTML MSDF Canvas UI Checklist

- Render text from a single crisp MSDF font atlas for sharp scaling across any DPI.
- Batch rounded panels and borders with SDF shaders or single-pass 9-slice quads.
- Support explicit pointer hit-testing rectangles updated on resize, never hard-coded pixel positions.
- Keep UI layout specs in `.screen.json` so Studio validates safe-area clipping across viewports.
