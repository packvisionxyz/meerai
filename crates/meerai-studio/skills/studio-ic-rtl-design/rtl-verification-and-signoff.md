# RTL Verification & Signoff Guide

## Synthesizable Coding Guardrails

- Prefer explicit SystemVerilog `logic` signals, parameterized bit widths, and enumerated FSM states with a safe default/recovery branch.
- Use asynchronous assert, synchronous deassert reset trees unless architecture specifies otherwise.
- Guard against X-propagation in simulation by initializing resettable registers cleanly.
- Never mix blocking (`=`) and non-blocking (`<=`) assignments within the same `always` block.

## Clock Domain Crossings (CDC)

- Single-bit slow control signals: minimum 2-stage flip-flop synchronizer with `ASYNC_REG` / false-path annotation.
- Multi-bit data buses: Gray-coded pointers or asynchronous FIFO / ready-valid handshake; never synchronize multi-bit binary buses bit-by-bit.

## Verification & Timing

- Build self-checking testbenches (SystemVerilog assertions or Cocotb) that emit `.vcd` waveforms and exit non-zero on mismatch.
- Author complete `.sdc` constraints: `create_clock` period, `set_input_delay`, `set_output_delay`, and reviewed `set_false_path` / `set_multicycle_path` exceptions.
- Inspect `.vcd` traces for unexpected `X`/`Z` propagation across data and control paths.

## Physical Implementation & Signoff (ASIC/FPGA)

- Maintain clean `DIEAREA`, `UNITS DISTANCE MICRONS`, pin placement, and power grid planning in DEF/LEF.
- For open-PDK ASIC flows (for example SkyWater `sky130` via OpenLane/OpenROAD), require clean STA (setup/hold), DRC, LVS, and antenna checks before tapeout.
