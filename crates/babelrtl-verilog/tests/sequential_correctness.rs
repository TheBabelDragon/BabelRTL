//! Sequential emission correctness: resets, clocks, signed constants, casts.

use babelrtl_core::Ident;
use babelrtl_ir::{Expr, Module, ResetSpec, StorageKind};
use babelrtl_types::{BinOp, ConstValue, SignalType};
use babelrtl_verify::validate_module;
use babelrtl_verilog::{emit_module, EmitError};

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

fn u8() -> SignalType {
    SignalType::unsigned(8).unwrap()
}

fn bit() -> SignalType {
    SignalType::bit()
}

#[test]
fn missing_clock_is_rejected() {
    // Sequential assign to a wire (no Register storage) must fail emission.
    let out = id("out");
    let module = Module::builder(id("m"))
        .output(out.clone(), u8())
        .unwrap()
        .assign(out.clone(), Expr::Const(ConstValue::zero(u8())))
        .seq_assign(out, Expr::Const(ConstValue::new(1, u8())))
        .build();

    let err = emit_module(&module).unwrap_err();
    match err {
        EmitError::Unsupported(msg) => {
            assert!(
                msg.contains("Register") || msg.contains("clock") || msg.contains("sequential"),
                "unexpected message: {msg}"
            );
        }
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn active_low_sync_reset_emits_correct_condition() {
    let clk = id("clk");
    let rst_n = id("rst_n");
    let q = id("q");
    let module = Module::builder(id("m"))
        .input(clk.clone(), bit())
        .unwrap()
        .input(rst_n.clone(), bit())
        .unwrap()
        .output(q.clone(), u8())
        .unwrap()
        .clock(clk.clone())
        .reg(
            q.clone(),
            u8(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: rst_n,
                    active_high: false,
                    async_reset: false,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .seq_assign(q, Expr::Const(ConstValue::new(1, u8())))
        .build();

    let report = validate_module(&module);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("always @(posedge clk) begin"),
        "must stay synchronous:\n{v}"
    );
    assert!(!v.contains("or negedge"), "must not become async:\n{v}");
    assert!(v.contains("if (!rst_n)"), "active-low condition:\n{v}");
    assert!(v.contains("q <= 8'h0;"), "reset value:\n{v}");
}

#[test]
fn async_reset_emits_async_sensitivity() {
    let clk = id("clk");
    let rst = id("rst");
    let q = id("q");
    let module = Module::builder(id("m"))
        .input(clk.clone(), bit())
        .unwrap()
        .input(rst.clone(), bit())
        .unwrap()
        .output(q.clone(), u8())
        .unwrap()
        .clock(clk.clone())
        .reg(
            q.clone(),
            u8(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: rst,
                    active_high: true,
                    async_reset: true,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .seq_assign(q, Expr::Const(ConstValue::new(3, u8())))
        .build();

    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("always @(posedge clk or posedge rst)"),
        "async sensitivity:\n{v}"
    );
    assert!(v.contains("if (rst)"), "reset condition:\n{v}");
}

#[test]
fn multiple_regs_same_clock_and_reset_share_block() {
    let clk = id("clk");
    let rst = id("rst");
    let a = id("a");
    let b = id("b");
    let module = Module::builder(id("m"))
        .input(clk.clone(), bit())
        .unwrap()
        .input(rst.clone(), bit())
        .unwrap()
        .output(a.clone(), u8())
        .unwrap()
        .output(b.clone(), u8())
        .unwrap()
        .clock(clk.clone())
        .reg(
            a.clone(),
            u8(),
            StorageKind::Register {
                clock: clk.clone(),
                reset: Some(ResetSpec {
                    signal: rst.clone(),
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .reg(
            b.clone(),
            u8(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: rst,
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::new(0xff, u8()),
                }),
            },
        )
        .unwrap()
        .seq_assign(a, Expr::Const(ConstValue::new(1, u8())))
        .seq_assign(b, Expr::Const(ConstValue::new(2, u8())))
        .build();

    let v = emit_module(&module).unwrap();
    let always_count = v.matches("always @(posedge clk)").count();
    assert_eq!(always_count, 1, "expected a single shared block:\n{v}");
    assert!(v.contains("a <= 8'h0;"), "a reset value:\n{v}");
    assert!(v.contains("b <= 8'hff;"), "b reset value:\n{v}");
    assert!(v.contains("a <= 8'h1;"), "a next:\n{v}");
    assert!(v.contains("b <= 8'h2;"), "b next:\n{v}");
}

#[test]
fn mixed_async_and_sync_reset_produce_separate_blocks() {
    let clk = id("clk");
    let rst_s = id("rst_s");
    let rst_a = id("rst_a");
    let qs = id("qs");
    let qa = id("qa");
    let module = Module::builder(id("m"))
        .input(clk.clone(), bit())
        .unwrap()
        .input(rst_s.clone(), bit())
        .unwrap()
        .input(rst_a.clone(), bit())
        .unwrap()
        .output(qs.clone(), u8())
        .unwrap()
        .output(qa.clone(), u8())
        .unwrap()
        .clock(clk.clone())
        .reg(
            qs.clone(),
            u8(),
            StorageKind::Register {
                clock: clk.clone(),
                reset: Some(ResetSpec {
                    signal: rst_s,
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .reg(
            qa.clone(),
            u8(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: rst_a,
                    active_high: true,
                    async_reset: true,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .seq_assign(qs, Expr::Const(ConstValue::new(1, u8())))
        .seq_assign(qa, Expr::Const(ConstValue::new(2, u8())))
        .build();

    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("always @(posedge clk) begin"),
        "sync domain present:\n{v}"
    );
    assert!(
        v.contains("always @(posedge clk or posedge rst_a)"),
        "async domain present:\n{v}"
    );
    assert!(
        !v.contains("or posedge rst_s"),
        "sync reset must not appear in sensitivity:\n{v}"
    );
}

#[test]
fn different_reset_signals_produce_separate_blocks() {
    let clk = id("clk");
    let r1 = id("r1");
    let r2 = id("r2");
    let q1 = id("q1");
    let q2 = id("q2");
    let module = Module::builder(id("m"))
        .input(clk.clone(), bit())
        .unwrap()
        .input(r1.clone(), bit())
        .unwrap()
        .input(r2.clone(), bit())
        .unwrap()
        .output(q1.clone(), u8())
        .unwrap()
        .output(q2.clone(), u8())
        .unwrap()
        .clock(clk.clone())
        .reg(
            q1.clone(),
            u8(),
            StorageKind::Register {
                clock: clk.clone(),
                reset: Some(ResetSpec {
                    signal: r1,
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .reg(
            q2.clone(),
            u8(),
            StorageKind::Register {
                clock: clk,
                reset: Some(ResetSpec {
                    signal: r2,
                    active_high: true,
                    async_reset: false,
                    value: ConstValue::zero(u8()),
                }),
            },
        )
        .unwrap()
        .seq_assign(q1, Expr::Const(ConstValue::new(1, u8())))
        .seq_assign(q2, Expr::Const(ConstValue::new(2, u8())))
        .build();

    let v = emit_module(&module).unwrap();
    assert_eq!(
        v.matches("always @(posedge clk)").count(),
        2,
        "two reset domains need two blocks:\n{v}"
    );
    assert!(v.contains("if (r1)"), "r1 domain:\n{v}");
    assert!(v.contains("if (r2)"), "r2 domain:\n{v}");
}

#[test]
fn signed_constant_emits_verilog2001_signed_hex() {
    let y = id("y");
    let module = Module::builder(id("m"))
        .output(y.clone(), SignalType::signed(8).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Const(ConstValue::new(0xff, SignalType::signed(8).unwrap())),
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(
        v.contains("8'shff") || v.contains("8'shFF"),
        "expected signed hex constant:\n{v}"
    );
    assert!(!v.contains("8'( "), "must not use SV sized cast:\n{v}");
}

#[test]
fn cast_emits_signed_system_function_not_sv_cast() {
    let a = id("a");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), u8())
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
    assert!(v.contains("$signed(a)"), "expected $signed:\n{v}");
    assert!(
        !v.contains("8'("),
        "must not emit SystemVerilog cast syntax:\n{v}"
    );
}

#[test]
fn arithmetic_shift_uses_verilog2001_operator() {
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
                Expr::Const(ConstValue::new(1, u8())),
            ),
        )
        .build();

    let v = emit_module(&module).unwrap();
    assert!(v.contains(">>>"), "arithmetic shift:\n{v}");
}
