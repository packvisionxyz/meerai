# Studio PCB & Electronics Craft

Use this skill for KiCad schematics, PCB layouts, Gerber fabrication packages, SPICE simulations, and BOM engineering.

- Keep deliverables in open formats: `.kicad_sch` (`schematics/`), `.kicad_pcb` (`pcb/`), `.gbr` (`gerbers/`), `.cir`/`.sp` (`sim/`), and `.bom.json` (`bom/`).
- Snap schematic pins and wires to a 1.27 mm (50 mil) grid and lock the project KiCad version dialect consistently.
- Avoid raw regex/`sed` mutation of complex S-expression geometry; generate or update files via structured Python tooling.
- Keep KiCad, ngspice, and Freerouting MCPs optional; inspect outputs with Studio's built-in EDA tools when external CLIs are absent.
- Mark all schematics, layouts, Gerbers, and netlists as preliminary drafts requiring ERC, DRC, DFM, and qualified EE review before fabrication.

## Verification

- Run `studio_inspect_schematic`, `studio_inspect_pcb`, `studio_inspect_gerber`, `studio_inspect_spice`, and `studio_evaluate_bom` on generated artifacts.
- When `kicad-cli` is approved and installed, run headless ERC and DRC with `--refill-zones --schematic-parity` before exporting Gerbers.

## References

- [Schematic, PCB & DFM Checklist](schematic-pcb-dfm.md) — ERC/DRC parity, decoupling, differential pairs, and fab minimums.
