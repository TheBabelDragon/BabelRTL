//! Internal validation helpers.
use super::{Diagnostic, ValidationReport};
use babelrtl_core::Ident;
use babelrtl_ir::{Assignment, Expr, Module, SeqAssignment, StorageKind};
use babelrtl_types::{infer_binop_type, infer_unop_type, SignalType, TypeError};

pub(crate) fn validate_storage(
    module: &Module,
    reg_name: &Ident,
    storage: &StorageKind,
    report: &mut ValidationReport,
) {
    match storage {
        StorageKind::Register { clock, reset } => {
            if module.type_of(clock).is_none() {
                report.diagnostics.push(Diagnostic::error_on(
                    clock.clone(),
                    format!("register `{reg_name}` references unknown clock `{clock}`"),
                ));
            } else if let Some(ty) = module.type_of(clock) {
                if !ty.width.is_bit() {
                    report.diagnostics.push(Diagnostic::error_on(
                        clock.clone(),
                        format!("clock `{clock}` must be 1-bit wide"),
                    ));
                }
            }
            if let Some(r) = reset {
                match module.type_of(&r.signal) {
                    None => {
                        report.diagnostics.push(Diagnostic::error_on(
                            r.signal.clone(),
                            format!(
                                "register `{reg_name}` references unknown reset `{}`",
                                r.signal
                            ),
                        ));
                    }
                    Some(rst_ty) => {
                        if !rst_ty.width.is_bit() {
                            report.diagnostics.push(Diagnostic::error_on(
                                r.signal.clone(),
                                format!(
                                    "reset signal `{}` must be exactly 1 bit wide, found width {}",
                                    r.signal, rst_ty.width
                                ),
                            ));
                        }
                    }
                }
                if let Some(reg_ty) = module.type_of(reg_name) {
                    if r.value.ty.width != reg_ty.width {
                        report.diagnostics.push(Diagnostic::error_on(
                            reg_name.clone(),
                            format!(
                                "reset value width {} does not match register width {}",
                                r.value.ty.width, reg_ty.width
                            ),
                        ));
                    }
                    if r.value.ty.signedness != reg_ty.signedness {
                        report.diagnostics.push(Diagnostic::error_on(
                            reg_name.clone(),
                            format!(
                                "reset value signedness ({}) does not match register signedness ({})",
                                r.value.ty.signedness, reg_ty.signedness
                            ),
                        ));
                    }
                }
            }
        }
        StorageKind::Latch { enable } => {
            if module.type_of(enable).is_none() {
                report.diagnostics.push(Diagnostic::error_on(
                    enable.clone(),
                    format!("latch `{reg_name}` references unknown enable `{enable}`"),
                ));
            }
        }
    }
}

pub(crate) fn validate_assignment(
    module: &Module,
    assign: &Assignment,
    sequential: bool,
    report: &mut ValidationReport,
) {
    let lhs_ty = match module.type_of(&assign.lhs) {
        Some(ty) => ty,
        None => {
            report.diagnostics.push(Diagnostic::error_on(
                assign.lhs.clone(),
                format!("assignment to unknown signal `{}`", assign.lhs),
            ));
            return;
        }
    };
    if !sequential {
        if let Some(sig) = module.find_signal(&assign.lhs) {
            if sig.is_sequential() {
                report.diagnostics.push(Diagnostic::error_on(
                    assign.lhs.clone(),
                    format!(
                        "combinational assignment to sequential signal `{}`",
                        assign.lhs
                    ),
                ));
            }
        }
    }
    match infer_expr_type(module, &assign.rhs) {
        Ok(rhs_ty) => {
            if !lhs_ty.width_matches(&rhs_ty) {
                report.diagnostics.push(Diagnostic::error_on(
                    assign.lhs.clone(),
                    format!(
                        "width mismatch on assignment to `{}`: lhs {}, rhs {}",
                        assign.lhs, lhs_ty.width, rhs_ty.width
                    ),
                ));
            }
        }
        Err(diag) => report.diagnostics.push(diag),
    }
}

pub(crate) fn validate_seq_assignment(
    module: &Module,
    seq: &SeqAssignment,
    report: &mut ValidationReport,
) {
    match module.find_signal(&seq.lhs) {
        Some(sig) if sig.is_sequential() => {}
        Some(_) => {
            report.diagnostics.push(Diagnostic::error_on(
                seq.lhs.clone(),
                format!(
                    "sequential assignment to non-sequential signal `{}`",
                    seq.lhs
                ),
            ));
        }
        None => {
            if module.find_port(&seq.lhs).is_none() {
                report.diagnostics.push(Diagnostic::error_on(
                    seq.lhs.clone(),
                    format!("sequential assignment to unknown signal `{}`", seq.lhs),
                ));
                return;
            }
        }
    }
    let fake = Assignment {
        lhs: seq.lhs.clone(),
        rhs: seq.rhs.clone(),
    };
    validate_assignment(module, &fake, true, report);
}

/// Infer the type of an expression, producing a diagnostic on failure.
pub fn infer_expr_type(module: &Module, expr: &Expr) -> Result<SignalType, Diagnostic> {
    match expr {
        Expr::Ref(name) => module.type_of(name).ok_or_else(|| {
            Diagnostic::error_on(name.clone(), format!("unknown reference `{name}`"))
        }),
        Expr::Const(c) => Ok(c.ty),
        Expr::BinOp { op, lhs, rhs } => {
            let lt = infer_expr_type(module, lhs)?;
            let rt = infer_expr_type(module, rhs)?;
            infer_binop_type(*op, lt, rt).map_err(|e| match e {
                TypeError::WidthMismatch { expected, found } => Diagnostic::error(format!(
                    "width mismatch in `{op}`: expected {expected}, found {found}"
                )),
                other => Diagnostic::error(other.to_string()),
            })
        }
        Expr::UnOp { op, expr } => {
            let t = infer_expr_type(module, expr)?;
            infer_unop_type(*op, t).map_err(|e| Diagnostic::error(e.to_string()))
        }
        Expr::Select { expr, msb, lsb } => {
            let base = infer_expr_type(module, expr)?;
            if *msb < *lsb {
                return Err(Diagnostic::error(format!(
                    "select msb ({msb}) < lsb ({lsb})"
                )));
            }
            if *msb >= base.width.bits() {
                return Err(Diagnostic::error(format!(
                    "select msb {msb} out of range for width {}",
                    base.width
                )));
            }
            let width = msb - lsb + 1;
            SignalType::unsigned(width).map_err(|e| Diagnostic::error(e.to_string()))
        }
        Expr::Concat(parts) => {
            if parts.is_empty() {
                return Err(Diagnostic::error("empty concatenation"));
            }
            let mut total = 0u32;
            for p in parts {
                let t = infer_expr_type(module, p)?;
                total = total.saturating_add(t.width.bits());
            }
            SignalType::unsigned(total).map_err(|e| Diagnostic::error(e.to_string()))
        }
        Expr::Mux {
            cond,
            then_e,
            else_e,
        } => {
            let ct = infer_expr_type(module, cond)?;
            if !ct.width.is_bit() {
                return Err(Diagnostic::error(format!(
                    "mux condition must be 1-bit, found width {}",
                    ct.width
                )));
            }
            let tt = infer_expr_type(module, then_e)?;
            let et = infer_expr_type(module, else_e)?;
            if !tt.width_matches(&et) {
                return Err(Diagnostic::error(format!(
                    "mux arm width mismatch: {} vs {}",
                    tt.width, et.width
                )));
            }
            Ok(tt)
        }
        Expr::Cast { ty, expr } => {
            let _ = infer_expr_type(module, expr)?;
            Ok(*ty)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate_module;
    use babelrtl_core::Ident;
    use babelrtl_ir::{Module, StorageKind};
    use babelrtl_types::{ConstValue, SignalType};

    fn id(s: &str) -> Ident {
        Ident::new(s).unwrap()
    }

    #[test]
    fn valid_simple_module() {
        let clk = id("clk");
        let out = id("out");
        let module = Module::builder(id("m"))
            .input(clk.clone(), SignalType::bit())
            .unwrap()
            .output(out.clone(), SignalType::unsigned(4).unwrap())
            .unwrap()
            .clock(clk.clone())
            .reg(
                out.clone(),
                SignalType::unsigned(4).unwrap(),
                StorageKind::Register {
                    clock: clk,
                    reset: None,
                },
            )
            .unwrap()
            .seq_assign(
                out,
                Expr::Const(ConstValue::new(0, SignalType::unsigned(4).unwrap())),
            )
            .build();
        let report = validate_module(&module);
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
    }

    #[test]
    fn width_mismatch_detected() {
        let a = id("a");
        let b = id("b");
        let module = Module::builder(id("m"))
            .input(a.clone(), SignalType::unsigned(8).unwrap())
            .unwrap()
            .output(b.clone(), SignalType::unsigned(4).unwrap())
            .unwrap()
            .assign(b, Expr::Ref(a))
            .build();
        let report = validate_module(&module);
        assert!(report.has_errors());
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("width mismatch")));
    }

    #[test]
    fn unknown_ref_detected() {
        let out = id("out");
        let module = Module::builder(id("m"))
            .output(out.clone(), SignalType::bit())
            .unwrap()
            .assign(out, Expr::Ref(id("missing")))
            .build();
        let report = validate_module(&module);
        assert!(report.has_errors());
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("unknown reference")));
    }

    #[test]
    fn bad_clock_detected() {
        let out = id("out");
        let module = Module::builder(id("m"))
            .output(out.clone(), SignalType::bit())
            .unwrap()
            .reg(
                out,
                SignalType::bit(),
                StorageKind::Register {
                    clock: id("no_clk"),
                    reset: None,
                },
            )
            .unwrap()
            .build();
        let report = validate_module(&module);
        assert!(report.has_errors());
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("unknown clock")));
    }

    #[test]
    fn reset_signal_must_be_one_bit() {
        let clk = id("clk");
        let rst = id("rst");
        let q = id("q");
        let module = Module::builder(id("m"))
            .input(clk.clone(), SignalType::bit())
            .unwrap()
            .input(rst.clone(), SignalType::unsigned(8).unwrap())
            .unwrap()
            .output(q.clone(), SignalType::unsigned(4).unwrap())
            .unwrap()
            .clock(clk.clone())
            .reg(
                q.clone(),
                SignalType::unsigned(4).unwrap(),
                StorageKind::Register {
                    clock: clk,
                    reset: Some(babelrtl_ir::ResetSpec {
                        signal: rst,
                        active_high: true,
                        async_reset: false,
                        value: ConstValue::zero(SignalType::unsigned(4).unwrap()),
                    }),
                },
            )
            .unwrap()
            .build();
        let report = validate_module(&module);
        assert!(report.has_errors(), "wide reset must fail");
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("exactly 1 bit")),
            "{:?}",
            report.diagnostics
        );
    }

    #[test]
    fn reset_value_signedness_must_match_register() {
        let clk = id("clk");
        let rst = id("rst");
        let q = id("q");
        let module = Module::builder(id("m"))
            .input(clk.clone(), SignalType::bit())
            .unwrap()
            .input(rst.clone(), SignalType::bit())
            .unwrap()
            .output(q.clone(), SignalType::signed(8).unwrap())
            .unwrap()
            .clock(clk.clone())
            .reg(
                q.clone(),
                SignalType::signed(8).unwrap(),
                StorageKind::Register {
                    clock: clk,
                    reset: Some(babelrtl_ir::ResetSpec {
                        signal: rst,
                        active_high: true,
                        async_reset: false,
                        value: ConstValue::zero(SignalType::unsigned(8).unwrap()),
                    }),
                },
            )
            .unwrap()
            .build();
        let report = validate_module(&module);
        assert!(report.has_errors(), "signedness mismatch must fail");
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("signedness")),
            "{:?}",
            report.diagnostics
        );
    }
}
