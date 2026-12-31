//! Temporary identifier collision safety.

use babelrtl_core::Ident;
use babelrtl_ir::{Expr, Module};
use babelrtl_types::{BinOp, SignalType};
use babelrtl_verilog::emit_module;

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

fn u(w: u32) -> SignalType {
    SignalType::unsigned(w).unwrap()
}

#[test]
fn skips_user_occupied_temp_names() {
    // User deliberately occupies __babelrtl_t0, _t1, _t2.
    let t0 = id("__babelrtl_t0");
    let t1 = id("__babelrtl_t1");
    let t2 = id("__babelrtl_t2");
    let a = id("a");
    let b = id("b");
    let y = id("y");

    let module = Module::builder(id("m"))
        .input(a.clone(), u(8))
        .unwrap()
        .input(b.clone(), u(8))
        .unwrap()
        .input(t0.clone(), u(8))
        .unwrap()
        .input(t1.clone(), u(8))
        .unwrap()
        .input(t2.clone(), u(8))
        .unwrap()
        .output(y.clone(), u(4))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(Expr::binop(BinOp::Add, Expr::Ref(a), Expr::Ref(b))),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();

    // User ports still present.
    assert!(v.contains("input [7:0] __babelrtl_t0"), "user t0:\n{v}");
    assert!(v.contains("input [7:0] __babelrtl_t1"), "user t1:\n{v}");
    assert!(v.contains("input [7:0] __babelrtl_t2"), "user t2:\n{v}");

    // Generated temp must skip 0..2 and use t3.
    assert!(
        v.contains("wire [7:0] __babelrtl_t3"),
        "expected __babelrtl_t3 after skip:\n{v}"
    );
    assert!(
        !v.contains("wire [7:0] __babelrtl_t0"),
        "must not redeclare user t0 as wire:\n{v}"
    );
    assert!(
        !v.contains("wire [7:0] __babelrtl_t1"),
        "must not redeclare user t1 as wire:\n{v}"
    );
    assert!(
        !v.contains("wire [7:0] __babelrtl_t2"),
        "must not redeclare user t2 as wire:\n{v}"
    );
    assert!(
        v.contains("assign __babelrtl_t3 = (a + b)"),
        "temp assign on free name:\n{v}"
    );
    assert!(
        v.contains("__babelrtl_t3[3:0]"),
        "select on free temp:\n{v}"
    );
}

#[test]
fn multiple_temps_skip_occupied_deterministically() {
    let t0 = id("__babelrtl_t0");
    let a = id("a");
    let b = id("b");
    let y0 = id("y0");
    let y1 = id("y1");

    let module = Module::builder(id("m"))
        .input(a.clone(), u(8))
        .unwrap()
        .input(b.clone(), u(8))
        .unwrap()
        .input(t0, u(8))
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
    assert_eq!(v1, v2, "deterministic emission");

    // t0 occupied → first free is t1, second is t2.
    assert!(v1.contains("__babelrtl_t1") && v1.contains("__babelrtl_t2"));
    assert!(
        !v1.contains("wire [7:0] __babelrtl_t0"),
        "no duplicate user t0:\n{v1}"
    );
    let i1 = v1.find("wire [7:0] __babelrtl_t1").expect("t1 wire");
    let i2 = v1.find("wire [7:0] __babelrtl_t2").expect("t2 wire");
    assert!(i1 < i2, "temps in allocation order:\n{v1}");
}

#[test]
fn module_name_collision_is_skipped() {
    // Module named like a temp candidate forces a skip if used as occupied.
    let a = id("a");
    let b = id("b");
    let y = id("y");
    let module = Module::builder(id("__babelrtl_t0"))
        .input(a.clone(), u(8))
        .unwrap()
        .input(b.clone(), u(8))
        .unwrap()
        .output(y.clone(), u(4))
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: u(4),
                expr: Box::new(Expr::binop(BinOp::Add, Expr::Ref(a), Expr::Ref(b))),
            },
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(v.starts_with("module __babelrtl_t0"), "module name:\n{v}");
    assert!(
        !v.contains("wire [7:0] __babelrtl_t0"),
        "must not shadow module name:\n{v}"
    );
    assert!(v.contains("wire [7:0] __babelrtl_t1"), "skip to t1:\n{v}");
}
