//! Integration tests: build IR → validate → emit → compare fixtures.

use babelrtl_core::Ident;
use babelrtl_ir::{Design, Expr, Module, ResetSpec, StorageKind};
use babelrtl_types::{BinOp, ConstValue, SignalType};
use babelrtl_verify::validate_design;
use babelrtl_verilog::{emit_design, emit_module};

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

fn adder_design() -> Design {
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

fn counter_design() -> Design {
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

#[test]
fn adder_validates_and_emits() {
    let design = adder_design();
    let report = validate_design(&design);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let v = emit_design(&design).unwrap();
    assert!(v.contains("module adder"));
    assert!(v.contains("assign sum = (a + b);"));
    assert!(v.contains("endmodule"));

    let v2 = emit_design(&design).unwrap();
    assert_eq!(v, v2);
}

#[test]
fn counter_validates_and_emits() {
    let design = counter_design();
    let report = validate_design(&design);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let v = emit_module(design.get_module(&id("counter")).unwrap()).unwrap();
    assert!(v.contains("module counter"));
    assert!(v.contains("always @(posedge clk)"));
    assert!(v.contains("count <= (count + 8'h1);"));
    assert!(v.contains("if (rst)"));
}

#[test]
fn fixture_adder_matches() {
    let design = adder_design();
    let v = emit_design(&design).unwrap();
    let fixture = include_str!("fixtures/adder.v");
    let norm = |s: &str| {
        s.lines()
            .map(|l| l.trim_end())
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string()
    };
    assert_eq!(norm(&v), norm(fixture), "emitted Verilog diverged from fixture");
}

#[test]
fn width_mismatch_fails_validation() {
    let a = id("a");
    let b = id("b");
    let module = Module::builder(id("bad"))
        .input(a.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .output(b.clone(), SignalType::unsigned(4).unwrap())
        .unwrap()
        .assign(b, Expr::Ref(a))
        .build();
    let mut design = Design::new();
    design.add_module(module).unwrap();
    let report = validate_design(&design);
    assert!(report.has_errors());
}
