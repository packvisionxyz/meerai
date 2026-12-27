#!/usr/bin/env python3
"""Generate open-standard starter AEC deliverables using Python stdlib only."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

FLOOR_PLAN_DXF = "\n".join(
    [
        "0", "SECTION", "2", "HEADER",
        "9", "$ACADVER", "1", "AC1027",
        "9", "$INSUNITS", "70", "4",
        "0", "ENDSEC",
        "0", "SECTION", "2", "TABLES",
        "0", "TABLE", "2", "LAYER",
        "0", "LAYER", "2", "A-WALL",
        "0", "LAYER", "2", "A-DOOR",
        "0", "LAYER", "2", "A-GRID",
        "0", "ENDTAB",
        "0", "ENDSEC",
        "0", "SECTION", "2", "ENTITIES",
        "0", "LWPOLYLINE", "8", "A-WALL", "70", "1",
        "10", "0.0", "20", "0.0",
        "10", "12000.0", "20", "0.0",
        "10", "12000.0", "20", "8000.0",
        "10", "0.0", "20", "8000.0",
        "0", "LINE", "8", "A-WALL",
        "10", "6000.0", "20", "0.0",
        "11", "6000.0", "21", "8000.0",
        "0", "LINE", "8", "A-GRID",
        "10", "-1000.0", "20", "4000.0",
        "11", "13000.0", "21", "4000.0",
        "0", "ARC", "8", "A-DOOR",
        "10", "2000.0", "20", "0.0",
        "40", "900.0", "50", "0.0", "51", "90.0",
        "0", "ENDSEC",
        "0", "EOF", "",
    ]
)

MASSING_IFC = """ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');
FILE_NAME('massing.ifc','2026-01-01T00:00:00',('{{project_name}}'),('Meerai Studio'),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0001',$,'{{project_name}}',$,$,$,$,$,#2);
#2=IFCUNITASSIGNMENT((#3,#4));
#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#4=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#5=IFCSITE('0002',$,'Main Parcel',$,$,$,$,$,.ELEMENT.,$,$,$,$,$);
#6=IFCBUILDING('0003',$,'Primary Building',$,$,$,$,$,.ELEMENT.,$,$,$);
#7=IFCBUILDINGSTOREY('0004',$,'Level 01',$,$,$,$,$,.ELEMENT.,0.0);
#8=IFCSPACE('0005',$,'Main Hall',$,$,$,$,$,.ELEMENT.,$,$);
#9=IFCWALL('0006',$,'Perimeter North',$,$,$,$,$);
#10=IFCWALL('0007',$,'Perimeter South',$,$,$,$,$);
#11=IFCSLAB('0008',$,'Ground Slab',$,$,$,$,$);
#12=IFCBEAM('0009',$,'Primary Girder',$,$,$,$,$);
ENDSEC;
END-ISO-10303-21;
"""

PARCEL_GEOJSON = {
    "type": "FeatureCollection",
    "features": [
        {
            "type": "Feature",
            "properties": {"name": "Site Parcel", "kind": "parcel", "datum": "WGS84"},
            "geometry": {
                "type": "Polygon",
                "coordinates": [
                    [
                        [-122.4000, 37.7800, 10.0],
                        [-122.3992, 37.7800, 10.4],
                        [-122.3992, 37.7806, 11.2],
                        [-122.4000, 37.7806, 10.8],
                        [-122.4000, 37.7800, 10.0],
                    ]
                ],
            },
        },
        {
            "type": "Feature",
            "properties": {"name": "Service Access", "kind": "road"},
            "geometry": {
                "type": "LineString",
                "coordinates": [
                    [-122.4002, 37.7803, 10.2],
                    [-122.3994, 37.7803, 10.7],
                ],
            },
        },
        {
            "type": "Feature",
            "properties": {"name": "BM-01", "kind": "benchmark"},
            "geometry": {"type": "Point", "coordinates": [-122.4000, 37.7800, 10.0]},
        },
    ],
}

BEAM_CALC = {
    "id": "beam-check-01",
    "title": "Preliminary Primary Girder Check",
    "discipline": "structural",
    "designCode": "AISC 360 (preliminary)",
    "units": "kN, kN-m, mm",
    "datum": "EL +0.000",
    "checks": [
        {
            "id": "flexure",
            "label": "Bending moment check",
            "demand": 145.0,
            "capacity": 210.0,
            "unit": "kN-m",
            "equation": "Mu / phiMn <= 1.0",
            "notes": "Preliminary gravity load estimate; PE sign-off required.",
        },
        {
            "id": "shear",
            "label": "Shear capacity check",
            "demand": 82.0,
            "capacity": 160.0,
            "unit": "kN",
            "equation": "Vu / phiVn <= 1.0",
            "notes": "Preliminary check only.",
        },
    ],
}

TAKEOFF_BOQ = {
    "project": "{{project_name}}",
    "currency": "USD",
    "contingencyPct": 10.0,
    "items": [
        {
            "code": "03-100",
            "division": "03 Concrete",
            "description": "Slab-on-grade concrete",
            "unit": "m3",
            "quantity": 19.2,
            "unitRate": 165.0,
        },
        {
            "code": "05-120",
            "division": "05 Metals",
            "description": "Structural steel girder",
            "unit": "kg",
            "quantity": 840.0,
            "unitRate": 3.4,
        },
        {
            "code": "09-200",
            "division": "09 Finishes",
            "description": "Interior partition finish",
            "unit": "m2",
            "quantity": 64.0,
            "unitRate": 42.0,
        },
    ],
}

OUTPUTS = {
    "drawings/floor_plan.dxf": FLOOR_PLAN_DXF,
    "models/massing.ifc": MASSING_IFC,
    "site/parcel.geojson": json.dumps(PARCEL_GEOJSON, indent=2) + "\n",
    "calcs/beam_check.calc.json": json.dumps(BEAM_CALC, indent=2) + "\n",
    "schedules/takeoff.boq.json": json.dumps(TAKEOFF_BOQ, indent=2) + "\n",
}


def generate() -> None:
    for rel, content in OUTPUTS.items():
        path = ROOT / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        print(f"wrote {rel}")


def check() -> int:
    missing = [rel for rel in OUTPUTS if not (ROOT / rel).is_file()]
    if missing:
        print(f"missing generated AEC files: {', '.join(missing)}", file=sys.stderr)
        return 1
    assert "ISO-10303-21" in (ROOT / "models/massing.ifc").read_text(encoding="utf-8")
    assert "SECTION" in (ROOT / "drawings/floor_plan.dxf").read_text(encoding="utf-8")
    for rel in ("site/parcel.geojson", "calcs/beam_check.calc.json", "schedules/takeoff.boq.json"):
        json.loads((ROOT / rel).read_text(encoding="utf-8"))
    print("AEC starter pack verified.")
    return 0


def main() -> int:
    if "--check" in sys.argv[1:]:
        return check()
    generate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
