//! Simulation interfaces for BabelRTL.
//!
//! External simulators (Verilator, commercial tools, etc.) are optional.
//! Core tests never require them. This crate defines the trait surface
//! so that simulator backends can be plugged in later.

#![deny(missing_docs)]
#![warn(clippy::all)]

use babelrtl_ir::Design;
use thiserror::Error;

/// Errors from simulation backends.
#[derive(Debug, Error)]
pub enum SimError {
    /// Backend not available on this system.
    #[error("simulator backend `{0}` is not available")]
    Unavailable(&'static str),

    /// Simulation failed with a message.
    #[error("simulation error: {0}")]
    Message(String),
}

/// Result type for simulation.
pub type SimResult<T> = Result<T, SimError>;

/// Trait for cycle-accurate or event-driven simulation backends.
pub trait Simulator {
    /// Backend name.
    fn name(&self) -> &'static str;

    /// Prepare a design for simulation (elaborate, compile, etc.).
    fn elaborate(&mut self, design: &Design) -> SimResult<()>;

    /// Run for the given number of cycles (best-effort for event-driven).
    fn run_cycles(&mut self, cycles: u64) -> SimResult<()>;
}

/// A stub simulator that always reports unavailability.
///
/// Used by the CLI and tests when no external tool is linked.
pub struct UnavailableSimulator {
    /// Name shown to the user.
    pub name: &'static str,
}

impl Simulator for UnavailableSimulator {
    fn name(&self) -> &'static str {
        self.name
    }

    fn elaborate(&mut self, _design: &Design) -> SimResult<()> {
        Err(SimError::Unavailable(self.name))
    }

    fn run_cycles(&mut self, _cycles: u64) -> SimResult<()> {
        Err(SimError::Unavailable(self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babelrtl_ir::Design;

    #[test]
    fn unavailable_simulator() {
        let mut sim = UnavailableSimulator { name: "verilator" };
        let err = sim.elaborate(&Design::new()).unwrap_err();
        assert!(matches!(err, SimError::Unavailable("verilator")));
    }
}
