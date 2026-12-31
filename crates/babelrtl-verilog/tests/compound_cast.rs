//! Compound expression cast emission: temps, no illegal part-selects.

use babelrtl_core::Ident;
use babelrtl_ir::{Expr, Module};
use babelrtl_types::{BinOp, ConstValue, SignalType};
use babelrtl_verilog::emit_module;

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

fn u(w: u32) -> SignalType {
    SignalType::unsigned(w).unwrap()
}

fn s(w: u32) -> SignalType {
    SignalType::signed(w).unwrap()
}

/// Illegal pattern: part-select applied to a parenthesized expression.
fn has_illegal_select_on_paren(v: &str) -> bool {
    v.contains(")[")
}

#[test]
fn narrow_arithmetic_expression_uses_temp() {
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let sum = Expr::binop(BinOp::Add, Expr::Ref(a.clone()), Expr::Ref(b.clone()));
    let module = Module::builder(id("m"))
        .input(a, u(8))
        .unwrap()
        .input(b, u(8))
        .unwrap()
        .output(y.clone(), u(4))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(sum),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(!has_illegal_select_on_paren(&v), "illegal select:\n{v}");
    assert!(
        v.contains("__babelrtl_t0"),
        "expected temporary wire:\n{v}"
    );
    assert!(
        v.contains("wire [7:0] __babelrtl_t0"),
        "temp width must be source width:\n{v}"
    );
    assert!(
        v.contains("assign __babelrtl_t0 = (a + b)"),
        "temp must capture arithmetic:\n{v}"
    );
    assert!(
        v.contains("__babelrtl_t0[3:0]"),
        "narrow via select on temp:\n{v}"
    );
}

#[test]
fn signed_widen_arithmetic_uses_temp_and_sign_extend() {
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let sum = Expr::binop(BinOp::Add, Expr::Ref(a.clone()), Expr::Ref(b.clone()));
    let module = Module::builder(id("m"))
        .input(a, s(4))
        .unwrap()
        .input(b, s(4))
        .unwrap()
        .output(y.clone(), s(8))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: s(8),
                expr: Box::new(sum),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(!has_illegal_select_on_paren(&v), "illegal select:\n{v}");
    assert!(v.contains("__babelrtl_t0"), "temp required:\n{v}");
    assert!(
        v.contains("__babelrtl_t0[3]") && v.contains("$signed"),
        "sign-extend from temp MSB:\n{v}"
    );
}

#[test]
fn unsigned_widen_mux_no_illegal_select() {
    let c = id("c");
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let mux = Expr::Mux {
        cond: Box::new(Expr::Ref(c.clone())),
        then_e: Box::new(Expr::Ref(a.clone())),
        else_e: Box::new(Expr::Ref(b.clone())),
    };
    let module = Module::builder(id("m"))
        .input(c, SignalType::bit())
        .unwrap()
        .input(a, u(4))
        .unwrap()
        .input(b, u(4))
        .unwrap()
        .output(y.clone(), u(8))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: u(8),
                expr: Box::new(mux),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(!has_illegal_select_on_paren(&v), "illegal select:\n{v}");
    assert!(
        v.contains("1'b0") && v.contains("?"),
        "zero-extend mux expected:\n{v}"
    );
}

#[test]
fn cast_concatenation() {
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let cat = Expr::Concat(vec![Expr::Ref(a.clone()), Expr::Ref(b.clone())]);
    let module = Module::builder(id("m"))
        .input(a, u(4))
        .unwrap()
        .input(b, u(4))
        .unwrap()
        .output(y.clone(), u(4))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(cat),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(!has_illegal_select_on_paren(&v), "illegal select:\n{v}");
    assert!(v.contains("__babelrtl_t0"), "temp for concat narrow:\n{v}");
    assert!(
        v.contains("{a, b}") || v.contains("__babelrtl_t0"),
        "concat present:\n{v}"
    );
}

#[test]
fn nested_casts_preserve_intermediate_widths() {
    let a = id("a");
    let y = id("y");
    let inner = Expr::Cast {
        ty: s(4),
        expr: Box::new(Expr::Ref(a.clone())),
    };
    let outer = Expr::Cast {
        ty: s(8),
        expr: Box::new(inner),
    };
    let module = Module::builder(id("m"))
        .input(a, u(8))
        .unwrap()
        .output(y.clone(), s(8))
        .unwrap()
        .assign(y, outer)
        .build();

    let v = emit_module(&module).unwrap();
    assert!(!has_illegal_select_on_paren(&v), "illegal select:\n{v}");
    assert!(v.contains("$signed"), "signedness applied:\n{v}");
    assert!(
        v.contains("[3:0]") || v.contains("__babelrtl_t"),
        "intermediate narrow preserved:\n{v}"
    );
}

#[test]
fn multiple_casts_deterministic_temp_names() {
    let a = id("a");
    let b = id("b");
    let y0 = id("y0");
    let y1 = id("y1");
    let module = Module::builder(id("m"))
        .input(a.clone(), u(8))
        .unwrap()
        .input(b.clone(), u(8))
        .unwrap()
        .output(y0.clone(), u(4))
        .unwrap()
        .output(y1.clone(), u(4))
        .unwrap()
        .assign(
            y0,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(Expr::binop(
                    BinOp::Add,
                    Expr::Ref(a.clone()),
                    Expr::Ref(b.clone()),
                )),
            },
        )
        .assign(
            y1,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(Expr::binop(BinOp::Sub, Expr::Ref(a), Expr::Ref(b))),
            },
        )
        .build();

    let v1 = emit_module(&module).unwrap();
    let v2 = emit_module(&module).unwrap();
    assert_eq!(v1, v2, "emission must be deterministic");
    assert!(v1.contains("__babelrtl_t0") && v1.contains("__babelrtl_t1"));
    let i0 = v1.find("__babelrtl_t0").unwrap();
    let i1 = v1.find("__babelrtl_t1").unwrap();
    assert!(i0 < i1, "temps allocated in order:\n{v1}");
}

#[test]
fn ashr_compound_signed_operand() {
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let sum = Expr::binop(BinOp::Add, Expr::Ref(a.clone()), Expr::Ref(b.clone()));
    let module = Module::builder(id("m"))
        .input(a, s(8))
        .unwrap()
        .input(b, s(8))
        .unwrap()
        .output(y.clone(), s(8))
        .unwrap()
        .assign(
            y,
            Expr::binop(
                BinOp::Ashr,
                sum,
                Expr::Const(ConstValue::new(1, u(8))),
            ),
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(v.contains(">>>"), "arithmetic shift:\n{v}");
    assert!(
        v.contains("$signed((a + b))") || v.contains("$signed(a + b)"),
        "signed compound left operand:\n{v}"
    );
}
