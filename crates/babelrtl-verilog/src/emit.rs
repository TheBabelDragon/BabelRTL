//! Emission helpers.

use std::fmt::Write as _;

use babelrtl_core::Ident;
use babelrtl_ir::{Assignment, Expr, Module, Port, PortDir, ResetSpec, Signal, StorageKind};
use babelrtl_types::{BinOp, ConstValue, Signedness, UnOp};
use indexmap::IndexMap;

use super::{EmitError, EmitResult};

pub(crate) fn emit_port_decl(out: &mut String, port: &Port) -> EmitResult<()> {
    let dir = match port.dir {
        PortDir::Input => "input",
        PortDir::Output => "output",
        PortDir::Inout => "inout",
    };
    let signed = match port.ty.signedness {
        Signedness::Signed => " signed",
        Signedness::Unsigned => "",
    };
    let range = if port.ty.width.is_bit() {
        String::new()
    } else {
        format!(" [{}:0]", port.ty.width.bits() - 1)
    };
    writeln!(out, "    {}{}{} {};", dir, signed, range, port.name).map_err(fmt_err)?;
    Ok(())
}

pub(crate) fn emit_signal_decl(out: &mut String, signal: &Signal, is_port: bool) -> EmitResult<()> {
    let signed = match signal.ty.signedness {
        Signedness::Signed => " signed",
        Signedness::Unsigned => "",
    };
    let range = if signal.ty.width.is_bit() {
        String::new()
    } else {
        format!(" [{}:0]", signal.ty.width.bits() - 1)
    };
    let kw = if signal.is_sequential() {
        "reg"
    } else {
        "wire"
    };
    if is_port {
        if signal.is_sequential() {
            writeln!(out, "    reg{}{} {};", signed, range, signal.name).map_err(fmt_err)?;
        }
    } else {
        writeln!(out, "    {}{}{} {};", kw, signed, range, signal.name).map_err(fmt_err)?;
    }
    Ok(())
}

pub(crate) fn emit_assign(out: &mut String, assign: &Assignment) -> EmitResult<()> {
    let rhs = emit_expr(&assign.rhs)?;
    writeln!(out, "    assign {} = {};", assign.lhs, rhs).map_err(fmt_err)?;
    Ok(())
}

/// Canonical reset-domain key for grouping sequential assignments.
/// Registers with incompatible reset modes must not share an `always` block.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ResetKey {
    signal: Ident,
    active_high: bool,
    async_reset: bool,
}

impl ResetKey {
    fn from_spec(r: &ResetSpec) -> Self {
        Self {
            signal: r.signal.clone(),
            active_high: r.active_high,
            async_reset: r.async_reset,
        }
    }
}

/// One sequential assignment with its optional per-register reset value.
struct SeqItem<'a> {
    lhs: &'a Ident,
    rhs: &'a Expr,
    /// Reset value for this register; present only when the domain has a reset.
    reset_value: Option<&'a ConstValue>,
}

type DomainKey = (Ident, Option<ResetKey>);

pub(crate) fn emit_sequential_blocks(out: &mut String, module: &Module) -> EmitResult<()> {
    // Group by (clock, compatible reset configuration). Never merge async with
    // sync, different reset signals, or different polarities into one block.
    let mut domains: IndexMap<DomainKey, Vec<SeqItem<'_>>> = IndexMap::new();

    for seq in &module.seq_assigns {
        let sig = module.find_signal(&seq.lhs).ok_or_else(|| {
            EmitError::Unsupported(format!(
                "sequential assignment to `{}` has no register declaration",
                seq.lhs
            ))
        })?;

        let (clock, reset_spec) = match sig.storage.as_ref() {
            Some(StorageKind::Register { clock, reset }) => (clock.clone(), reset.as_ref()),
            Some(StorageKind::Latch { .. }) => {
                return Err(EmitError::Unsupported(
                    "latch sequential emission is not supported; use edge-triggered registers"
                        .into(),
                ));
            }
            None => {
                return Err(EmitError::Unsupported(format!(
                    "sequential assignment to `{}` requires StorageKind::Register with an explicit clock",
                    seq.lhs
                )));
            }
        };

        let (key, reset_value) = match reset_spec {
            None => ((clock, None), None),
            Some(r) => ((clock, Some(ResetKey::from_spec(r))), Some(&r.value)),
        };

        domains.entry(key).or_default().push(SeqItem {
            lhs: &seq.lhs,
            rhs: &seq.rhs,
            reset_value,
        });
    }

    for ((clock, reset_key), items) in &domains {
        match reset_key {
            Some(rk) if rk.async_reset => {
                emit_async_reset_block(out, clock, rk, items)?;
            }
            Some(rk) => {
                emit_sync_reset_block(out, clock, rk, items)?;
            }
            None => {
                emit_no_reset_block(out, clock, items)?;
            }
        }
        writeln!(out).map_err(fmt_err)?;
    }

    Ok(())
}

fn emit_no_reset_block(out: &mut String, clock: &Ident, items: &[SeqItem<'_>]) -> EmitResult<()> {
    writeln!(out, "    always @(posedge {}) begin", clock).map_err(fmt_err)?;
    for item in items {
        let e = emit_expr(item.rhs)?;
        writeln!(out, "        {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

fn emit_sync_reset_block(
    out: &mut String,
    clock: &Ident,
    rk: &ResetKey,
    items: &[SeqItem<'_>],
) -> EmitResult<()> {
    // Synchronous reset: sensitivity list is clock-only (never promote to async).
    writeln!(out, "    always @(posedge {}) begin", clock).map_err(fmt_err)?;
    let rst_cond = if rk.active_high {
        format!("{}", rk.signal)
    } else {
        format!("!{}", rk.signal)
    };
    writeln!(out, "        if ({}) begin", rst_cond).map_err(fmt_err)?;
    for item in items {
        let val = item.reset_value.ok_or_else(|| {
            EmitError::Unsupported(format!(
                "register `{}` is in a reset domain but has no reset value",
                item.lhs
            ))
        })?;
        let v = emit_const(val)?;
        writeln!(out, "            {} <= {};", item.lhs, v).map_err(fmt_err)?;
    }
    writeln!(out, "        end else begin").map_err(fmt_err)?;
    for item in items {
        let e = emit_expr(item.rhs)?;
        writeln!(out, "            {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "        end").map_err(fmt_err)?;
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

fn emit_async_reset_block(
    out: &mut String,
    clock: &Ident,
    rk: &ResetKey,
    items: &[SeqItem<'_>],
) -> EmitResult<()> {
    let edge = if rk.active_high { "posedge" } else { "negedge" };
    writeln!(
        out,
        "    always @(posedge {} or {} {}) begin",
        clock, edge, rk.signal
    )
    .map_err(fmt_err)?;
    let rst_cond = if rk.active_high {
        format!("{}", rk.signal)
    } else {
        format!("!{}", rk.signal)
    };
    writeln!(out, "        if ({}) begin", rst_cond).map_err(fmt_err)?;
    for item in items {
        let val = item.reset_value.ok_or_else(|| {
            EmitError::Unsupported(format!(
                "register `{}` is in a reset domain but has no reset value",
                item.lhs
            ))
        })?;
        let v = emit_const(val)?;
        writeln!(out, "            {} <= {};", item.lhs, v).map_err(fmt_err)?;
    }
    writeln!(out, "        end else begin").map_err(fmt_err)?;
    for item in items {
        let e = emit_expr(item.rhs)?;
        writeln!(out, "            {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "        end").map_err(fmt_err)?;
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

pub(crate) fn emit_expr(expr: &Expr) -> EmitResult<String> {
    match expr {
        Expr::Ref(name) => Ok(name.to_string()),
        Expr::Const(c) => emit_const(c),
        Expr::BinOp { op, lhs, rhs } => {
            let l = emit_expr(lhs)?;
            let r = emit_expr(rhs)?;
            let sym = binop_symbol(*op)?;
            Ok(format!("({} {} {})", l, sym, r))
        }
        Expr::UnOp { op, expr } => {
            let e = emit_expr(expr)?;
            match op {
                UnOp::Not => Ok(format!("(~{})", e)),
                UnOp::Neg => Ok(format!("(-{})", e)),
                UnOp::RedOr => Ok(format!("(|{})", e)),
                UnOp::RedAnd => Ok(format!("(&{})", e)),
                UnOp::RedXor => Ok(format!("(^{})", e)),
            }
        }
        Expr::Select { expr, msb, lsb } => {
            let e = emit_expr(expr)?;
            if msb == lsb {
                Ok(format!("{}[{}]", e, msb))
            } else {
                Ok(format!("{}[{}:{}]", e, msb, lsb))
            }
        }
        Expr::Concat(parts) => {
            let mut pieces = Vec::with_capacity(parts.len());
            for p in parts {
                pieces.push(emit_expr(p)?);
            }
            Ok(format!("{{{}}}", pieces.join(", ")))
        }
        Expr::Mux {
            cond,
            then_e,
            else_e,
        } => {
            let c = emit_expr(cond)?;
            let t = emit_expr(then_e)?;
            let e = emit_expr(else_e)?;
            Ok(format!("({} ? {} : {})", c, t, e))
        }
        Expr::Cast { ty, expr } => {
            // Verilog-2001: use $signed/$unsigned (IEEE 1364-2001). Avoid SV `W'(expr)`.
            let e = emit_expr(expr)?;
            match ty.signedness {
                Signedness::Signed => Ok(format!("$signed({})", e)),
                Signedness::Unsigned => Ok(format!("$unsigned({})", e)),
            }
        }
    }
}

pub(crate) fn emit_const(c: &ConstValue) -> EmitResult<String> {
    let w = c.ty.width.bits();
    // Verilog-2001 sized hex; include signed marker when appropriate.
    match c.ty.signedness {
        Signedness::Signed => Ok(format!("{}'sh{:x}", w, c.bits)),
        Signedness::Unsigned => Ok(format!("{}'h{:x}", w, c.bits)),
    }
}

pub(crate) fn binop_symbol(op: BinOp) -> EmitResult<&'static str> {
    // `>>>` is Verilog-2001 arithmetic shift; valid for the foundation target.
    Ok(match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::And => "&",
        BinOp::Or => "|",
        BinOp::Xor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
        BinOp::Ashr => ">>>",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
    })
}

pub(crate) fn fmt_err(e: std::fmt::Error) -> EmitError {
    EmitError::Fmt(e.to_string())
}
