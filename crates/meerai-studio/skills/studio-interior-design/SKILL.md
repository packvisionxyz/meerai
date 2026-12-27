# Studio Interior Design Craft

Use this skill for interior space planning, furniture ergonomics, material/color palettes, 3-layer lighting design, and FF&E schedules.

- Keep furniture proportions grounded in metric clearances and verify glare/viewing angles for screens and glazing.
- Express reusable color, finish, and surface palettes using W3C DTCG semantic tokens in `assets/design/`.
- Specify layered ambient, task, and accent lighting with explicit Kelvin color temperature (CCT) and CRI targets.
- Track Furniture, Fixtures, and Equipment (FF&E) in `.boq.json` with dimensions, finish codes, unit prices, and lead times.
- Keep Blender and image-generation MCPs optional; author `.dxf` layouts, 3D staging, and schedules directly with code.

## Verification

- Run `studio_inspect_dxf` and `studio_evaluate_boq` on room plans and FF&E schedules.
- Confirm walkways remain 900–1200 mm, CRI is at least 90 for living/task areas, and BOQ totals have zero missing units.

## References

- [Lighting & FF&E Specification](lighting-and-ffe.md) — CCT/CRI guidance, room ergonomics, and FF&E schedule fields.
