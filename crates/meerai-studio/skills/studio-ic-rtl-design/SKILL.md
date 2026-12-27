# Studio IC, ASIC & FPGA RTL Craft

Use this skill for synthesizable Verilog/SystemVerilog RTL, self-checking testbenches, VCD waveforms, SDC timing constraints, and LEF/DEF floorplans.

- Start every RTL module with `` `timescale `` and `` `default_nettype none `` to prevent implicit 1-bit wire bugs.
- Separate sequential logic (`always_ff` with non-blocking `<=`) from combinational logic (`always_comb` with blocking `=` and full default assignments to avoid latches).
- Synchronize every asynchronous clock domain crossing (CDC) with a 2-flop synchronizer or explicit handshake FIFO.
- Keep Verilator, Yosys, OpenLane/OpenROAD, and KLayout MCPs optional; author deterministic generators and self-checking tests directly.
- Mark all RTL, SDC, and layout outputs as preliminary drafts requiring simulation, formal verification, STA, DRC, and LVS signoff before tapeout.

## Verification

- Run `studio_inspect_rtl`, `studio_inspect_sdc`, `studio_inspect_vcd`, and `studio_inspect_ic_layout` on generated artifacts.
- When approved and installed, run `verilator --lint-only -Wall` and Yosys synthesis frontend checks with zero latch/width warnings.

## References

- [RTL Verification & Signoff Guide](rtl-verification-and-signoff.md) — coding guardrails, CDC, SDC timing, and RTL-to-GDSII gates.
