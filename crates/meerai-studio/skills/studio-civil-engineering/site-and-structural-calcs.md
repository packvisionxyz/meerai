# Site and Structural Calculation Conventions

## GeoJSON Site Data (`.geojson`)

- Use WGS84 `[lon, lat, elevation_m]` or document projected planar coordinates clearly in `CONSTITUTION.md`.
- Close every `Polygon` ring (first vertex equals last vertex).
- Attach meaningful `properties` objects (`name`, `kind`, `slope_pct`, `datum`, `surface`).
- Separate parcels (`Polygon`), roads/utilities/alignments (`LineString`), and benchmarks/boreholes (`Point`).

## Calculation Sheets (`.calc.json`)

Every `.calc.json` file must include:

- `id`, `title`, `discipline` (`structural`, `geotech`, `hydrology`, `grading`), `designCode`, `units`, and `datum`.
- `checks[]` with `id`, `label`, `demand`, `capacity` (> 0), `unit`, `equation`, and `notes`.
- Verify utilization `demand / capacity <= 1.0`. Never silence or fudge a failing check; adjust section/grade or escalate for PE review.

## Civil BOQ Takeoff (`.boq.json`)

Track earthworks (`31 Earthwork`), utilities (`33 Utilities`), concrete (`03 Concrete`), paving (`32 Exterior Improvements`), and contingency explicitly.
