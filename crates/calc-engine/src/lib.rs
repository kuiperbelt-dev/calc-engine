//! Calculator engine: expressions with units, currencies and dates, notepad sheets and graph sampling.
//! No UI types; see docs/API.md.

mod analysis;
mod answer;
mod civil;
mod context;
mod convert;
mod error;
mod eval;
mod fexpr;
mod graph;
mod normalize;
mod notepad;
mod numfmt;
mod numread;
mod options;
mod programmer;
mod rates;
mod sums;

pub use analysis::{Feature, FeatureKind, features, free_parameters};
pub use answer::{Answer, Kind};
pub use civil::Date;
pub use context::Context;
pub use convert::{Category, Conversion, Unit, categories, convert, find_unit, parse_conversion};
pub use error::{ErrorKind, EvalError};
pub use eval::evaluate;
pub use graph::{Point, sample};
pub use notepad::{LineKind, LineResult, Notepad};
pub use options::{Angle, Locale, Notation, Options};
pub use programmer::{Base, Word, WordSize, evaluate_int, prefixed, rebase};
pub use rates::{Rates, rate_pair};

/// Runs the README's example with the tests.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
