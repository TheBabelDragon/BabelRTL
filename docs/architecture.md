# BabelRTL Architecture

## Goals

1. **Rust-native** – core compilation path has no mandatory dependency on C++ tools.
2. **Strongly typed IR** – every signal carries explicit width and signedness.
3. **Deterministic emission** – same IR always produces byte-identical Verilog.
4. **Optional external tools** – Yosys, Verilator, CIRCT, and vendor flows may be integrated later but are never required for `cargo test`.
5. **Extensible surfaces** – frontend and target traits allow future HDL and device support without rewriting the IR.

## Crate responsibilities

See README.md for the full table. IR is HDL-independent; validation is mandatory before emission; emission order follows IR insertion order.

## Limitations

No SV/VHDL parser, no sim engine, memory ports not lowered, latches unsupported in emitter, no external tool integration in core tests.

Sequential blocks are grouped by `(clock, reset-domain)`. Reset domains differ by signal, polarity, and async/sync mode; incompatible domains produce separate `always` blocks. Missing register/clock configuration fails emission with an explicit error. Constants and casts use Verilog-2001 forms only.
