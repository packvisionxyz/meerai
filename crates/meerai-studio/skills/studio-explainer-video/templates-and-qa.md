# Explainer Archetypes, Safe Areas, and QA Gates

## Deterministic Visual Archetypes

| Archetype | Rendering Stack | Best For | Key Visual Signatures |
| --- | --- | --- | --- |
| Diagrammatic Vector | SVG + Canvas / Motion Canvas | Systems, workflows, comparisons | Clean flat geometry, color-coded connectors, spring reveals |
| 3D Technical Cutaway | Three.js WebGPU/WebGL2 | Hardware, architecture, product launches | Exploded assemblies, callout leader lines, smooth turntable orbits |
| Editorial / Map Motion | Canvas + SVG geo paths | History, economics, geography | Highlighted regions, dashed travel routes, animated data callouts |
| Math / Graph Animation | Canvas / WebGL shader curves | Algorithms, physics, ML intuition | Morphing axes, vector fields, progressive equation highlights |
| Kinetic Product Reel | Three.js + SVG typography | Feature demos, release announcements | Tight beat-synced cuts, crisp UI cards, bold headline slams |

## Dual-Aspect Safe Areas

| Format | Canvas Size | Title Safe Margin | Caption / UI Reserve |
| --- | --- | --- | --- |
| Landscape `16:9` | `1920x1080` | `96 px` horizontal, `54 px` vertical | Bottom `140 px` for captions |
| Vertical `9:16` (Reels/TikTok) | `1080x1920` | `65 px` (~6%) sides, `270 px` (~14%) top | Bottom `670 px` (~35%) and right `140 px` for platform chrome |

## Automated QA Gates

- **Frame-1 thumbnail hook:** Open on lit, legible motion readable muted at phone size—never fade from black on frame 1.
- **Contact-sheet pre-review:** Inspect a contact sheet covering every beat and frames flanking each cut before launching full-resolution renders.
- **Audio sync:** Total rendered frame duration matches mastered audio duration within `<= 1` frame.
- **Loudness:** Integrated loudness `-14 LUFS +/- 1 LU`, true peak `<= -1.0 dBTP`.
- **Readability:** Body/caption text `>= 36 px` on 1080p, WCAG AA contrast against background card or plate.
- **No dead frames:** Avoid static holds > 3 seconds without subtle motion, highlight progression, or camera drift.
- **Caption pacing:** Keep lines <= 42 characters, max 2 lines on screen, synchronized to measured beat start/end.
