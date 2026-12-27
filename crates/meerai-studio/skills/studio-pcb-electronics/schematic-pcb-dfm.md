# Schematic, PCB & DFM Checklist

Based on open-source KiCad and standard 2/4-layer fabrication capabilities.

## Schematic & Netlist Integrity

- Use consistent differential pair suffixes: either `_P` / `_N` or `+` / `-`, never mixed.
- Place `PWR_FLAG` on externally supplied power nets and explicit no-connect markers on intentional floating pins.
- Annotate every reference designator (zero `?` refs, zero duplicate refs) and verify schematic-to-PCB netlist parity.

## Decoupling & Power Distribution

- Place ceramic decoupling capacitors (0.1 uF + bulk) directly adjacent to IC power pins.
- Route short, wide traces or side-by-side vias to ground/power planes to minimize loop inductance.
- Size power rails for current draw and temperature rise rather than default signal widths.

## Differential Pairs & Impedance

- Define stackup and dielectric constant first, then compute trace width/gap with a fab impedance calculator.
- Keep an unbroken continuous reference ground plane underneath high-speed pairs; avoid crossing plane splits.
- Skew-tune intra-pair lengths tightly on USB, Ethernet, CAN, or LVDS lines.

## Standard DFM Floors (2/4-layer FR4)

- Track width / clearance: >= 0.100 mm (4 mil); safer default 0.127 mm (5 mil).
- Via hole drill: >= 0.300 mm; pad diameter >= 0.450–0.500 mm.
- Copper to board edge: >= 0.300 mm (0.400 mm for V-cut panels).
- Solder mask dam: >= 0.100 mm between adjacent fine-pitch pads.
- Mounting holes: keep adequate mechanical keepout clearance around screw heads and washers.
- Refill all copper zones before Gerber and Drill export.
