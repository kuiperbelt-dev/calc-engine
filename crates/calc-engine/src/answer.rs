//! The result of an evaluation and how fend-core's text is read into one.

use crate::civil::Date;
use crate::numfmt::{Decimal, format_decimal, localize};
use crate::options::{Notation, Options};

/// What kind of value an answer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A plain number, including percentages and hex values.
    Number,
    /// A number with a unit: "152.4 cm", "5 USD", "3 weeks".
    Quantity,
    /// A calendar date. `Answer::iso_date` holds it.
    Date,
    /// Anything else: a function, a complex number, a value made of several units.
    Other,
}

/// One result.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub kind: Kind,
    /// The numeric value in `unit`, rounded to the nearest f64. None for dates and `Kind::Other`.
    pub value: Option<f64>,
    /// The exact form when there is one: digits for an integer or terminating decimal ("152.4"),
    /// "1/3" for a fraction. None when the result is irrational or approximate.
    pub exact: Option<String>,
    /// True when the number is a rounded approximation (square roots, pi, repeating decimals).
    pub approximate: bool,
    /// The unit as written by fend: "cm", "km/h", "USD", "%".
    pub unit: Option<String>,
    /// The result as the user should read it: locale separators, notation and digits from the options.
    pub text: String,
    /// ISO date for `Kind::Date` answers.
    pub iso_date: Option<String>,
    /// The date of the exchange rates when a currency conversion used them.
    pub rates_date: Option<String>,
    /// The number at full precision as plain decimal text; empty unless the kind is Number or Quantity.
    pub(crate) number: String,
    /// Text that fend-core reads back as the same value, for variables and line references.
    pub(crate) definition: String,
    /// An exchange rate, written with its own digits instead of an amount's two decimals.
    pub(crate) rate: bool,
}

impl Answer {
    /// The result with a period decimal point and no grouping, in the options' notation and digits.
    /// Scripts and the clipboard use this form.
    pub fn plain_text(&self, options: &Options) -> String {
        match Decimal::parse(&self.number) {
            Some(d) if self.rate => with_unit(rate_text(&d), &self.unit),
            Some(d) if matches!(self.kind, Kind::Number | Kind::Quantity) => {
                let n = number_text(&d, !self.approximate, &self.unit, options);
                with_unit(n, &self.unit)
            }
            _ => self.text.clone(),
        }
    }
}

/// Significant digits of an exchange rate.
const RATE_DIGITS: usize = 5;

fn rate_text(d: &Decimal) -> String {
    d.round_sig(RATE_DIGITS).plain()
}

/// What one of a currency is in `to`.
pub(crate) fn from_rate(rate: f64, to: &str, date: &str, options: &Options) -> Answer {
    let answer = from_fend(&format!("{rate} {to}"), options, Some(date.to_string()));
    let Some(d) = Decimal::parse(&answer.number) else {
        return answer;
    };
    let text = with_unit(localize(&rate_text(&d), &options.locale), &answer.unit);
    Answer {
        text,
        rate: true,
        ..answer
    }
}

/// Codes fend-core reads as currencies: the ECB set plus the symbols this crate maps.
pub(crate) const CURRENCY_CODES: [&str; 33] = [
    "AUD", "BGN", "BRL", "CAD", "CHF", "CNY", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "IDR",
    "ILS", "INR", "ISK", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PHP", "PLN", "RON", "SEK",
    "SGD", "THB", "TRY", "USD", "ZAR", "RUB", "AED",
];

pub(crate) fn is_currency(unit: &Option<String>) -> bool {
    unit.as_deref().is_some_and(|u| CURRENCY_CODES.contains(&u))
}

/// Display text of a number: a currency amount shows two decimals unless it is whole (`6,400`,
/// `2,422.80`), rounded half away from zero. Other numbers follow the options' notation and digits.
fn number_text(d: &Decimal, exact: bool, unit: &Option<String>, options: &Options) -> String {
    if is_currency(unit) && matches!(options.notation, Notation::Auto | Notation::Plain) {
        let r = d.round_places(2);
        let plain = r.plain();
        return match plain.split_once('.') {
            Some((_, frac)) if frac.len() == 1 => format!("{plain}0"),
            _ => plain,
        };
    }
    format_decimal(d, exact, options.notation, options.digits)
}

fn with_unit(number: String, unit: &Option<String>) -> String {
    match unit {
        Some(u) if u == "%" => format!("{number}%"),
        Some(u) => format!("{number} {u}"),
        None => number,
    }
}

/// Splits "152.4 cm" into ("152.4", "cm"); None when the text does not start with a number.
pub(crate) fn split_number(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    let b = t.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b'-') {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
        i += 1;
    }
    if i == digits_start || !b[digits_start].is_ascii_digit() && b[digits_start] != b'.' {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    Some((t[..i].to_string(), t[i..].trim().to_string()))
}

/// True when `unit_text` has a digit that is not an exponent: "6 feet 2 inches" has one, "ft^2" and "s^-1" do not.
fn has_value_digit(unit_text: &str) -> bool {
    let mut after_power = false;
    for c in unit_text.chars() {
        match c {
            '^' => after_power = true,
            '-' if after_power => {}
            c if c.is_ascii_digit() => {
                if !after_power {
                    return true;
                }
            }
            _ => after_power = false,
        }
    }
    false
}

/// "0.0000000000000000612 + i" is `i`: a complex number written by fend with the rounding noise of its
/// polar form. Parts far smaller than the other part are dropped and the rest shown to `digits` figures.
/// None when the text is not `a + bi` or `a - bi`.
fn tidy_complex(body: &str, options: &Options) -> Option<String> {
    let at = body
        .match_indices([' ', '+', '-'])
        .map(|(i, _)| i)
        .find(|&i| i > 0 && (body[i..].starts_with(" + ") || body[i..].starts_with(" - ")))?;
    let re = Decimal::parse(&body[..at])?;
    let neg = body[at..].starts_with(" - ");
    let imag = body[at + 3..].strip_suffix('i')?.trim();
    let im = if imag.is_empty() {
        Decimal::parse("1")?
    } else {
        Decimal::parse(imag)?
    };
    let size = |d: &Decimal| d.plain().parse::<f64>().unwrap_or(0.0).abs();
    let (re_size, im_size) = (size(&re), size(&im));
    let noise = |part: f64, other: f64| part < other * 1e-12;
    let show = |d: &Decimal| {
        localize(
            &format_decimal(d, false, options.notation, options.digits),
            &options.locale,
        )
    };
    let imag_text = |d: &Decimal, negative: bool| {
        let n = if d.digits == "1" && d.point == 1 {
            String::new()
        } else {
            show(d)
        };
        format!("{}{n}i", if negative { "-" } else { "" })
    };
    Some(if noise(re_size, im_size) {
        imag_text(&im, neg)
    } else if noise(im_size, re_size) {
        show(&re)
    } else {
        let sign = if neg { '-' } else { '+' };
        format!("{} {sign} {}", show(&re), imag_text(&im, false))
    })
}

/// Reads fend-core's main result text into an answer.
pub(crate) fn from_fend(raw: &str, options: &Options, rates_date: Option<String>) -> Answer {
    let raw = raw.trim();
    let (approximate, body) = match raw.strip_prefix("approx.") {
        Some(rest) => (true, rest.trim()),
        None => (false, raw),
    };
    let other = |text: &str| Answer {
        kind: Kind::Other,
        value: None,
        exact: None,
        approximate,
        unit: None,
        text: text.to_string(),
        iso_date: None,
        rates_date: rates_date.clone(),
        number: String::new(),
        definition: text.to_string(),
        rate: false,
    };
    if let Some(date) = Date::parse_long(body).filter(|_| body.contains(',')) {
        return Answer {
            kind: Kind::Date,
            iso_date: Some(date.iso()),
            definition: format!("@{}", date.iso()),
            ..other(body)
        };
    }
    for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(digits) = body.strip_prefix(prefix)
            && let Ok(v) = u128::from_str_radix(digits, radix)
        {
            return Answer {
                kind: Kind::Number,
                value: Some(v as f64),
                exact: Some(v.to_string()),
                number: v.to_string(),
                ..other(body)
            };
        }
    }
    let Some((number, rest)) = split_number(body) else {
        return other(body);
    };
    let Some(decimal) = Decimal::parse(&number) else {
        return other(body);
    };
    // "0 + i", "6 feet 2 inches": more than one value.
    if rest.starts_with('+')
        || rest.starts_with('-')
        || rest.starts_with('/')
        || has_value_digit(&rest) && !rest.starts_with('°')
    {
        return match tidy_complex(body, options) {
            Some(text) => other(&text),
            None => other(body),
        };
    }
    let unit = (!rest.is_empty()).then(|| rest.clone());
    let unit_opt = unit.clone();
    let shown = localize(
        &number_text(&decimal, !approximate, &unit_opt, options),
        &options.locale,
    );
    let text = with_unit(shown, &unit);
    Answer {
        kind: if unit.as_deref().is_some_and(|u| u != "%") {
            Kind::Quantity
        } else {
            Kind::Number
        },
        value: number.parse::<f64>().ok(),
        exact: (!approximate).then(|| decimal.plain()),
        approximate,
        unit: unit.clone(),
        text,
        iso_date: None,
        rates_date,
        number: decimal.plain(),
        definition: with_unit(decimal.plain(), &unit),
        rate: false,
    }
}
