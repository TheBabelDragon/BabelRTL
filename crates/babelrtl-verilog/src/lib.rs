//! Deterministic Verilog emitter for BabelRTL IR.
//!
//! The emitter produces synthesizable Verilog-2001 style modules.
//! Output is deterministic: ports, signals, and statements are emitted
//! in the order they appear in the IR (IndexMap / Vec order).

#![deny(missing_docs)]
#![warn(clippy::all)]

use std::fmt::Write as _;

use babelrtl_ir::{Design, Module};
use thiserror::Error;

mod emit;
use emit::*;

/// Errors during Verilog emission.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// Formatting failure (should be unreachable).
    #[error("formatting error: {0}")]
    Fmt(String),

    /// Unsupported construct for the current emitter.
    #[error("unsupported for Verilog emission: {0}")]
    Unsupported(String),
}

/// Result of emission.
pub type EmitResult<T> = Result<T, EmitError>;

/// Emit an entire design as Verilog source (modules concatenated).
pub fn emit_design(design: &Design) -> EmitResult<String> {
    let mut out = String::new();
    for module in design.modules() {
        let m = emit_module(module)?;
        out.push_str(&m);
        out.push('\n');
    }
    Ok(out)
}

/// Emit a single module as Verilog.
pub fn emit_module(module: &Module) -> EmitResult<String> {
    let mut out = String::new();

    writeln!(out, "module {} (", module.name).map_err(fmt_err)?;
    for (i, port) in module.ports.iter().enumerate() {
        let comma = if i + 1 < module.ports.len() { "," } else { "" };
        writeln!(out, "    {}{}", port.name, comma).map_err(fmt_err)?;
    }
    writeln!(out, ");").map_err(fmt_err)?;
    writeln!(out).map_err(fmt_err)?;

    for port in &module.ports {
        emit_port_decl(&mut out, port)?;
    }
    if !module.ports.is_empty() {
        writeln!(out).map_err(fmt_err)?;
    }

    for signal in module.signals.values() {
        if module.find_port(&signal.name).is_some() {
            if signal.is_sequential() {
                emit_signal_decl(&mut out, signal, true)?;
            }
            continue;
        }
        emit_signal_decl(&mut out, signal, false)?;
    }
    if !module.signals.is_empty() {
        writeln!(out).map_err(fmt_err)?;
    }

    for assign in &module.assigns {
        emit_assign(&mut out, module, assign)?;
    }
    if !module.assigns.is_empty() {
        writeln!(out).map_err(fmt_err)?;
    }

    emit_sequential_blocks(&mut out, module)?;

    writeln!(out, "endmodule").map_err(fmt_err)?;
    Ok(out)
}
