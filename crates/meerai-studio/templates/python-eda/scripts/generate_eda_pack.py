#!/usr/bin/env python3
"""Generate open-standard starter EDA/PCB deliverables using Python stdlib only."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

SCHEMATIC = """(kicad_sch (version 20231120) (generator "meerai-studio") (paper "A4")
  (symbol (lib_id "Device:R") (property "Reference" "R1") (property "Value" "1k"))
  (symbol (lib_id "Device:C") (property "Reference" "C1") (property "Value" "100nF"))
  (symbol (lib_id "power:GND") (property "Reference" "#PWR01"))
  (symbol (lib_id "power:PWR_FLAG") (property "Reference" "#FLG01"))
  (label "VCC_3V3")
  (global_label "SIG_OUT")
)
"""

PCB = """(kicad_pcb (version 20240108)
  (layers
    (0 "F.Cu" signal)
    (31 "B.Cu" signal)
    (44 "Edge.Cuts" user)
  )
  (net 0 "")
  (net 1 "GND")
  (net 2 "VCC_3V3")
  (net 3 "SIG_OUT")
  (gr_rect (start 0 0) (end 50 30) (layer "Edge.Cuts"))
  (footprint "Resistor_SMD:R_0603" (at 14 15) (fp_text reference "R1"))
  (footprint "Capacitor_SMD:C_0603" (at 28 15) (fp_text reference "C1"))
  (segment (start 14 15) (end 28 15) (width 0.25) (layer "F.Cu"))
  (segment (start 28 15) (end 40 22) (width 0.25) (layer "B.Cu"))
  (via (at 28 15) (size 0.6) (drill 0.3))
)
"""

GERBER = "\n".join(
    [
        "%FSLAX46Y46*%",
        "%MOMM*%",
        "%ADD10C,0.2500*%",
        "X140000Y150000D02*",
        "X280000Y150000D01*",
        "X400000Y220000D01*",
        "X280000Y150000D03*",
        "M02*",
        "",
    ]
)

SPICE = "\n".join(
    [
        "* {{project_name}} RC low-pass filter",
        "V1 in 0 AC 1",
        "R1 in out 1k",
        "C1 out 0 100n",
        ".ac dec 20 10 1Meg",
        ".end",
        "",
    ]
)

BOM = {
    "project": "{{project_name}}",
    "currency": "USD",
    "buildQuantity": 10,
    "items": [
        {
            "designator": "R1",
            "mpn": "RC0603FR-071KL",
            "footprint": "R_0603",
            "value": "1k",
            "quantity": 1,
            "unitPrice": 0.02,
            "dnp": False,
        },
        {
            "designator": "C1",
            "mpn": "CL10B104KB8NNNC",
            "footprint": "C_0603",
            "value": "100nF",
            "quantity": 1,
            "unitPrice": 0.03,
            "dnp": False,
        },
    ],
}

OUTPUTS = {
    "schematics/top.kicad_sch": SCHEMATIC,
    "pcb/board.kicad_pcb": PCB,
    "gerbers/top_cu.gbr": GERBER,
    "sim/filter.cir": SPICE,
    "bom/parts.bom.json": json.dumps(BOM, indent=2) + "\n",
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
        print(f"missing generated EDA files: {', '.join(missing)}", file=sys.stderr)
        return 1
    assert "(kicad_sch" in (ROOT / "schematics/top.kicad_sch").read_text(encoding="utf-8")
    assert "(kicad_pcb" in (ROOT / "pcb/board.kicad_pcb").read_text(encoding="utf-8")
    assert "M02*" in (ROOT / "gerbers/top_cu.gbr").read_text(encoding="utf-8")
    assert ".end" in (ROOT / "sim/filter.cir").read_text(encoding="utf-8").lower()
    json.loads((ROOT / "bom/parts.bom.json").read_text(encoding="utf-8"))
    print("EDA starter pack verified.")
    return 0


def main() -> int:
    if "--check" in sys.argv[1:]:
        return check()
    generate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
