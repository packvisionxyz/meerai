# Choreography, Easing Curves, and Spring Presets

## 1. Curated Cubic-Bezier Curves

| Feel | Curve `[x1, y1, x2, y2]` | Best For |
| --- | --- | --- |
| Crisp UI Enter | `[0.16, 1.0, 0.3, 1.0]` | Cards, callouts, lower thirds (`easeOutExpo` feel) |
| Snappy Exit | `[0.7, 0.0, 0.84, 0.0]` | Dismissals and scene wipes (`easeInExpo` feel) |
| Editorial Glide | `[0.22, 1.0, 0.36, 1.0]` | Camera pans, documentary titles, chart reveals |
| Smooth Morph | `[0.65, 0.0, 0.35, 1.0]` | Layout reflows and shape transitions |
| Subtle Overshoot | `[0.34, 1.56, 0.64, 1.0]` | Badges, icon pops, playful call-to-action pulses |

## 2. Spring Physics Presets

| Preset | `stiffness` | `damping` | `mass` | Character |
| --- | --- | --- | --- | --- |
| Snappy UI | `320` | `28` | `1.0` | Fast settle, minimal bounce |
| Editorial Smooth | `140` | `22` | `1.0` | Calm, weighted, zero jitter |
| Heavy Impact | `240` | `16` | `1.4` | Noticeable settle punch for title slams |
| Gentle Float | `90` | `14` | `1.0` | Ambient badges and floating cards |

## 3. Kinetic Typography & Rhythm

- Limit hero headlines to **<= 6 words** per beat; animate word or line masks with `40–70 ms` stagger.
- Keep reading holds long enough for comfortable voiceover alignment (`>= 2.0 s` for short lines, `>= 0.28 s` per word for captions).
- Never shrink body/caption text below `36 px` at `1080p`.
- Match major wipes, scale hits, and color flashes to measured audio beat markers (`+/- 1 frame`).

## 4. Visual Verification Checklist

- Check start (`0%`), mid-transition (`35%`), settle (`80%`), and final hold frames for overlap or clipping.
- Toggle `16:9`, `9:16`, and `1:1` safe-area guides and verify zero clipped IDs in `/motion/reframe`.
- Confirm background contrast maintains WCAG AA (`>= 4.5:1`) for caption plates and overlays.
