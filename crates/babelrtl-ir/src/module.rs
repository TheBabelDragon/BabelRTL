//! Module-level IR structures and builder.

use indexmap::IndexMap;

use babelrtl_core::Ident;
use babelrtl_types::SignalType;

use crate::{
    Assignment, Expr, IrError, IrResult, Memory, Port, PortDir, SeqAssignment, Signal, StorageKind,
};

/// A hardware module in the IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// Module name.
    pub name: Ident,
    /// Ports in declaration order.
    pub ports: Vec<Port>,
    /// Internal signals (wires and registers).
    pub signals: IndexMap<Ident, Signal>,
    /// Combinational assignments.
    pub assigns: Vec<Assignment>,
    /// Sequential assignments (associated with registers).
    pub seq_assigns: Vec<SeqAssignment>,
    /// Memory declarations.
    pub memories: Vec<Memory>,
    /// Clock domains declared in this module (signal names that are clocks).
    pub clocks: Vec<Ident>,
    /// Reset signals declared in this module.
    pub resets: Vec<Ident>,
}

impl Module {
    /// Start building a module.
    pub fn builder(name: Ident) -> ModuleBuilder {
        ModuleBuilder {
            name,
            ports: Vec::new(),
            signals: IndexMap::new(),
            assigns: Vec::new(),
            seq_assigns: Vec::new(),
            memories: Vec::new(),
            clocks: Vec::new(),
            resets: Vec::new(),
            port_names: IndexMap::new(),
        }
    }

    /// Look up a port by name.
    pub fn find_port(&self, name: &Ident) -> Option<&Port> {
        self.ports.iter().find(|p| &p.name == name)
    }

    /// Look up a signal by name.
    pub fn find_signal(&self, name: &Ident) -> Option<&Signal> {
        self.signals.get(name)
    }

    /// Return the type of a named entity (port or signal), if known.
    pub fn type_of(&self, name: &Ident) -> Option<SignalType> {
        if let Some(p) = self.find_port(name) {
            return Some(p.ty);
        }
        self.find_signal(name).map(|s| s.ty)
    }
}

/// Builder for constructing a [`Module`] with validation of duplicates.
pub struct ModuleBuilder {
    name: Ident,
    ports: Vec<Port>,
    signals: IndexMap<Ident, Signal>,
    assigns: Vec<Assignment>,
    seq_assigns: Vec<SeqAssignment>,
    memories: Vec<Memory>,
    clocks: Vec<Ident>,
    resets: Vec<Ident>,
    /// Tracks all identifiers already used (ports + signals + memories).
    port_names: IndexMap<Ident, ()>,
}

impl ModuleBuilder {
    fn register_name(&mut self, name: &Ident) -> IrResult<()> {
        if self.port_names.contains_key(name) || self.signals.contains_key(name) {
            return Err(IrError::DuplicateIdent(name.clone()));
        }
        Ok(())
    }

    /// Add a port.
    pub fn port(mut self, name: Ident, dir: PortDir, ty: SignalType) -> IrResult<Self> {
        self.register_name(&name)?;
        self.port_names.insert(name.clone(), ());
        self.ports.push(Port::new(name, dir, ty));
        Ok(self)
    }

    /// Add an input port (convenience).
    pub fn input(self, name: Ident, ty: SignalType) -> IrResult<Self> {
        self.port(name, PortDir::Input, ty)
    }

    /// Add an output port (convenience).
    pub fn output(self, name: Ident, ty: SignalType) -> IrResult<Self> {
        self.port(name, PortDir::Output, ty)
    }

    /// Declare a combinational wire.
    pub fn wire(mut self, name: Ident, ty: SignalType) -> IrResult<Self> {
        self.register_name(&name)?;
        self.signals
            .insert(name.clone(), Signal::wire(name, ty));
        Ok(self)
    }

    /// Declare a register with the given storage kind.
    ///
    /// If `name` is already an output (or inout) port, the port is treated as
    /// a sequential output and a register signal is recorded alongside it.
    /// Duplicate internal signals are still rejected.
    pub fn reg(mut self, name: Ident, ty: SignalType, storage: StorageKind) -> IrResult<Self> {
        let is_port = self.port_names.contains_key(&name);
        if !is_port {
            self.register_name(&name)?;
        } else if self.signals.contains_key(&name) {
            return Err(IrError::DuplicateIdent(name));
        }
        if let StorageKind::Register { clock, reset } = &storage {
            if clock.as_str().is_empty() {
                return Err(IrError::InvalidClockReset(
                    "clock name must not be empty".into(),
                ));
            }
            if let Some(r) = reset {
                if r.signal.as_str().is_empty() {
                    return Err(IrError::InvalidClockReset(
                        "reset signal name must not be empty".into(),
                    ));
                }
            }
        }
        self.signals
            .insert(name.clone(), Signal::reg(name, ty, storage));
        Ok(self)
    }

    /// Mark a signal as a clock domain root.
    pub fn clock(mut self, name: Ident) -> Self {
        if !self.clocks.contains(&name) {
            self.clocks.push(name);
        }
        self
    }

    /// Mark a signal as a reset.
    pub fn reset_signal(mut self, name: Ident) -> Self {
        if !self.resets.contains(&name) {
            self.resets.push(name);
        }
        self
    }

    /// Add a combinational assignment.
    pub fn assign(mut self, lhs: Ident, rhs: Expr) -> Self {
        self.assigns.push(Assignment { lhs, rhs });
        self
    }

    /// Add a sequential assignment.
    pub fn seq_assign(mut self, lhs: Ident, rhs: Expr) -> Self {
        self.seq_assigns.push(SeqAssignment { lhs, rhs });
        self
    }

    /// Add a memory.
    pub fn memory(mut self, mem: Memory) -> IrResult<Self> {
        self.register_name(&mem.name)?;
        self.signals.insert(
            mem.name.clone(),
            Signal::wire(
                mem.name.clone(),
                SignalType::unsigned(mem.width.bits()).map_err(IrError::from)?,
            ),
        );
        self.memories.push(mem);
        Ok(self)
    }

    /// Finish building the module.
    pub fn build(self) -> Module {
        Module {
            name: self.name,
            ports: self.ports,
            signals: self.signals,
            assigns: self.assigns,
            seq_assigns: self.seq_assigns,
            memories: self.memories,
            clocks: self.clocks,
            resets: self.resets,
        }
    }
}
