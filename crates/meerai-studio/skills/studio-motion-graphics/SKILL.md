# Studio Motion Graphics

Author crisp, choreographed, code-driven motion graphics using `.motion.json`, Motion Canvas (MIT), Remotion, SVG/Canvas, and `dotLottie v2` state machines.

## 1. Motion Design Laws

- **Physics-based easing:** Use springs (`stiffness`, `damping`, `mass`) or deliberate cubic-bezier curves from [choreography-and-curves.md](choreography-and-curves.md). Reserve `linear` strictly for continuous progress bars, constant rotations, and scrubbing.
- **Multi-property choreographed entrances:** Combine at least two properties (for example opacity + subtle vertical rise + slight scale settle) with staggered `40–80 ms` offsets instead of popping elements onto the screen simultaneously.
- **Layered depth stack:** Compose frames back-to-front: ambient gradient/mesh background -> structural grid/shapes -> hero media/UI card -> crisp kinetic typography -> subtle grain/vignette finish.
- **Deterministic frame evaluation:** Drive every transform strictly from timeline time `t` (`time_ms` / `frame`) with zero `Date.now()` or unseeded `Math.random()`.

## 2. Format and Interactive State Workflows

- **`.motion.json` compositions:** Store layers, timing, keyframes, and easing curves under `assets/motion/`. Preview and scrub directly in `MotionEditorView` with live safe-area overlays.
- **Aspect reframing:** Verify `16:9` (`1920x1080`), `9:16` (`1080x1920`), and `1:1` (`1080x1080`) safe-area margins via `/motion/reframe` before exporting.
- **`dotLottie v2` state machines:** Keep interactive UI animation states (`idle`, `hover`, `press`, `success`, `error`) crisp and testable with `/motion/dotlottie-step`.
- **Codegen:** Scaffold Motion Canvas (`*.ts`) or opt-in Remotion (`*.tsx`) generators directly from verified `.motion.json` documents.

## Verification

1. Run `studio-inspect_motion` to inspect the filmstrip, onion-skin composite, easing ratio, simultaneous entrance groups, unreachable `dotLottie` states, and `16:9` / `9:16` / `1:1` clipping.
2. Inspect start (`0%`), mid-transition (`35%`), settle (`80%`), and final hold frames for overlap or clipping.
3. Confirm zero clipped IDs in `/motion/reframe` across `16:9`, `9:16`, and `1:1`, WCAG AA contrast (`>= 4.5:1`), and beat sync (`+/- 1 frame`).
4. Report exported paths, easing/spring presets used, aspect checks, and any open polish defects.

## References

- [choreography-and-curves.md](choreography-and-curves.md) — cubic-bezier lookup table, spring presets, kinetic typography rhythm, and verification checklist.
