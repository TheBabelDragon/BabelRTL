//! Expression nodes of the hardware IR.

use babelrtl_core::Ident;
use babelrtl_types::{BinOp, ConstValue, SignalType, UnOp};

/// An expression in the hardware IR.
///
/// Expressions are pure combinational. Sequential behaviour is expressed
/// exclusively through sequential assignments and storage kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// Reference to a signal, port, or constant name.
    Ref(Ident),
    /// Literal constant.
    Const(ConstValue),
    /// Binary operation.
    BinOp {
        /// Operator.
        op: BinOp,
        /// Left operand.
        lhs: Box<Expr>,
        /// Right operand.
        rhs: Box<Expr>,
    },
    /// Unary operation.
    UnOp {
        /// Operator.
        op: UnOp,
        /// Operand.
        expr: Box<Expr>,
    },
    /// Bit-select or range-select: `expr[msb:lsb]` (msb >= lsb).
    Select {
        /// Base expression.
        expr: Box<Expr>,
        /// Most-significant bit index.
        msb: u32,
        /// Least-significant bit index.
        lsb: u32,
    },
    /// Concatenation `{a, b, c}` (leftmost is MSB).
    Concat(Vec<Expr>),
    /// Conditional (ternary) expression: `cond ? then_e : else_e`.
    Mux {
        /// Condition (must be 1-bit).
        cond: Box<Expr>,
        /// Value when condition is true.
        then_e: Box<Expr>,
        /// Value when condition is false.
        else_e: Box<Expr>,
    },
    /// Explicit type cast / resize (zero- or sign-extend / truncate).
    Cast {
        /// Target type.
        ty: SignalType,
        /// Source expression.
        expr: Box<Expr>,
    },
}

impl Expr {
    /// Convenience: reference expression.
    pub fn ref_(name: Ident) -> Self {
        Expr::Ref(name)
    }

    /// Convenience: constant expression.
    pub fn const_(value: ConstValue) -> Self {
        Expr::Const(value)
    }

    /// Convenience: binary operation.
    pub fn binop(op: BinOp, lhs: Expr, rhs: Expr) -> Self {
        Expr::BinOp {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        }
    }

    /// Convenience: unary operation.
    pub fn unop(op: UnOp, expr: Expr) -> Self {
        Expr::UnOp {
            op,
            expr: Box::new(expr),
        }
    }

    /// Convenience: multiplexer.
    pub fn mux(cond: Expr, then_e: Expr, else_e: Expr) -> Self {
        Expr::Mux {
            cond: Box::new(cond),
            then_e: Box::new(then_e),
            else_e: Box::new(else_e),
        }
    }
}
