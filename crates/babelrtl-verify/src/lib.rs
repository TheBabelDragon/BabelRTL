//! Validation of BabelRTL IR.
//!
//! Checks: width mismatches, unknown references, duplicates, clock/reset,
//! assignment direction, and unsupported expressions. Diagnostics are
//! structured; invalid designs are never silently accepted.

#![deny(missing_docs)]
#![warn(clippy::all)]

use std::collections::HashSet;

use babelrtl_core::Ident;
use babelrtl_ir::{Design, IrError, Module};
use thiserror::Error;

mod checks;

use checks::{validate_assignment, validate_seq_assignment, validate_storage};

pub use checks::infer_expr_type;

/// Diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Error that prevents successful compilation.
    Error,
    /// Warning that does not block emission.
    Warning,
}

/// A single validation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Severity.
    pub severity: Severity,
    /// Human-readable message.
    pub message: String,
    /// Optional related identifier.
    pub ident: Option<Ident>,
}

impl Diagnostic {
    /// Create an error diagnostic.
    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            message: msg.into(),
            ident: None,
        }
    }

    /// Create an error with an associated identifier.
    pub fn error_on(ident: Ident, msg: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            message: msg.into(),
            ident: Some(ident),
        }
    }

    /// Create a warning.
    pub fn warning(msg: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            message: msg.into(),
            ident: None,
        }
    }
}

/// Result of validating a design or module.
#[derive(Debug, Clone, Default)]
pub struct ValidationReport {
    /// Collected diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl ValidationReport {
    /// True if any error-severity diagnostics are present.
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// Number of errors.
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// Merge another report into this one.
    pub fn extend(&mut self, other: ValidationReport) {
        self.diagnostics.extend(other.diagnostics);
    }
}

/// Validation errors that abort early.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// Underlying IR error.
    #[error(transparent)]
    Ir(#[from] IrError),
}

/// Validate an entire design.
pub fn validate_design(design: &Design) -> ValidationReport {
    let mut report = ValidationReport::default();
    if design.modules.is_empty() {
        report
            .diagnostics
            .push(Diagnostic::error("design contains no modules"));
        return report;
    }
    if let Some(top) = &design.top {
        if !design.modules.contains_key(top) {
            report.diagnostics.push(Diagnostic::error_on(
                top.clone(),
                format!("top module `{top}` not found in design"),
            ));
        }
    }
    for module in design.modules() {
        report.extend(validate_module(module));
    }
    report
}

/// Validate a single module.
pub fn validate_module(module: &Module) -> ValidationReport {
    let mut report = ValidationReport::default();
    let mut names: HashSet<&Ident> = HashSet::new();

    for port in &module.ports {
        if !names.insert(&port.name) {
            report.diagnostics.push(Diagnostic::error_on(
                port.name.clone(),
                format!("duplicate port `{}`", port.name),
            ));
        }
    }

    for (name, signal) in &module.signals {
        let is_port = module.find_port(name).is_some();
        if !is_port && !names.insert(name) {
            report.diagnostics.push(Diagnostic::error_on(
                name.clone(),
                format!("duplicate signal `{}`", name),
            ));
        }
        if let Some(storage) = &signal.storage {
            validate_storage(module, name, storage, &mut report);
        }
    }

    for mem in &module.memories {
        if mem.depth == 0 {
            report.diagnostics.push(Diagnostic::error_on(
                mem.name.clone(),
                format!("memory `{}` has zero depth", mem.name),
            ));
        }
        if module.type_of(&mem.clock).is_none() {
            report.diagnostics.push(Diagnostic::error_on(
                mem.clock.clone(),
                format!(
                    "memory `{}` references unknown clock `{}`",
                    mem.name, mem.clock
                ),
            ));
        }
    }

    for assign in &module.assigns {
        validate_assignment(module, assign, false, &mut report);
    }
    for seq in &module.seq_assigns {
        validate_seq_assignment(module, seq, &mut report);
    }

    for clk in &module.clocks {
        if module.type_of(clk).is_none() {
            report.diagnostics.push(Diagnostic::error_on(
                clk.clone(),
                format!("declared clock `{clk}` is not a port or signal"),
            ));
        }
    }
    for rst in &module.resets {
        if module.type_of(rst).is_none() {
            report.diagnostics.push(Diagnostic::error_on(
                rst.clone(),
                format!("declared reset `{rst}` is not a port or signal"),
            ));
        }
    }
    report
}
