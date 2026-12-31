# BabelRTL

**Rust-native hardware compilation foundation for BabelStack.**

BabelRTL provides a strongly typed, Verilog-independent hardware intermediate representation (IR), a deterministic Verilog emitter, structural validation, and a CLI — all implemented in pure Rust. External tools (Yosys, Verilator, CIRCT, vendor toolchains) are optional and are **not** required for core builds or tests.

## Status

Foundation release (`0.1.0`). The IR, validator, and Verilog emitter are functional and covered by unit and integration tests. SystemVerilog/VHDL frontends, aggressive optimization, and FPGA/ASIC targets are defined as interfaces only.

## Workspace crates

| Crate | Responsibility |
|-------|----------------|
| `babelrtl-core` | Identifiers, spans, shared errors |
| `babelrtl-types` | Widths, signedness, operators, type inference |
| `babelrtl-ir` | Hardware IR (modules, signals, expressions, memories) |
| `babelrtl-verify` | Validation: widths, references, clocks/resets, duplicates |
| `babelrtl-verilog` | Deterministic Verilog-2001 style emitter |
| `babelrtl-frontend` | Frontend trait (SV/VHDL not implemented yet) |
| `babelrtl-opt` | Pass infrastructure + identity/prune passes |
| `babelrtl-sim` | Simulation backend trait (optional tools) |
| `babelrtl-targets` | FPGA/ASIC target trait (optional tools) |
| `babelrtl-cli` | `babelrtl` CLI binary |

## Supported IR constructs

- Combinational logic (wires, continuous assignments, expressions)
- Registers (edge-triggered) with optional sync/async reset
- Clock and reset declarations
- Integer / bit-vector arithmetic and comparisons
- Memories (declaration only in foundation)
- Finite-state machines (encoded as state register + combinational logic)
- Explicit signal widths and signedness

## Quick start

```bash
# Build and test the workspace (no external tools required)
cargo test --workspace

# Validate a built-in example
cargo run -p babelrtl-cli -- validate adder
cargo run -p babelrtl-cli -- validate counter

# Emit Verilog to stdout
cargo run -p babelrtl-cli -- emit adder
cargo run -p babelrtl-cli -- emit counter -o counter.v

# Capability summary
cargo run -p babelrtl-cli -- info
```

### Example: emitted adder

```verilog
module adder (
    a,
    b,
    sum
);

    input [7:0] a;
    input [7:0] b;
    output [7:0] sum;

    assign sum = (a + b);

endmodule
```

## Architecture

```
Source (future SV/VHDL) --> Frontend trait --> IR (babelrtl-ir)
                                                    |
                    +-------------------------------+----------------------+
                    v                               v                      v
              babelrtl-opt                   babelrtl-verify         babelrtl-verilog
              (passes)                       (diagnostics)           (deterministic .v)
                    |                               |                      |
                    +-------------------------------+----------------------+
                                                    v
                                              CLI / tests
```

- **IR is HDL-independent.** Frontends lower into IR; the Verilog emitter is one backend among potential others.
- **Validation is mandatory before emission** in the CLI path.
- **Determinism:** emission order follows IR insertion order (`IndexMap` / `Vec`).

## Limitations (honest)

- No SystemVerilog or VHDL parser yet (`babelrtl-frontend` is interface-only).
- No behavioral simulation engine; `babelrtl-sim` only defines a trait.
- Memory read/write ports are not yet lowered to Verilog.
- Latches are accepted in the IR but emission returns an explicit “unsupported” error.
- Sequential emission requires an explicit `StorageKind::Register` with a clock; the emitter does not guess clocks.
- Incompatible reset domains (async vs sync, different signals/polarities) are never merged into one `always` block.
- Emitter targets Verilog-2001 (`$signed`/`$unsigned`, sized hex with optional `s` prefix); SystemVerilog-only cast syntax is not emitted.
- No Yosys / Verilator / CIRCT integration in core tests.
- FSM support is structural (register + logic), not a high-level FSM DSL.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs on stable Rust (see `.github/workflows/ci.yml`).

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your option.
