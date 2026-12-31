//! BabelRTL command-line interface.
//!
//! Provides foundations for validating hardware IR, generating Verilog,
//! and inspecting compilation diagnostics. Frontends for SystemVerilog /
//! VHDL are not yet implemented; the CLI accepts programmatic IR examples
//! and built-in demos for the foundation release.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use babelrtl_core::Ident;
use babelrtl_ir::{Design, Expr, Module, ResetSpec, StorageKind};
use babelrtl_types::{BinOp, ConstValue, SignalType};
use babelrtl_verify::{validate_design, Severity};
use babelrtl_verilog::emit_design;

#[derive(Parser, Debug)]
#[command(name = "babelrtl")]
#[command(about = "Rust-native hardware compilation foundation (BabelRTL)", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Validate a built-in example design and print diagnostics.
    Validate {
        /// Example name: `adder`, `counter`, or `empty`.
        #[arg(default_value = "adder")]
        example: String,
    },

    /// Emit Verilog for a built-in example design.
    Emit {
        /// Example name: `adder` or `counter`.
        #[arg(default_value = "adder")]
        example: String,
        /// Optional output file (default: stdout).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Show architecture / capability information.
    Info,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Validate { example } => cmd_validate(&example),
        Commands::Emit { example, output } => cmd_emit(&example, output.as_ref()),
        Commands::Info => cmd_info(),
    }
}

fn cmd_validate(example: &str) -> Result<()> {
    let design = load_example(example)?;
    let report = validate_design(&design);
    for d in &report.diagnostics {
        let sev = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        if let Some(id) = &d.ident {
            eprintln!("{sev}: {}: {}", id, d.message);
        } else {
            eprintln!("{sev}: {}", d.message);
        }
    }
    if report.has_errors() {
        bail!(
            "validation failed with {} error(s)",
            report.error_count()
        );
    }
    println!(
        "validation ok ({} diagnostic(s))",
        report.diagnostics.len()
    );
    Ok(())
}

fn cmd_emit(example: &str, output: Option<&PathBuf>) -> Result<()> {
    let design = load_example(example)?;
    let report = validate_design(&design);
    if report.has_errors() {
        for d in &report.diagnostics {
            eprintln!("error: {}", d.message);
        }
        bail!("cannot emit: design has validation errors");
    }
    let verilog = emit_design(&design).context("Verilog emission failed")?;
    match output {
        Some(path) => {
            std::fs::write(path, &verilog)
                .with_context(|| format!("writing {}", path.display()))?;
            println!("wrote {}", path.display());
        }
        None => print!("{verilog}"),
    }
    Ok(())
}

fn cmd_info() -> Result<()> {
    println!("BabelRTL — Rust-native hardware compilation foundation");
    println!();
    println!("Crates:");
    println!("  babelrtl-core      Core identifiers and errors");
    println!("  babelrtl-types    Widths, signedness, operators");
    println!("  babelrtl-ir       Hardware intermediate representation");
    println!("  babelrtl-verify   Validation (widths, refs, clocks)");
    println!("  babelrtl-verilog  Deterministic Verilog emitter");
    println!("  babelrtl-frontend Frontend trait (SV/VHDL not yet implemented)");
    println!("  babelrtl-opt      Pass infrastructure");
    println!("  babelrtl-sim      Simulation trait (external tools optional)");
    println!("  babelrtl-targets  FPGA/ASIC target trait (optional)");
    println!("  babelrtl-cli      This CLI");
    println!();
    println!("Supported IR constructs: combinational logic, registers,");
    println!("clocks/resets, arithmetic, memories (decl), FSMs (as reg+logic).");
    println!();
    println!("External tools (Yosys, Verilator, CIRCT, vendors) are optional");
    println!("and not required for core tests.");
    Ok(())
}

fn load_example(name: &str) -> Result<Design> {
    match name {
        "adder" => Ok(example_adder()),
        "counter" => Ok(example_counter()),
        "empty" => Ok(Design::new()),
        other => bail!("unknown example `{other}`; try adder, counter, or empty"),
    }
}

fn id(s: &str) -> Ident {
    Ident::new(s).expect("valid ident")
}

fn example_adder() -> Design {
    let a = id("a");
    let b = id("b");
    let sum = id("sum");
    let module = Module::builder(id("adder"))
        .input(a.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .input(b.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .output(sum.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .assign(
            sum,
            Expr::binop(BinOp::Add, Expr::Ref(a), Expr::Ref(b)),
        )
        .build();

    let mut design = Design::new();
    design.add_module(module).unwrap();
    design.set_top(id("adder")).unwrap();
    design
}

fn example_counter() -> Design {
    let clk = id("clk");
    let rst = id("rst");
    let count = id("count");
    let one = ConstValue::new(1, SignalType::unsigned(8).unwrap());

    let module = Module::builder(id("counter"))
        .input(clk.clone(), SignalType::bit())
        .unwrap()
        .input(rst.clone(), SignalType::bit())
        .unwrap()
        .output(count.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .clock(clk.clone())
        .reset_signal(rst.clone())
        .reg(
            count.clone(),
            SignalType::unsigned(8).unwrap(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: rst,
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::zero(SignalType::unsigned(8).unwrap()),
                }),
            },
        )
        .unwrap()
        .seq_assign(
            count.clone(),
            Expr::binop(BinOp::Add, Expr::Ref(count), Expr::Const(one)),
        )
        .build();

    let mut design = Design::new();
    design.add_module(module).unwrap();
    design.set_top(id("counter")).unwrap();
    design
}
