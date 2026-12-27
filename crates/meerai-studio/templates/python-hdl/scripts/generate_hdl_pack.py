#!/usr/bin/env python3
"""Generate open-standard starter HDL/IC deliverables using Python stdlib only."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

RTL = """`timescale 1ns/1ps
`default_nettype none

module alu8 #(
    parameter WIDTH = 8
) (
    input  logic             clk,
    input  logic             rst_n,
    input  logic             op_sub,
    input  logic [WIDTH-1:0] a,
    input  logic [WIDTH-1:0] b,
    output logic [WIDTH-1:0] y
);
    logic [WIDTH-1:0] comb_y;

    always_comb begin
        comb_y = a + b;
        if (op_sub) begin
            comb_y = a - b;
        end
    end

    always_ff @(posedge clk or negedge rst_n) begin
        if (!rst_n) begin
            y <= '0;
        end else begin
            y <= comb_y;
        end
    end
endmodule

`default_nettype wire
"""

SDC = "\n".join(
    [
        "create_clock -name sys_clk -period 10.0 [get_ports clk]",
        "set_input_delay -clock sys_clk 2.0 [get_ports {op_sub a b}]",
        "set_output_delay -clock sys_clk 2.0 [get_ports y]",
        "set_false_path -from [get_ports rst_n]",
        "",
    ]
)

VCD = "\n".join(
    [
        "$timescale 1ns $end",
        "$scope module alu8_tb $end",
        "$var wire 1 ! clk $end",
        "$var wire 1 \" rst_n $end",
        "$var wire 8 # y $end",
        "$upscope $end",
        "$enddefinitions $end",
        "#0",
        "0!",
        "0\"",
        "b00000000 #",
        "#5",
        "1!",
        "#10",
        "0!",
        "1\"",
        "#15",
        "1!",
        "b00001100 #",
        "#20",
        "0!",
        "#25",
        "1!",
        "b00010010 #",
        "",
    ]
)

DEF = "\n".join(
    [
        "VERSION 5.8 ;",
        "DESIGN alu8 ;",
        "UNITS DISTANCE MICRONS 1000 ;",
        "DIEAREA ( 0 0 ) ( 80000 60000 ) ;",
        "COMPONENTS 36 ;",
        "END COMPONENTS",
        "PINS 27 ;",
        "END PINS",
        "NETS 58 ;",
        "END NETS",
        "",
    ]
)

TIMING_CALC = {
    "id": "alu8-sta-01",
    "title": "Preliminary ALU8 Timing & Power Budget",
    "discipline": "hdl_sta",
    "designCode": "sky130 preliminary",
    "units": "ns / mW",
    "datum": "100 MHz target",
    "checks": [
        {
            "id": "setup_period",
            "label": "Critical path vs clock period",
            "demand": 6.4,
            "capacity": 10.0,
            "unit": "ns",
            "equation": "Tpath / Tclk <= 1.0",
            "notes": "Preliminary estimate; full OpenSTA signoff required.",
        },
        {
            "id": "power",
            "label": "Dynamic power budget",
            "demand": 1.2,
            "capacity": 5.0,
            "unit": "mW",
            "equation": "Pdyn / Pbudget <= 1.0",
            "notes": "Preliminary estimate only.",
        },
    ],
}

OUTPUTS = {
    "rtl/alu8.sv": RTL,
    "constraints/alu8.sdc": SDC,
    "waves/alu8_tb.vcd": VCD,
    "layout/alu8.def": DEF,
    "calcs/timing_power.calc.json": json.dumps(TIMING_CALC, indent=2) + "\n",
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
        print(f"missing generated HDL files: {', '.join(missing)}", file=sys.stderr)
        return 1
    assert "module alu8" in (ROOT / "rtl/alu8.sv").read_text(encoding="utf-8")
    assert "create_clock" in (ROOT / "constraints/alu8.sdc").read_text(encoding="utf-8")
    assert "$enddefinitions" in (ROOT / "waves/alu8_tb.vcd").read_text(encoding="utf-8")
    assert "DIEAREA" in (ROOT / "layout/alu8.def").read_text(encoding="utf-8")
    json.loads((ROOT / "calcs/timing_power.calc.json").read_text(encoding="utf-8"))
    print("HDL starter pack verified.")
    return 0


def main() -> int:
    if "--check" in sys.argv[1:]:
        return check()
    generate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
