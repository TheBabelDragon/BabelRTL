//! Core utilities, error types, and shared primitives for BabelRTL.
//!
//! This crate provides the foundational error handling and identifier
//! types used across the BabelRTL workspace. It has no dependency on
//! the IR or any backend so that all crates can share a common base.

#![deny(missing_docs)]
#![warn(clippy::all)]

use std::fmt;

use thiserror::Error;

/// Unique identifier for signals, modules, ports, and other named entities.
///
/// Identifiers are interned as owned strings for simplicity in the foundation
/// release. Future versions may switch to string interning for performance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ident(String);

impl Ident {
    /// Create a new identifier from a string.
    ///
    /// Returns an error if the name is empty or contains characters that
    /// would be invalid in Verilog (to keep emission deterministic).
    pub fn new(name: impl Into<String>) -> Result<Self, CoreError> {
        let name = name.into();
        if name.is_empty() {
            return Err(CoreError::EmptyIdentifier);
        }
        if !is_valid_ident(&name) {
            return Err(CoreError::InvalidIdentifier(name));
        }
        Ok(Ident(name))
    }

    /// Create an identifier without validation (for internal use only).
    pub fn new_unchecked(name: impl Into<String>) -> Self {
        Ident(name.into())
    }

    /// Borrow the underlying string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl AsRef<str> for Ident {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Check whether a string is a legal identifier for emission.
fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Core error type shared across BabelRTL crates.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Identifier was empty.
    #[error("identifier must not be empty")]
    EmptyIdentifier,

    /// Identifier contains illegal characters.
    #[error("invalid identifier `{0}`: must start with letter or underscore and contain only alphanumeric characters or underscores")]
    InvalidIdentifier(String),

    /// A generic internal invariant was violated.
    #[error("internal error: {0}")]
    Internal(String),
}

/// Result type alias using [`CoreError`].
pub type CoreResult<T> = Result<T, CoreError>;

/// Source location for diagnostics (optional in the foundation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    /// Byte offset of the start (inclusive).
    pub start: u32,
    /// Byte offset of the end (exclusive).
    pub end: u32,
}

impl Span {
    /// Create a new span.
    pub fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// An unknown / synthetic span.
    pub fn unknown() -> Self {
        Self { start: 0, end: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_identifiers() {
        assert!(Ident::new("clk").is_ok());
        assert!(Ident::new("_reset").is_ok());
        assert!(Ident::new("data_out_42").is_ok());
    }

    #[test]
    fn invalid_identifiers() {
        assert!(matches!(Ident::new(""), Err(CoreError::EmptyIdentifier)));
        assert!(Ident::new("1abc").is_err());
        assert!(Ident::new("foo-bar").is_err());
        assert!(Ident::new("foo.bar").is_err());
    }
}
