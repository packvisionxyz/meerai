# Studio Motion Graphics

Author crisp, choreographed, code-driven motion graphics using `.motion.json`, Motion Canvas (MIT), Remotion, SVG/Canvas, and `dotLottie v2` state machines.

## 1. Motion Design Laws

- **Never use flat linear easing for hero movement:** Always pick physics-based springs (`stiffness`, `damping`, `mass`) or deliberate cubic-bezier curves (`choreography-and-curves.md`). Reserve `linear` strictly for continuous progress bars, rotations, and scrubbing.
- **Multi-property choreographed entrances:** Combine at least two properties (for example opacity + subtle vertical rise + slight scale settle) with staggered `40–80 ms` offsets instead of popping elements onto the screen simultaneously.
- **Layered depth stack:** Compose frames back-to-front: ambient gradient/mesh background -> structural grid/shapes -> hero media/UI card -> crisp kinetic typography -> subtle grain/vignette finish.
- **Deterministic frame evaluation:** Drive every transform strictly from timeline time `t` (`time_ms` / `frame`) with zero `Date.now()` or unseeded `Math.random()`.

## 2. Format & Interactive State Workflows

- **`.motion.json` compositions:** Store layers, timing, keyframes, and easing curves under `assets/motion/`. Preview and scrub directly in `MotionEditorView` with live safe-area overlays.
- **Dual/triple aspect reframing:** Verify `16:9` (`1920x1080`), `9:16` (`1080x1920`), and `1:1` (`1080x1080`) safe-area margins via Studio's `/motion/reframe` endpoint before exporting.
- **`dotLottie v2` state machines:** Keep interactive UI animation states (`idle`, `hover`, `press`, `success`, `error`) crisp and testable with `/motion/dotlottie-step`.
- **Codegen:** Scaffold Motion Canvas (`*.ts`) or opt-in Remotion (`*.tsx`) generators directly from verified `.motion.json` documents.

## References

- `choreography-and-curves.md` — cubic-bezier lookup table, spring presets, kinetic typography rhythm, and QA checklist.
