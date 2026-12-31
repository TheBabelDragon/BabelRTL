//! Signal types, widths, signedness, and arithmetic primitives.
//!
//! All widths are explicit. Signedness is tracked so that arithmetic and
//! comparison operations can be validated and emitted correctly.

#![deny(missing_docs)]
#![warn(clippy::all)]

use std::fmt;

use babelrtl_core::CoreError;
use thiserror::Error;

/// Bit width of a signal or constant. Always positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Width(u32);

impl Width {
    /// Create a width. Returns an error if `bits == 0`.
    pub fn new(bits: u32) -> Result<Self, TypeError> {
        if bits == 0 {
            return Err(TypeError::ZeroWidth);
        }
        Ok(Width(bits))
    }

    /// Create a width without checking (panics on zero in debug builds).
    pub fn new_unchecked(bits: u32) -> Self {
        debug_assert!(bits > 0);
        Width(bits)
    }

    /// Number of bits.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// True if this is a single-bit width.
    pub fn is_bit(self) -> bool {
        self.0 == 1
    }
}

impl fmt::Display for Width {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Signedness of a numeric value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signedness {
    /// Unsigned interpretation.
    Unsigned,
    /// Two's-complement signed interpretation.
    Signed,
}

impl fmt::Display for Signedness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Signedness::Unsigned => write!(f, "unsigned"),
            Signedness::Signed => write!(f, "signed"),
        }
    }
}

/// Complete type of a signal or constant: width + signedness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SignalType {
    /// Bit width.
    pub width: Width,
    /// Signed or unsigned.
    pub signedness: Signedness,
}

impl SignalType {
    /// Construct a signal type.
    pub fn new(width: Width, signedness: Signedness) -> Self {
        Self { width, signedness }
    }

    /// 1-bit unsigned (common for clocks, resets, enables).
    pub fn bit() -> Self {
        Self {
            width: Width::new_unchecked(1),
            signedness: Signedness::Unsigned,
        }
    }

    /// Unsigned vector of the given width.
    pub fn unsigned(bits: u32) -> Result<Self, TypeError> {
        Ok(Self {
            width: Width::new(bits)?,
            signedness: Signedness::Unsigned,
        })
    }

    /// Signed vector of the given width.
    pub fn signed(bits: u32) -> Result<Self, TypeError> {
        Ok(Self {
            width: Width::new(bits)?,
            signedness: Signedness::Signed,
        })
    }

    /// True when two types are compatible for assignment (same width).
    pub fn width_matches(&self, other: &Self) -> bool {
        self.width == other.width
    }
}

impl fmt::Display for SignalType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]", self.signedness, self.width)
    }
}

/// A typed integer constant used in the IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstValue {
    /// Bit pattern stored as an unsigned integer (two's complement for signed).
    pub bits: u128,
    /// Type of the constant.
    pub ty: SignalType,
}

impl ConstValue {
    /// Create a constant. The value is truncated to the type width.
    pub fn new(value: u128, ty: SignalType) -> Self {
        let mask = if ty.width.bits() >= 128 {
            u128::MAX
        } else {
            (1u128 << ty.width.bits()) - 1
        };
        Self {
            bits: value & mask,
            ty,
        }
    }

    /// Zero of the given type.
    pub fn zero(ty: SignalType) -> Self {
        Self { bits: 0, ty }
    }
}

impl fmt::Display for ConstValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}'h{:x}", self.ty.width.bits(), self.bits)
    }
}

/// Errors related to types and widths.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TypeError {
    /// Zero-bit width is illegal.
    #[error("signal width must be at least 1 bit")]
    ZeroWidth,

    /// Width mismatch between operands or assignment.
    #[error("width mismatch: expected {expected}, found {found}")]
    WidthMismatch {
        /// Expected width.
        expected: Width,
        /// Actual width.
        found: Width,
    },

    /// Operation not supported on the given types.
    #[error("unsupported operation `{op}` on types {lhs} and {rhs}")]
    UnsupportedOp {
        /// Operation name.
        op: String,
        /// Left-hand type.
        lhs: SignalType,
        /// Right-hand type.
        rhs: SignalType,
    },

    /// Wrapped core error.
    #[error(transparent)]
    Core(#[from] CoreError),
}

/// Result type for type operations.
pub type TypeResult<T> = Result<T, TypeError>;

/// Binary arithmetic / logic operators supported by the IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    /// Addition.
    Add,
    /// Subtraction.
    Sub,
    /// Multiplication.
    Mul,
    /// Bitwise AND.
    And,
    /// Bitwise OR.
    Or,
    /// Bitwise XOR.
    Xor,
    /// Logical shift left.
    Shl,
    /// Logical shift right.
    Shr,
    /// Arithmetic shift right (signed).
    Ashr,
    /// Equality.
    Eq,
    /// Inequality.
    Ne,
    /// Less-than (signedness-aware).
    Lt,
    /// Less-or-equal.
    Le,
    /// Greater-than.
    Gt,
    /// Greater-or-equal.
    Ge,
}

impl BinOp {
    /// Returns true if the result of this operator is always 1-bit.
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        )
    }

    /// Human-readable name.
    pub fn name(self) -> &'static str {
        match self {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Xor => "xor",
            BinOp::Shl => "shl",
            BinOp::Shr => "shr",
            BinOp::Ashr => "ashr",
            BinOp::Eq => "eq",
            BinOp::Ne => "ne",
            BinOp::Lt => "lt",
            BinOp::Le => "le",
            BinOp::Gt => "gt",
            BinOp::Ge => "ge",
        }
    }
}

impl fmt::Display for BinOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnOp {
    /// Bitwise NOT.
    Not,
    /// Arithmetic negation (two's complement).
    Neg,
    /// Reduction OR.
    RedOr,
    /// Reduction AND.
    RedAnd,
    /// Reduction XOR.
    RedXor,
}

impl UnOp {
    /// Human-readable name.
    pub fn name(self) -> &'static str {
        match self {
            UnOp::Not => "not",
            UnOp::Neg => "neg",
            UnOp::RedOr => "reduce_or",
            UnOp::RedAnd => "reduce_and",
            UnOp::RedXor => "reduce_xor",
        }
    }

    /// True if the result is always 1-bit.
    pub fn is_reduction(self) -> bool {
        matches!(self, UnOp::RedOr | UnOp::RedAnd | UnOp::RedXor)
    }
}

impl fmt::Display for UnOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// Infer the result type of a binary operation.
pub fn infer_binop_type(op: BinOp, lhs: SignalType, rhs: SignalType) -> TypeResult<SignalType> {
    if op.is_comparison() {
        if lhs.width != rhs.width {
            return Err(TypeError::WidthMismatch {
                expected: lhs.width,
                found: rhs.width,
            });
        }
        return Ok(SignalType::bit());
    }

    match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor => {
            if lhs.width != rhs.width {
                return Err(TypeError::WidthMismatch {
                    expected: lhs.width,
                    found: rhs.width,
                });
            }
            Ok(SignalType::new(lhs.width, lhs.signedness))
        }
        BinOp::Shl | BinOp::Shr | BinOp::Ashr => {
            Ok(SignalType::new(lhs.width, lhs.signedness))
        }
        _ => unreachable!("comparison handled above"),
    }
}

/// Infer the result type of a unary operation.
pub fn infer_unop_type(op: UnOp, operand: SignalType) -> TypeResult<SignalType> {
    if op.is_reduction() {
        Ok(SignalType::bit())
    } else {
        Ok(operand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_creation() {
        assert!(Width::new(0).is_err());
        assert_eq!(Width::new(8).unwrap().bits(), 8);
    }

    #[test]
    fn binop_inference() {
        let u8 = SignalType::unsigned(8).unwrap();
        let u8b = SignalType::unsigned(8).unwrap();
        let result = infer_binop_type(BinOp::Add, u8, u8b).unwrap();
        assert_eq!(result.width.bits(), 8);

        let cmp = infer_binop_type(BinOp::Eq, u8, u8b).unwrap();
        assert!(cmp.width.is_bit());
    }

    #[test]
    fn width_mismatch() {
        let u8 = SignalType::unsigned(8).unwrap();
        let u16 = SignalType::unsigned(16).unwrap();
        assert!(infer_binop_type(BinOp::Add, u8, u16).is_err());
    }
}
