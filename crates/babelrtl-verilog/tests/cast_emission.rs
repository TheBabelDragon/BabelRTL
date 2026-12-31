//! Cast emission: width and signedness in Verilog-2001 form.

use babelrtl_core::Ident;
use babelrtl_ir::{Expr, Module};
use babelrtl_types::{BinOp, ConstValue, SignalType};
use babelrtl_verilog::emit_module;

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

#[test]
fn same_width_signedness_conversion() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: SignalType::signed(8).unwrap(),
                expr: Box::new(Expr::Ref(a)),
            },
        )
        .build();
    let v = emit_module(&module).unwrap();
    assert!(v.contains("$signed(a)"), "got:\n{v}");
    assert!(!v.contains("{{"), "same-width must not widen:\n{v}");
}

#[test]
fn unsigned_widening_zero_extends() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::unsigned(4).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: SignalType::unsigned(8).unwrap(),
                expr: Box::new(Expr::Ref(a)),
            },
        )
        .build();
    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("{{4{1'b0}}, a}") || v.contains("{4{1'b0}, a}"),
        "expected zero-extend:\n{v}"
    );
}

#[test]
fn signed_widening_sign_extends() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::signed(4).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: SignalType::signed(8).unwrap(),
                expr: Box::new(Expr::Ref(a)),
            },
        )
        .build();
    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("a[3]") && (v.contains("{{4{") || v.contains("{4{")),
        "expected sign-extend replica of MSB:\n{v}"
    );
    assert!(
        v.contains("$signed"),
        "signed target should use $signed:\n{v}"
    );
}

#[test]
fn narrowing_takes_low_bits() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::unsigned(4).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: SignalType::unsigned(4).unwrap(),
                expr: Box::new(Expr::Ref(a)),
            },
        )
        .build();
    let v = emit_module(&module).unwrap();
    assert!(v.contains("a[3:0]"), "expected low-bit select:\n{v}");
}

#[test]
fn nested_casts_compose() {
    let a = id("a");
    let y = id("y");
    let inner = Expr::Cast {
        ty: SignalType::signed(4).unwrap(),
        expr: Box::new(Expr::Ref(a.clone())),
    };
    let outer = Expr::Cast {
        ty: SignalType::signed(8).unwrap(),
        expr: Box::new(inner),
    };
    let module = Module::builder(id("m"))
        .input(a, SignalType::unsigned(4).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .assign(y, outer)
        .build();
    let v = emit_module(&module).unwrap();
    assert!(v.contains("$signed"), "nested signedness:\n{v}");
    assert!(
        v.contains("[3]") || v.contains("1'b0"),
        "width adjustment present:\n{v}"
    );
}

#[test]
fn ashr_preserves_signed_operand() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::binop(
                BinOp::Ashr,
                Expr::Ref(a),
                Expr::Const(ConstValue::new(1, SignalType::unsigned(8).unwrap())),
            ),
        )
        .build();
    let v = emit_module(&module).unwrap();
    assert!(v.contains(">>>"), "arithmetic shift:\n{v}");
    assert!(
        v.contains("$signed(a)"),
        "signed left operand for ashr:\n{v}"
    );
}
