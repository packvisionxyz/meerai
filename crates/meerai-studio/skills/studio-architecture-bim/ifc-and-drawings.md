# IFC and DXF Conventions

## IFC4 Spatial Hierarchy

Maintain a complete spatial containment chain:

1. `IFCPROJECT` with declared `IFCUNITASSIGNMENT` (`IFCSIUNIT` or `IFCCONVERSIONBASEDUNIT`).
2. `IFCSITE` with parcel context and site elevation.
3. `IFCBUILDING` representing each structure.
4. `IFCBUILDINGSTOREY` for each floor level with elevation.
5. `IFCSPACE` for named rooms, plus elements (`IFCWALL`, `IFCSLAB`, `IFCBEAM`, `IFCCOLUMN`, `IFCDOOR`, `IFCWINDOW`, `IFCROOF`, `IFCSTAIR`).

## DXF Layer Naming

Use consistent AIA-style layers and always set `$INSUNITS` (4 = mm, 6 = m, 1 = inches, 2 = feet):

- `A-GRID` — structural grid lines and bubbles.
- `A-WALL` — exterior and interior wall outlines.
- `A-DOOR` — door frames and swing arcs.
- `A-GLAZ` — windows and curtain walls.
- `A-COLS` — columns and piers.
- `A-DIMS` — dimension lines and annotations.
- `A-ANNO` — room tags, north arrow, and title blocks.

## BOQ Schedule (`.boq.json`)

Use CSI/discipline divisions (`03 Concrete`, `04 Masonry`, `05 Metals`, `06 Wood`, `08 Openings`, `09 Finishes`), non-negative quantities and rates, explicit currency, and a documented contingency percentage.
