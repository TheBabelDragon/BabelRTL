//! Emission helpers.

use std::collections::HashSet;
use std::fmt::Write as _;

use babelrtl_core::Ident;
use babelrtl_ir::{Assignment, Expr, Module, Port, PortDir, ResetSpec, Signal, StorageKind};
use babelrtl_types::{
    infer_binop_type, infer_unop_type, BinOp, ConstValue, SignalType, Signedness, UnOp,
};
use indexmap::IndexMap;

use super::{EmitError, EmitResult};

/// Preferred prefix for emitter-generated temporary wires.
///
/// The prefix alone is **not** a uniqueness guarantee: user designs may already
/// declare identifiers with this prefix. The allocator skips any name that is
/// already occupied in the module and among previously allocated temps.
const TEMP_PREFIX: &str = "__babelrtl_t";

/// A temporary continuous assignment introduced for legal Verilog-2001 casts.
#[derive(Debug, Clone)]
pub(crate) struct TempWire {
    pub name: String,
    pub ty: SignalType,
    pub rhs: String,
}

/// Emission context: module + deterministic temporary allocator.
pub(crate) struct EmitCtx<'a> {
    pub module: &'a Module,
    temps: Vec<TempWire>,
    /// All identifiers already used in the module or by prior temps.
    occupied: HashSet<String>,
    /// Monotonic counter for candidate names (`__babelrtl_t{N}`); may skip values.
    next_temp: usize,
}

impl<'a> EmitCtx<'a> {
    pub fn new(module: &'a Module) -> Self {
        let mut occupied = HashSet::new();
        occupied.insert(module.name.to_string());
        for port in &module.ports {
            occupied.insert(port.name.to_string());
        }
        for name in module.signals.keys() {
            occupied.insert(name.to_string());
        }
        for mem in &module.memories {
            occupied.insert(mem.name.to_string());
        }
        for clk in &module.clocks {
            occupied.insert(clk.to_string());
        }
        for rst in &module.resets {
            occupied.insert(rst.to_string());
        }
        Self {
            module,
            temps: Vec::new(),
            occupied,
            next_temp: 0,
        }
    }

    pub fn temps(&self) -> &[TempWire] {
        &self.temps
    }

    /// Allocate a uniquely named temporary wire.
    ///
    /// Candidate names are `__babelrtl_t0`, `__babelrtl_t1`, … in order. Any
    /// candidate that collides with a module identifier (module name, ports,
    /// signals, memories, clocks, resets) or a previously allocated temporary
    /// is skipped. Allocation order is deterministic.
    fn alloc_temp(&mut self, ty: SignalType, rhs: String) -> String {
        let name = loop {
            let candidate = format!("{}{}", TEMP_PREFIX, self.next_temp);
            self.next_temp += 1;
            if !self.occupied.contains(&candidate) {
                break candidate;
            }
        };
        self.occupied.insert(name.clone());
        self.temps.push(TempWire {
            name: name.clone(),
            ty,
            rhs,
        });
        name
    }

    /// True when `text` is a bare identifier (safe for part-/bit-select).
    fn is_primary_ident(text: &str) -> bool {
        let mut chars = text.chars();
        match chars.next() {
            Some(c) if c == '_' || c.is_ascii_alphabetic() => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    }

    /// Ensure `expr_text` of type `ty` can legally take a bit/part-select.
    /// If not a primary identifier, materialize a temporary wire.
    fn ensure_selectable(&mut self, ty: SignalType, expr_text: String) -> String {
        if Self::is_primary_ident(&expr_text) {
            expr_text
        } else {
            self.alloc_temp(ty, expr_text)
        }
    }
}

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

pub(crate) fn emit_temp_decl(out: &mut String, temp: &TempWire) -> EmitResult<()> {
    let signed = match temp.ty.signedness {
        Signedness::Signed => " signed",
        Signedness::Unsigned => "",
    };
    let range = if temp.ty.width.is_bit() {
        String::new()
    } else {
        format!(" [{}:0]", temp.ty.width.bits() - 1)
    };
    writeln!(out, "    wire{}{} {};", signed, range, temp.name).map_err(fmt_err)?;
    Ok(())
}

pub(crate) fn emit_temp_assign(out: &mut String, temp: &TempWire) -> EmitResult<()> {
    writeln!(out, "    assign {} = {};", temp.name, temp.rhs).map_err(fmt_err)?;
    Ok(())
}

pub(crate) fn emit_assign(
    out: &mut String,
    ctx: &mut EmitCtx<'_>,
    assign: &Assignment,
) -> EmitResult<()> {
    let rhs = emit_expr(ctx, &assign.rhs)?;
    writeln!(out, "    assign {} = {};", assign.lhs, rhs).map_err(fmt_err)?;
    Ok(())
}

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

struct SeqItem<'a> {
    lhs: &'a Ident,
    rhs: &'a Expr,
    reset_value: Option<&'a ConstValue>,
}

type DomainKey = (Ident, Option<ResetKey>);

pub(crate) fn emit_sequential_blocks(out: &mut String, ctx: &mut EmitCtx<'_>) -> EmitResult<()> {
    let mut domains: IndexMap<DomainKey, Vec<SeqItem<'_>>> = IndexMap::new();

    for seq in &ctx.module.seq_assigns {
        let sig = ctx.module.find_signal(&seq.lhs).ok_or_else(|| {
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

    let domain_list: Vec<_> = domains.into_iter().collect();

    for ((clock, reset_key), items) in &domain_list {
        match reset_key {
            Some(rk) if rk.async_reset => emit_async_reset_block(out, ctx, clock, rk, items)?,
            Some(rk) => emit_sync_reset_block(out, ctx, clock, rk, items)?,
            None => emit_no_reset_block(out, ctx, clock, items)?,
        }
        writeln!(out).map_err(fmt_err)?;
    }

    Ok(())
}

fn emit_no_reset_block(
    out: &mut String,
    ctx: &mut EmitCtx<'_>,
    clock: &Ident,
    items: &[SeqItem<'_>],
) -> EmitResult<()> {
    writeln!(out, "    always @(posedge {}) begin", clock).map_err(fmt_err)?;
    for item in items {
        let e = emit_expr(ctx, item.rhs)?;
        writeln!(out, "        {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

fn emit_sync_reset_block(
    out: &mut String,
    ctx: &mut EmitCtx<'_>,
    clock: &Ident,
    rk: &ResetKey,
    items: &[SeqItem<'_>],
) -> EmitResult<()> {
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
        let e = emit_expr(ctx, item.rhs)?;
        writeln!(out, "            {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "        end").map_err(fmt_err)?;
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

fn emit_async_reset_block(
    out: &mut String,
    ctx: &mut EmitCtx<'_>,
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
        let e = emit_expr(ctx, item.rhs)?;
        writeln!(out, "            {} <= {};", item.lhs, e).map_err(fmt_err)?;
    }
    writeln!(out, "        end").map_err(fmt_err)?;
    writeln!(out, "    end").map_err(fmt_err)?;
    Ok(())
}

fn infer_type(module: &Module, expr: &Expr) -> EmitResult<SignalType> {
    match expr {
        Expr::Ref(name) => module.type_of(name).ok_or_else(|| {
            EmitError::Unsupported(format!("cannot infer type of unknown reference `{name}`"))
        }),
        Expr::Const(c) => Ok(c.ty),
        Expr::BinOp { op, lhs, rhs } => {
            let lt = infer_type(module, lhs)?;
            let rt = infer_type(module, rhs)?;
            infer_binop_type(*op, lt, rt)
                .map_err(|e| EmitError::Unsupported(format!("type error in binop: {e}")))
        }
        Expr::UnOp { op, expr } => {
            let t = infer_type(module, expr)?;
            infer_unop_type(*op, t)
                .map_err(|e| EmitError::Unsupported(format!("type error in unop: {e}")))
        }
        Expr::Select { expr, msb, lsb } => {
            let base = infer_type(module, expr)?;
            if *msb < *lsb || *msb >= base.width.bits() {
                return Err(EmitError::Unsupported(format!(
                    "invalid select [{msb}:{lsb}] on width {}",
                    base.width
                )));
            }
            let width = msb - lsb + 1;
            SignalType::unsigned(width).map_err(|e| EmitError::Unsupported(e.to_string()))
        }
        Expr::Concat(parts) => {
            let mut total = 0u32;
            for p in parts {
                total = total.saturating_add(infer_type(module, p)?.width.bits());
            }
            if total == 0 {
                return Err(EmitError::Unsupported("empty concatenation".into()));
            }
            SignalType::unsigned(total).map_err(|e| EmitError::Unsupported(e.to_string()))
        }
        Expr::Mux { then_e, else_e, .. } => {
            infer_type(module, then_e).or_else(|_| infer_type(module, else_e))
        }
        Expr::Cast { ty, .. } => Ok(*ty),
    }
}

pub(crate) fn emit_expr(ctx: &mut EmitCtx<'_>, expr: &Expr) -> EmitResult<String> {
    match expr {
        Expr::Ref(name) => Ok(name.to_string()),
        Expr::Const(c) => emit_const(c),
        Expr::BinOp { op, lhs, rhs } => {
            let mut l = emit_expr(ctx, lhs)?;
            let r = emit_expr(ctx, rhs)?;
            if *op == BinOp::Ashr {
                if let Ok(lt) = infer_type(ctx.module, lhs) {
                    if lt.signedness == Signedness::Signed {
                        // $signed() accepts a general expression; no temp required.
                        l = format!("$signed({})", l);
                    }
                }
            }
            let sym = binop_symbol(*op)?;
            Ok(format!("({} {} {})", l, sym, r))
        }
        Expr::UnOp { op, expr } => {
            let e = emit_expr(ctx, expr)?;
            match op {
                UnOp::Not => Ok(format!("(~{})", e)),
                UnOp::Neg => Ok(format!("(-{})", e)),
                UnOp::RedOr => Ok(format!("(|{})", e)),
                UnOp::RedAnd => Ok(format!("(&{})", e)),
                UnOp::RedXor => Ok(format!("(^{})", e)),
            }
        }
        Expr::Select { expr, msb, lsb } => {
            // Part-select only legal on a primary. Materialize if needed.
            let base_ty = infer_type(ctx.module, expr)?;
            let e = emit_expr(ctx, expr)?;
            let primary = ctx.ensure_selectable(base_ty, e);
            if msb == lsb {
                Ok(format!("{}[{}]", primary, msb))
            } else {
                Ok(format!("{}[{}:{}]", primary, msb, lsb))
            }
        }
        Expr::Concat(parts) => {
            let mut pieces = Vec::with_capacity(parts.len());
            for p in parts {
                pieces.push(emit_expr(ctx, p)?);
            }
            Ok(format!("{{{}}}", pieces.join(", ")))
        }
        Expr::Mux {
            cond,
            then_e,
            else_e,
        } => {
            let c = emit_expr(ctx, cond)?;
            let t = emit_expr(ctx, then_e)?;
            let e = emit_expr(ctx, else_e)?;
            Ok(format!("({} ? {} : {})", c, t, e))
        }
        Expr::Cast { ty, expr } => emit_cast(ctx, ty, expr),
    }
}

/// Emit a Verilog-2001 cast preserving width and signedness.
///
/// Part-/bit-selects are never applied to arbitrary parenthesized expressions.
/// When a select is required on a compound value, a temporary wire is allocated.
fn emit_cast(ctx: &mut EmitCtx<'_>, ty: &SignalType, expr: &Expr) -> EmitResult<String> {
    let src = infer_type(ctx.module, expr)?;
    let e = emit_expr(ctx, expr)?;
    let src_w = src.width.bits();
    let dst_w = ty.width.bits();

    let width_adjusted = if dst_w == src_w {
        e
    } else if dst_w < src_w {
        // Narrow via part-select → requires a primary identifier.
        let primary = ctx.ensure_selectable(src, e);
        if dst_w == 1 {
            format!("{}[0]", primary)
        } else {
            format!("{}[{}:0]", primary, dst_w - 1)
        }
    } else {
        // Widen.
        let pad = dst_w - src_w;
        match src.signedness {
            Signedness::Signed => {
                // Sign-extend needs bit-select of MSB → primary required.
                let primary = ctx.ensure_selectable(src, e);
                let msb = src_w - 1;
                if pad == 1 {
                    format!("{{{}[{}], {}}}", primary, msb, primary)
                } else {
                    format!("{{{{{pad}{{{}[{}]}}}}, {}}}", primary, msb, primary)
                }
            }
            Signedness::Unsigned => {
                // Zero-extend via concatenation accepts general expressions.
                if pad == 1 {
                    format!("{{1'b0, {}}}", e)
                } else {
                    format!("{{{{{pad}{{1'b0}}}}, {}}}", e)
                }
            }
        }
    };

    let needs_signedness =
        ty.signedness != src.signedness || (dst_w != src_w && ty.signedness == Signedness::Signed);

    if !needs_signedness {
        return Ok(width_adjusted);
    }

    match ty.signedness {
        Signedness::Signed => Ok(format!("$signed({})", width_adjusted)),
        Signedness::Unsigned => Ok(format!("$unsigned({})", width_adjusted)),
    }
}

pub(crate) fn emit_const(c: &ConstValue) -> EmitResult<String> {
    let w = c.ty.width.bits();
    match c.ty.signedness {
        Signedness::Signed => Ok(format!("{}'sh{:x}", w, c.bits)),
        Signedness::Unsigned => Ok(format!("{}'h{:x}", w, c.bits)),
    }
}

pub(crate) fn binop_symbol(op: BinOp) -> EmitResult<&'static str> {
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
