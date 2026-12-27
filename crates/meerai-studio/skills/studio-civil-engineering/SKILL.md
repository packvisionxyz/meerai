# Studio Civil & Structural Engineering Craft

Use this skill for site grading, GeoJSON parcels and alignments, structural calculation sheets, CAD plans, and civil BOQ takeoffs.

- Keep deliverables in open standards: `.geojson` (`site/`), `.dxf` (`drawings/`), `.ifc` (`models/`), `.calc.json` (`calcs/`), and `.boq.json` (`schedules/`).
- Declare the coordinate reference system (WGS84 lon/lat or projected datum), vertical datum, and unit system in `CONSTITUTION.md` and every calc sheet.
- Keep QGIS, FreeCAD, and Speckle MCPs optional; generate reproducible site packs and calc sheets with Python scripts.
- Treat all structural, geotechnical, drainage, and slope checks as preliminary drafts requiring licensed Professional Engineer (PE) sign-off before construction.

## Verification

- Run `studio_inspect_geojson`, `studio_inspect_dxf`, `studio_evaluate_calc_sheet`, and `studio_evaluate_boq` on every generated artifact.
- Confirm closed polygon rings, explicit CRS/units/datum, utilization `demand / capacity <= 1.0`, and zero unresolved warnings.

## References

- [Site and Structural Calculation Conventions](site-and-structural-calcs.md) — GeoJSON geometry, `.calc.json`, and QA checks.
