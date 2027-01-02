# Studio Home Design Craft

Use this skill for residential floor plans, room zoning, circulation ergonomics, massing, and renovation BOQ estimates.

- Declare units (`mm`, `m`, `ft`, or `in`), north angle, and floor datum in `CONSTITUTION.md`, `.ifc`, and `.dxf` `$INSUNITS`.
- Design around metric residential ergonomics (Neufert/NKBA guidelines) and check door-swing and fixture conflicts early.
- Keep Blender/Bonsai and FreeCAD MCPs optional; generate parametric `.dxf`, `.ifc`, `.glb`, and `.boq.json` files with scripts.
- Flag structural, egress, stair, MEP, fire, and code outputs as preliminary drafts requiring licensed architect or PE review before construction.

## Verification

- Run `studio-inspect_dxf`, `studio-inspect_ifc`, and `studio-evaluate_boq` on generated plans, models, and schedules.
- Confirm zero parse errors, explicit units, realistic circulation clearances, and visible architect/PE review flags.

## References

- [Residential Ergonomics & Clearances](residential-ergonomics.md) — corridor, kitchen, bedroom, bathroom, and stair sizing.
