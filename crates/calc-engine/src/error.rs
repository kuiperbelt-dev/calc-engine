//! Evaluation errors with the position of the offending text.

use std::fmt;
use std::ops::Range;

/// What went wrong, for callers that react differently (a notepad dims "not math" lines but shows math errors).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Nothing to evaluate: empty text, or words with no math in them.
    NotMath,
    /// The text does not parse: unbalanced parenthesis, dangling operator, unexpected input.
    Syntax,
    /// A name that is neither a variable, a unit nor a function.
    UnknownName,
    /// Math that cannot be done: division by zero, a value outside a function's domain, mismatched units.
    Math,
    /// A currency conversion without a rate for one of the currencies.
    NoRates,
    /// The evaluation hit the time limit.
    Timeout,
}

/// A failed evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalError {
    pub kind: ErrorKind,
    pub message: String,
    /// Byte range in the expression as the caller wrote it; None when the whole expression is at fault.
    pub span: Option<Range<usize>>,
}

impl EvalError {
    pub(crate) fn new(
        kind: ErrorKind,
        message: impl Into<String>,
        span: Option<Range<usize>>,
    ) -> Self {
        EvalError {
            kind,
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.span {
            Some(s) => write!(f, "{} (at {}..{})", self.message, s.start, s.end),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for EvalError {}
