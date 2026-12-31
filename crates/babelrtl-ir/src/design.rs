//! Top-level design container holding one or more modules.

use indexmap::IndexMap;

use babelrtl_core::Ident;

use crate::{IrError, IrResult, Module};

/// A complete design: a collection of modules with a designated top module.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Design {
    /// Modules keyed by name (insertion order preserved).
    pub modules: IndexMap<Ident, Module>,
    /// Name of the top-level module, if designated.
    pub top: Option<Ident>,
}

impl Design {
    /// Create an empty design.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a module. Fails on duplicate name.
    pub fn add_module(&mut self, module: Module) -> IrResult<()> {
        if self.modules.contains_key(&module.name) {
            return Err(IrError::DuplicateIdent(module.name.clone()));
        }
        self.modules.insert(module.name.clone(), module);
        Ok(())
    }

    /// Set the top module. The module must already be present.
    pub fn set_top(&mut self, name: Ident) -> IrResult<()> {
        if !self.modules.contains_key(&name) {
            return Err(IrError::UnknownRef(name));
        }
        self.top = Some(name);
        Ok(())
    }

    /// Get a module by name.
    pub fn get_module(&self, name: &Ident) -> Option<&Module> {
        self.modules.get(name)
    }

    /// Iterate modules in insertion order.
    pub fn modules(&self) -> impl Iterator<Item = &Module> {
        self.modules.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StorageKind;
    use babelrtl_core::Ident;
    use babelrtl_types::SignalType;

    fn id(s: &str) -> Ident {
        Ident::new(s).unwrap()
    }

    #[test]
    fn build_simple_counter() {
        let clk = id("clk");
        let rst = id("rst");
        let count = id("count");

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
                    reset: None,
                },
            )
            .unwrap()
            .build();

        assert_eq!(module.ports.len(), 3);
        assert!(module.find_signal(&count).unwrap().is_sequential());
    }

    #[test]
    fn duplicate_port_rejected() {
        let result = Module::builder(id("m"))
            .input(id("a"), SignalType::bit())
            .unwrap()
            .input(id("a"), SignalType::bit());
        assert!(matches!(result, Err(IrError::DuplicateIdent(_))));
    }
}
