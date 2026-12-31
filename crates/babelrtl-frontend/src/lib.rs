//! Frontend interfaces for HDL sources.
//!
//! This crate defines the trait surface that future SystemVerilog, VHDL,
//! and other language frontends must implement. No concrete language
//! frontend is provided in the foundation release; the traits exist so
//! that backends and the IR remain independent of surface syntax.

#![deny(missing_docs)]
#![warn(clippy::all)]

use babelrtl_core::Ident;
use babelrtl_ir::{Design, IrError};
use thiserror::Error;

/// Errors produced by a frontend.
#[derive(Debug, Error)]
pub enum FrontendError {
    /// Parse or lower error with a message.
    #[error("frontend error: {0}")]
    Message(String),

    /// IR construction failed.
    #[error(transparent)]
    Ir(#[from] IrError),

    /// The requested frontend is not implemented.
    #[error("frontend `{0}` is not implemented in this build")]
    NotImplemented(&'static str),
}

/// Result type for frontend operations.
pub type FrontendResult<T> = Result<T, FrontendError>;

/// Trait for language frontends that lower source text into a [`Design`].
///
/// Future crates (e.g. `babelrtl-sv`, `babelrtl-vhdl`) will implement this
/// trait. The foundation only provides the interface.
pub trait Frontend {
    /// Human-readable name of the frontend (e.g. "systemverilog").
    fn name(&self) -> &'static str;

    /// File extensions this frontend accepts (e.g. `["sv", "svh"]`).
    fn extensions(&self) -> &[&'static str];

    /// Parse and lower source into a design.
    fn parse(&self, source: &str, name: Option<Ident>) -> FrontendResult<Design>;
}

/// A placeholder frontend that always reports "not implemented".
///
/// Useful for wiring CLI flags before real frontends land.
pub struct UnsupportedFrontend {
    /// Name reported to the user.
    pub name: &'static str,
}

impl Frontend for UnsupportedFrontend {
    fn name(&self) -> &'static str {
        self.name
    }

    fn extensions(&self) -> &[&'static str] {
        &[]
    }

    fn parse(&self, _source: &str, _name: Option<Ident>) -> FrontendResult<Design> {
        Err(FrontendError::NotImplemented(self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_reports_not_implemented() {
        let fe = UnsupportedFrontend {
            name: "systemverilog",
        };
        let err = fe.parse("module m; endmodule", None).unwrap_err();
        assert!(matches!(
            err,
            FrontendError::NotImplemented("systemverilog")
        ));
    }
}
