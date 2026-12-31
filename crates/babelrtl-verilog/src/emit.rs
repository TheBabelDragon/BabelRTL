//! Emission helpers.

use std::fmt::Write as _;

use babelrtl_core::Ident;
use babelrtl_ir::{Assignment, Expr, Module, Port, PortDir, Signal, StorageKind};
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

type SeqEntry<'a> = (&'a Ident, &'a Expr, Option<&'a babelrtl_ir::ResetSpec>);

pub(crate) fn emit_sequential_blocks(out: &mut String, module: &Module) -> EmitResult<()> {
    // Group sequential assignments by the clock of their target register.
    let mut by_clock: IndexMap<Ident, Vec<SeqEntry<'_>>> = IndexMap::new();

    for seq in &module.seq_assigns {
        let sig = module.find_signal(&seq.lhs);
        let (clock, reset) = match sig.and_then(|s| s.storage.as_ref()) {
            Some(StorageKind::Register { clock, reset }) => (clock.clone(), reset.as_ref()),
            Some(StorageKind::Latch { .. }) => {
                return Err(EmitError::Unsupported(
                    "latch sequential emission not implemented in foundation".into(),
                ));
            }
            None => {
                if let Some(clk) = module.clocks.first() {
                    (clk.clone(), None)
                } else {
                    return Err(EmitError::Unsupported(format!(
                        "sequential assignment to `{}` without known clock",
                        seq.lhs
                    )));
                }
            }
        };
        by_clock
            .entry(clock)
            .or_default()
            .push((&seq.lhs, &seq.rhs, reset));
    }

    for (clock, assigns) in &by_clock {
        let async_reset = assigns
            .iter()
            .find_map(|(_, _, r)| r.filter(|rs| rs.async_reset));

        if let Some(rst) = async_reset {
            let edge = if rst.active_high {
                "posedge"
            } else {
                "negedge"
            };
            writeln!(
                out,
                "    always @(posedge {} or {} {}) begin",
                clock, edge, rst.signal
            )
            .map_err(fmt_err)?;
            let rst_cond = if rst.active_high {
                format!("{}", rst.signal)
            } else {
                format!("!{}", rst.signal)
            };
            writeln!(out, "        if ({}) begin", rst_cond).map_err(fmt_err)?;
            for (lhs, _, r) in assigns {
                if let Some(rs) = r {
                    let val = emit_const(&rs.value)?;
                    writeln!(out, "            {} <= {};", lhs, val).map_err(fmt_err)?;
                }
            }
            writeln!(out, "        end else begin").map_err(fmt_err)?;
            for (lhs, rhs, _) in assigns {
                let e = emit_expr(rhs)?;
                writeln!(out, "            {} <= {};", lhs, e).map_err(fmt_err)?;
            }
            writeln!(out, "        end").map_err(fmt_err)?;
            writeln!(out, "    end").map_err(fmt_err)?;
        } else {
            writeln!(out, "    always @(posedge {}) begin", clock).map_err(fmt_err)?;
            let sync_reset = assigns
                .iter()
                .find_map(|(_, _, r)| r.filter(|rs| !rs.async_reset));
            if let Some(rst) = sync_reset {
                let rst_cond = if rst.active_high {
                    format!("{}", rst.signal)
                } else {
                    format!("!{}", rst.signal)
                };
                writeln!(out, "        if ({}) begin", rst_cond).map_err(fmt_err)?;
                for (lhs, _, r) in assigns {
                    if let Some(rs) = r {
                        let val = emit_const(&rs.value)?;
                        writeln!(out, "            {} <= {};", lhs, val).map_err(fmt_err)?;
                    }
                }
                writeln!(out, "        end else begin").map_err(fmt_err)?;
                for (lhs, rhs, _) in assigns {
                    let e = emit_expr(rhs)?;
                    writeln!(out, "            {} <= {};", lhs, e).map_err(fmt_err)?;
                }
                writeln!(out, "        end").map_err(fmt_err)?;
            } else {
                for (lhs, rhs, _) in assigns {
                    let e = emit_expr(rhs)?;
                    writeln!(out, "        {} <= {};", lhs, e).map_err(fmt_err)?;
                }
            }
            writeln!(out, "    end").map_err(fmt_err)?;
        }
        writeln!(out).map_err(fmt_err)?;
    }

    Ok(())
}

pub(crate) fn emit_expr(expr: &Expr) -> EmitResult<String> {
    match expr {
        Expr::Ref(name) => Ok(name.to_string()),
        Expr::Const(c) => emit_const(c),
        Expr::BinOp { op, lhs, rhs } => {
            let l = emit_expr(lhs)?;
            let r = emit_expr(rhs)?;
            let sym = binop_symbol(*op);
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
            let e = emit_expr(expr)?;
            let w = ty.width.bits();
            Ok(format!("{}'({})", w, e))
        }
    }
}

pub(crate) fn emit_const(c: &ConstValue) -> EmitResult<String> {
    let w = c.ty.width.bits();
    Ok(format!("{}'h{:x}", w, c.bits))
}

pub(crate) fn binop_symbol(op: BinOp) -> &'static str {
    match op {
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
    }
}

pub(crate) fn fmt_err(e: std::fmt::Error) -> EmitError {
    EmitError::Fmt(e.to_string())
}
