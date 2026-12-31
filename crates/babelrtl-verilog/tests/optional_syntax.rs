//! Optional Verilog-2001 syntax check via Icarus Verilog when available.

use babelrtl_core::Ident;
use babelrtl_ir::{Expr, Module};
use babelrtl_types::{BinOp, SignalType};
use babelrtl_verilog::emit_module;
use std::process::Command;

fn id(s: &str) -> Ident {
    Ident::new(s).unwrap()
}

#[test]
fn optional_iverilog_parses_compound_cast_module() {
    let has_iv = Command::new("which")
        .arg("iverilog")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_iv {
        eprintln!("skipping: iverilog not installed (optional)");
        return;
    }

    let a = id("a");
    let b = id("b");
    let y = id("y");
    let module = Module::builder(id("m"))
        .input(a.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .input(b.clone(), SignalType::unsigned(8).unwrap())
        .unwrap()
        .output(y.clone(), SignalType::unsigned(4).unwrap())
        .unwrap()
        .assign(
            y,
            Expr::Cast {
                ty: SignalType::unsigned(4).unwrap(),
                expr: Box::new(Expr::binop(BinOp::Add, Expr::Ref(a), Expr::Ref(b))),
            },
        )
        .build();
    let v = emit_module(&module).unwrap();

    let dir = tempfile_dir();
    let path = format!("{dir}/m.v");
    std::fs::write(&path, &v).unwrap();

    let out = Command::new("iverilog")
        .args(["-g2001", "-o", &format!("{dir}/m.out"), &path])
        .output()
        .expect("run iverilog");
    assert!(
        out.status.success(),
        "iverilog rejected module:\n{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        v
    );
}

fn tempfile_dir() -> String {
    let dir = std::env::temp_dir().join(format!("babelrtl_iv_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}
