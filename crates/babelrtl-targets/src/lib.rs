//! Target interfaces for FPGA and ASIC backends.
//!
//! Yosys, vendor toolchains, and CIRCT are optional. Core tests do not
//! require them. This crate defines the trait surface for future
//! target-specific lowering and reporting.

#![deny(missing_docs)]
#![warn(clippy::all)]

use babelrtl_ir::Design;
use thiserror::Error;

/// Errors from target backends.
#[derive(Debug, Error)]
pub enum TargetError {
    /// Target is not implemented or not available.
    #[error("target `{0}` is not available")]
    Unavailable(&'static str),

    /// Target-specific failure.
    #[error("target error: {0}")]
    Message(String),
}

/// Result type for target operations.
pub type TargetResult<T> = Result<T, TargetError>;

/// Trait implemented by synthesis / place-and-route targets.
pub trait Target {
    /// Target name (e.g. "xilinx-ultrascale", "sky130").
    fn name(&self) -> &'static str;

    /// Lower or export a design for this target.
    fn lower(&self, design: &Design) -> TargetResult<TargetArtifact>;
}

/// Opaque artifact produced by a target (path, bitstream handle, report, …).
#[derive(Debug, Clone)]
pub struct TargetArtifact {
    /// Human-readable summary.
    pub summary: String,
    /// Optional path to a generated file.
    pub path: Option<String>,
}

/// Stub target that always reports unavailability.
pub struct UnavailableTarget {
    /// Name shown to the user.
    pub name: &'static str,
}

impl Target for UnavailableTarget {
    fn name(&self) -> &'static str {
        self.name
    }

    fn lower(&self, _design: &Design) -> TargetResult<TargetArtifact> {
        Err(TargetError::Unavailable(self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babelrtl_ir::Design;

    #[test]
    fn unavailable_target() {
        let t = UnavailableTarget { name: "yosys" };
        let err = t.lower(&Design::new()).unwrap_err();
        assert!(matches!(err, TargetError::Unavailable("yosys")));
    }
}
