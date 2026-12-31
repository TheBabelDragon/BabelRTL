//! Strongly typed, Verilog-independent hardware intermediate representation.
//!
//! The IR supports:
//! - Combinational logic (wires, continuous assignments, expressions)
//! - Registers and sequential logic
//! - Clock and reset definitions
//! - Integer and bit-vector arithmetic
//! - Memories
//! - Finite-state machines (encoded as registers + combinational next-state)
//! - Explicit signal widths and signedness
//!
//! The IR is intentionally independent of any particular HDL surface syntax
//! so that multiple frontends and backends can share the same representation.

#![deny(missing_docs)]
#![warn(clippy::all)]

mod design;
mod expr;
mod module;

pub use design::*;
pub use expr::*;
pub use module::*;

use babelrtl_core::{CoreError, Ident};
use babelrtl_types::{SignalType, TypeError};
use thiserror::Error;

/// Errors that can occur while building or manipulating IR.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IrError {
    /// Core identifier / invariant error.
    #[error(transparent)]
    Core(#[from] CoreError),

    /// Type / width error.
    #[error(transparent)]
    Type(#[from] TypeError),

    /// Duplicate identifier within a scope.
    #[error("duplicate identifier `{0}`")]
    DuplicateIdent(Ident),

    /// Reference to an unknown signal or port.
    #[error("unknown reference `{0}`")]
    UnknownRef(Ident),

    /// Invalid clock or reset configuration.
    #[error("invalid clock/reset definition: {0}")]
    InvalidClockReset(String),

    /// Unsupported construct for the current stage.
    #[error("unsupported operation: {0}")]
    Unsupported(String),

    /// Generic builder error.
    #[error("{0}")]
    Message(String),
}

/// Result type for IR operations.
pub type IrResult<T> = Result<T, IrError>;

/// Direction of a module port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortDir {
    /// Input port.
    Input,
    /// Output port.
    Output,
    /// Bidirectional port.
    Inout,
}

impl std::fmt::Display for PortDir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PortDir::Input => write!(f, "input"),
            PortDir::Output => write!(f, "output"),
            PortDir::Inout => write!(f, "inout"),
        }
    }
}

/// A module port declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    /// Port name.
    pub name: Ident,
    /// Direction.
    pub dir: PortDir,
    /// Signal type (width + signedness).
    pub ty: SignalType,
}

impl Port {
    /// Create a new port.
    pub fn new(name: Ident, dir: PortDir, ty: SignalType) -> Self {
        Self { name, dir, ty }
    }
}

/// Kind of sequential storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageKind {
    /// Edge-triggered register (flip-flop).
    Register {
        /// Clock signal name.
        clock: Ident,
        /// Optional synchronous or asynchronous reset.
        reset: Option<ResetSpec>,
    },
    /// Level-sensitive latch (supported but discouraged).
    Latch {
        /// Enable signal.
        enable: Ident,
    },
}

/// Reset polarity and timing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetSpec {
    /// Reset signal name.
    pub signal: Ident,
    /// Active-high when true, active-low when false.
    pub active_high: bool,
    /// Asynchronous when true, synchronous when false.
    pub async_reset: bool,
    /// Value loaded on reset (must match register width).
    pub value: babelrtl_types::ConstValue,
}

/// A named signal inside a module (wire or register).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    /// Signal name.
    pub name: Ident,
    /// Type.
    pub ty: SignalType,
    /// Storage kind; `None` means combinational wire.
    pub storage: Option<StorageKind>,
}

impl Signal {
    /// Create a combinational wire.
    pub fn wire(name: Ident, ty: SignalType) -> Self {
        Self {
            name,
            ty,
            storage: None,
        }
    }

    /// Create a register.
    pub fn reg(name: Ident, ty: SignalType, storage: StorageKind) -> Self {
        Self {
            name,
            ty,
            storage: Some(storage),
        }
    }

    /// True if this is a sequential element.
    pub fn is_sequential(&self) -> bool {
        self.storage.is_some()
    }
}

/// A continuous (combinational) assignment: `lhs = rhs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// Destination signal.
    pub lhs: Ident,
    /// Source expression.
    pub rhs: Expr,
}

/// A sequential assignment executed on the associated clock edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeqAssignment {
    /// Destination register.
    pub lhs: Ident,
    /// Next-state expression.
    pub rhs: Expr,
}

/// Simple memory declaration (synchronous read/write foundation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    /// Memory name.
    pub name: Ident,
    /// Width of each word.
    pub width: babelrtl_types::Width,
    /// Number of words (depth).
    pub depth: u32,
    /// Clock for synchronous ports.
    pub clock: Ident,
}

/// A finite-state machine is represented by a state register plus
/// combinational next-state and output logic. The IR does not yet
/// provide a higher-level FSM builder; users construct the pieces
/// explicitly. This type documents the intended pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsmInfo {
    /// Name of the state register.
    pub state_reg: Ident,
    /// Encoding width of the state.
    pub state_width: babelrtl_types::Width,
}
