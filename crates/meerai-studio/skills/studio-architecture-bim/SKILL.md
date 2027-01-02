# Studio Architecture & BIM Craft

Use this skill for architectural modeling, CAD drawings, space planning, and Bill of Quantities workflows.

- Keep deliverables in open standards: `.ifc` (`models/`), `.dxf` (`drawings/`), `.glb` (`renders/` or `models/`), `.boq.json` (`schedules/`), and Markdown notes (`specs/`).
- Declare the project unit system (`mm`, `m`, `ft`, or `in`), north angle, and level datum in `CONSTITUTION.md`, IFC headers, and DXF `$INSUNITS`.
- Keep Blender/Bonsai, FreeCAD, and Speckle MCPs optional; generate deterministic parametric files with Python or Three.js scripts when no CAD MCP is enabled.
- Flag egress, fire, accessibility, structural, and code-compliance outputs as preliminary drafts requiring licensed architect or PE review before construction.

## Verification

- Run `studio-inspect_ifc`, `studio-inspect_dxf`, and `studio-evaluate_boq` on every generated or edited file before marking a ticket ready for review.
- Confirm zero parse errors, explicit units/datums, non-negative BOQ quantities and rates, and visible PE/architect review flags.

## References

- [IFC and DXF Conventions](ifc-and-drawings.md) — spatial hierarchy, layer names, and BOQ structure.
