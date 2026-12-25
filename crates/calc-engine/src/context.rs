//! Everything an evaluation reads besides the expression: options, rates, the date and named values.
//! A `Context` is plain data: clone it, share it between threads, evaluate against it from many threads at once.

use std::collections::BTreeMap;

use crate::answer::Answer;
use crate::civil::Date;
use crate::error::{ErrorKind, EvalError};
use crate::options::Options;
use crate::rates::Rates;

#[derive(Debug, Clone, Default)]
pub struct Context {
    pub(crate) options: Options,
    pub(crate) rates: Option<Rates>,
    pub(crate) today: Option<Date>,
    pub(crate) vars: BTreeMap<String, Answer>,
}

impl Context {
    pub fn new() -> Context {
        Context::default()
    }

    pub fn with_options(options: Options) -> Context {
        Context {
            options,
            ..Context::default()
        }
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// Rates for currency conversion. Without them a currency expression fails with `ErrorKind::NoRates`.
    pub fn set_rates(&mut self, rates: Rates) {
        self.rates = Some(rates);
    }

    pub fn rates(&self) -> Option<&Rates> {
        self.rates.as_ref()
    }

    /// Fixes what `today` means. By default the system clock decides, in the local time zone.
    pub fn set_today(&mut self, year: i32, month: u32, day: u32) -> Result<(), EvalError> {
        match Date::new(year, month, day) {
            Some(d) => {
                self.today = Some(d);
                Ok(())
            }
            None => Err(EvalError::new(ErrorKind::Math, "not a calendar date", None)),
        }
    }

    pub(crate) fn today(&self) -> Date {
        self.today.unwrap_or_else(|| {
            let now = chrono::Local::now().date_naive();
            use chrono::Datelike;
            Date {
                year: now.year(),
                month: now.month(),
                day: now.day(),
            }
        })
    }

    /// Names a value so later expressions can use it. Names are letters, digits and underscores, start with a
    /// letter or underscore, and are case sensitive.
    pub fn set_variable(&mut self, name: &str, value: Answer) -> Result<(), EvalError> {
        if !is_valid_name(name) {
            return Err(EvalError::new(
                ErrorKind::Syntax,
                format!("{name:?} is not a usable name"),
                None,
            ));
        }
        self.vars.insert(name.to_string(), value);
        Ok(())
    }

    /// Evaluates `expr` and names the result.
    pub fn define(&mut self, name: &str, expr: &str) -> Result<Answer, EvalError> {
        if !is_valid_name(name) {
            return Err(EvalError::new(
                ErrorKind::Syntax,
                format!("{name:?} is not a usable name"),
                None,
            ));
        }
        let answer = crate::evaluate(expr, self)?;
        self.vars.insert(name.to_string(), answer.clone());
        Ok(answer)
    }

    pub fn variable(&self, name: &str) -> Option<&Answer> {
        self.vars.get(name)
    }

    pub fn remove_variable(&mut self, name: &str) -> Option<Answer> {
        self.vars.remove(name)
    }

    pub fn variable_names(&self) -> impl Iterator<Item = &str> {
        self.vars.keys().map(String::as_str)
    }
}

pub(crate) fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}
