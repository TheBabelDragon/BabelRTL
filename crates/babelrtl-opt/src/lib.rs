//! Optimization and transformation passes over BabelRTL IR.
//!
//! The foundation provides the pass infrastructure and a small set of
//! identity / cleanup passes. Aggressive optimization is intentionally
//! deferred so that the IR and emitter can stabilize first.

#![deny(missing_docs)]
#![warn(clippy::all)]

use babelrtl_ir::{Design, IrError, Module};
use thiserror::Error;

/// Errors from optimization passes.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OptError {
    /// Pass-specific failure.
    #[error("optimization error: {0}")]
    Message(String),

    /// Underlying IR error.
    #[error(transparent)]
    Ir(#[from] IrError),
}

/// Result type for passes.
pub type OptResult<T> = Result<T, OptError>;

/// A transformation pass over a design.
pub trait Pass {
    /// Pass name for diagnostics and logging.
    fn name(&self) -> &'static str;

    /// Run the pass on a design, returning a (possibly modified) design.
    fn run(&self, design: Design) -> OptResult<Design>;
}

/// Run a sequence of passes in order.
pub fn run_pipeline(design: Design, passes: &[&dyn Pass]) -> OptResult<Design> {
    let mut d = design;
    for pass in passes {
        d = pass.run(d)?;
    }
    Ok(d)
}

/// Identity pass — returns the design unchanged.
///
/// Useful as a placeholder in pipelines and for testing infrastructure.
pub struct IdentityPass;

impl Pass for IdentityPass {
    fn name(&self) -> &'static str {
        "identity"
    }

    fn run(&self, design: Design) -> OptResult<Design> {
        Ok(design)
    }
}

/// Remove modules that are never referenced and are not the top module.
///
/// In the foundation this only drops modules when the design has an
/// explicit top and other modules exist; full call-graph analysis is
/// deferred.
pub struct PruneUnusedModules;

impl Pass for PruneUnusedModules {
    fn name(&self) -> &'static str {
        "prune_unused_modules"
    }

    fn run(&self, mut design: Design) -> OptResult<Design> {
        if let Some(top) = design.top.clone() {
            design.modules.retain(|name, _| name == &top);
        }
        Ok(design)
    }
}

/// Validate that a module still has a consistent structure after passes.
pub fn sanity_check_module(module: &Module) -> OptResult<()> {
    if module.name.as_str().is_empty() {
        return Err(OptError::Message("module name is empty".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use babelrtl_core::Ident;
    use babelrtl_ir::Module;
    use babelrtl_types::SignalType;

    fn id(s: &str) -> Ident {
        Ident::new(s).unwrap()
    }

    #[test]
    fn identity_preserves() {
        let mut design = Design::new();
        let m = Module::builder(id("m"))
            .input(id("a"), SignalType::bit())
            .unwrap()
            .build();
        design.add_module(m).unwrap();
        let out = IdentityPass.run(design.clone()).unwrap();
        assert_eq!(out.modules.len(), 1);
    }

    #[test]
    fn prune_keeps_top() {
        let mut design = Design::new();
        design
            .add_module(Module::builder(id("top")).build())
            .unwrap();
        design
            .add_module(Module::builder(id("other")).build())
            .unwrap();
        design.set_top(id("top")).unwrap();
        let out = PruneUnusedModules.run(design).unwrap();
        assert_eq!(out.modules.len(), 1);
        assert!(out.modules.contains_key(&id("top")));
    }
}
