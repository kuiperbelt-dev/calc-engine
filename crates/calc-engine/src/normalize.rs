//! Rewrites what a person types into text fend-core reads the way they meant it, and rejects what fend would
//! silently accept (an unclosed parenthesis) or misread.
//!
//! Every stage works on tokens of the text it is given; positions in errors refer to the caller's original text.

use crate::civil::{Date, month_number};
use crate::error::{ErrorKind, EvalError};
use crate::options::Angle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tok {
    Num(String),
    Word(String),
    /// `@2026-12-21`
    DateLit(String),
    Sym(char),
    Space(String),
}

impl Tok {
    pub fn text(&self) -> String {
        match self {
            Tok::Num(s) | Tok::Word(s) | Tok::Space(s) => s.clone(),
            Tok::DateLit(s) => format!("@{s}"),
            Tok::Sym(c) => c.to_string(),
        }
    }

    fn is_space(&self) -> bool {
        matches!(self, Tok::Space(_))
    }

    pub(crate) fn is_word(&self, w: &str) -> bool {
        matches!(self, Tok::Word(s) if s.eq_ignore_ascii_case(w))
    }
}

/// Splits text into tokens. Concatenating `text()` of the result gives the input back.
pub(crate) fn tokenize(input: &str) -> Vec<Tok> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c.is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            out.push(Tok::Space(chars[start..i].iter().collect()));
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            out.push(Tok::Num(chars[start..i].iter().collect()));
        } else if c == '@' && is_iso_at(&chars, i + 1) {
            i += 11;
            out.push(Tok::DateLit(chars[start + 1..i].iter().collect()));
        } else if is_word_char(c) {
            while i < chars.len() && (is_word_char(chars[i]) || chars[i].is_ascii_digit()) {
                i += 1;
            }
            out.push(Tok::Word(chars[start..i].iter().collect()));
        } else {
            out.push(Tok::Sym(c));
            i += 1;
        }
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '°' || c == 'µ'
}

fn is_iso_at(chars: &[char], i: usize) -> bool {
    let s: String = chars.iter().skip(i).take(10).collect();
    s.len() == 10
        && Date::parse_iso(&s).is_some()
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
}

fn join(toks: &[Tok]) -> String {
    toks.iter().map(Tok::text).collect()
}

/// Index of the next token at or after `i` that is not whitespace.
pub(crate) fn next_nonspace(toks: &[Tok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_space() {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(crate) fn prev_nonspace(toks: &[Tok], i: usize) -> Option<usize> {
    (0..i).rev().find(|&j| !toks[j].is_space())
}

/// Rejects text fend would accept wrongly or answer with an unhelpful message. Spans are byte offsets into `input`.
pub(crate) fn validate(input: &str) -> Result<(), EvalError> {
    if input.trim().is_empty() {
        return Err(EvalError::new(
            ErrorKind::NotMath,
            "nothing to calculate",
            None,
        ));
    }
    let toks = tokenize(input);
    let mut offset = 0;
    let mut stack: Vec<usize> = Vec::new();
    let mut last_op: Option<(usize, char)> = None;
    let mut prev_was_op = true;
    for t in &toks {
        let len = t.text().len();
        match t {
            Tok::Sym('(') => {
                stack.push(offset);
                prev_was_op = true;
                last_op = None;
            }
            Tok::Sym(')') => {
                if stack.pop().is_none() {
                    return Err(EvalError::new(
                        ErrorKind::Syntax,
                        "unmatched )",
                        Some(offset..offset + 1),
                    ));
                }
                if let Some((at, c)) = last_op {
                    return Err(EvalError::new(
                        ErrorKind::Syntax,
                        format!("{c} needs a value after it"),
                        Some(at..at + 1),
                    ));
                }
                prev_was_op = false;
            }
            Tok::Sym(c @ ('+' | '*' | '/' | '^' | '-')) => {
                if prev_was_op && !matches!(c, '-' | '+') && last_op.is_some() {
                    return Err(EvalError::new(
                        ErrorKind::Syntax,
                        format!("unexpected {c}"),
                        Some(offset..offset + 1),
                    ));
                }
                prev_was_op = true;
                last_op = Some((offset, *c));
            }
            Tok::Space(_) => {}
            _ => {
                prev_was_op = false;
                last_op = None;
            }
        }
        offset += len;
    }
    if let Some((at, c)) = last_op {
        return Err(EvalError::new(
            ErrorKind::Syntax,
            format!("{c} needs a value after it"),
            Some(at..at + 1),
        ));
    }
    if let Some(&open) = stack.last() {
        return Err(EvalError::new(
            ErrorKind::Syntax,
            "missing )",
            Some(open..open + 1),
        ));
    }
    Ok(())
}

/// `Dec 25` and `25 December`: a month and a day with no year after them. Spans are byte offsets into `input`.
/// Which year was meant is not for the engine to guess.
pub(crate) fn check_dates_have_years(
    input: &str,
    is_name: &dyn Fn(&str) -> bool,
) -> Result<(), EvalError> {
    let toks = tokenize(input);
    let mut offsets = Vec::with_capacity(toks.len());
    let mut o = 0;
    for t in &toks {
        offsets.push(o);
        o += t.text().len();
    }
    let day =
        |t: &Tok| matches!(t, Tok::Num(n) if n.parse::<u32>().is_ok_and(|d| (1..=31).contains(&d)));
    let year_after = |i: usize| {
        let comma = next_nonspace(&toks, i + 1).filter(|&c| toks[c] == Tok::Sym(','));
        next_nonspace(&toks, comma.unwrap_or(i) + 1).is_some_and(
            |j| matches!(&toks[j], Tok::Num(y) if y.parse::<u32>().is_ok_and(|y| y >= 1000)),
        )
    };
    for (i, t) in toks.iter().enumerate() {
        let Tok::Word(w) = t else { continue };
        if month_number(w).is_none() || is_name(w) {
            continue;
        }
        let day_at = next_nonspace(&toks, i + 1)
            .filter(|&j| day(&toks[j]))
            .or_else(|| prev_nonspace(&toks, i).filter(|&j| day(&toks[j])));
        let Some(d) = day_at else { continue };
        let (first, last) = (i.min(d), i.max(d));
        if !year_after(last) {
            let end = offsets[last] + toks[last].text().len();
            return Err(EvalError::new(
                ErrorKind::Syntax,
                "a date needs a year, for example Dec 25 2026",
                Some(offsets[first]..end),
            ));
        }
    }
    Ok(())
}

const CURRENCY_SYMBOLS: [(char, &str); 4] =
    [('$', "USD"), ('€', "EUR"), ('£', "GBP"), ('¥', "JPY")];
const CODES: [&str; 12] = [
    "USD", "EUR", "GBP", "JPY", "CAD", "AUD", "CHF", "CNY", "INR", "DKK", "SEK", "NOK",
];
const CURRENCY_WORDS: [(&str, &str); 6] = [
    ("yen", "JPY"),
    ("krone", "DKK"),
    ("kroner", "DKK"),
    ("kronen", "DKK"),
    ("rupee", "INR"),
    ("rupees", "INR"),
];

/// "$20" becomes "20 USD"; "300 krone" becomes "300 DKK".
fn currency(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Sym(c)
                if CURRENCY_SYMBOLS.iter().any(|(s, _)| s == c)
                    && matches!(toks.get(i + 1), Some(Tok::Num(_))) =>
            {
                let code = CURRENCY_SYMBOLS.iter().find(|(s, _)| s == c).unwrap().1;
                let mut amount = String::new();
                let mut j = i + 1;
                // "$1,200.50": digits joined across thousands commas.
                loop {
                    match toks.get(j) {
                        Some(Tok::Num(n)) => amount.push_str(n),
                        Some(Tok::Sym(',')) if matches!(toks.get(j + 1), Some(Tok::Num(n)) if n.split('.').next().is_some_and(|g| g.len() == 3)) =>
                            {}
                        _ => break,
                    }
                    j += 1;
                }
                out.push(Tok::Num(amount));
                out.push(Tok::Space(" ".into()));
                out.push(Tok::Word(code.into()));
                i = j;
            }
            Tok::Word(w)
                if CODES.contains(&w.as_str())
                    && prev_nonspace(&toks, i)
                        .is_none_or(|p| matches!(toks[p], Tok::Sym(c) if c != ')'))
                    && let Some(n) = next_nonspace(&toks, i + 1)
                    && let Tok::Num(num) = &toks[n] =>
            {
                // "USD 5" is "5 USD".
                out.push(Tok::Num(num.clone()));
                out.push(Tok::Space(" ".into()));
                out.push(Tok::Word(w.clone()));
                i = n + 1;
            }
            Tok::Word(w) => {
                let lower = w.to_lowercase();
                match CURRENCY_WORDS.iter().find(|(name, _)| *name == lower) {
                    Some((_, code)) => out.push(Tok::Word((*code).into())),
                    None => out.push(toks[i].clone()),
                }
                i += 1;
            }
            t => {
                out.push(t.clone());
                i += 1;
            }
        }
    }
    out
}

/// The comma in "Dec 25, 2026" and "25 December, 2026": dropped, so both read as the date without it.
fn drop_date_commas(toks: Vec<Tok>) -> Vec<Tok> {
    let year_follows = |k: usize| {
        next_nonspace(&toks, k + 1).is_some_and(|j| matches!(&toks[j], Tok::Num(y) if y.len() == 4))
    };
    let mut out = Vec::with_capacity(toks.len());
    for (k, t) in toks.iter().enumerate() {
        let after_month_and_day = *t == Tok::Sym(',')
            && year_follows(k)
            && prev_nonspace(&toks, k).is_some_and(|p| match &toks[p] {
                Tok::Num(_) => prev_nonspace(&toks, p)
                    .is_some_and(|m| matches!(&toks[m], Tok::Word(w) if month_number(w).is_some())),
                Tok::Word(w) => month_number(w).is_some(),
                _ => false,
            });
        if !after_month_and_day {
            out.push(t.clone());
        }
    }
    out
}

/// today, tomorrow, yesterday, ISO dates and "Jan 12 2027" or "12 January 2027" become `@YYYY-MM-DD`.
fn dates(toks: Vec<Tok>, today: Date, is_name: &dyn Fn(&str) -> bool) -> Vec<Tok> {
    let toks = drop_date_commas(toks);
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i] {
            let lower = w.to_ascii_lowercase();
            let offset = match lower.as_str() {
                "today" => Some(0),
                "tomorrow" => Some(1),
                "yesterday" => Some(-1),
                _ => None,
            };
            if let (Some(n), false) = (offset, is_name(w)) {
                out.push(Tok::DateLit(today.add_days(n).iso()));
                i += 1;
                continue;
            }
            // "Jan 12 2027"
            if let (
                Some(m),
                Some(Tok::Space(_)),
                Some(Tok::Num(d)),
                Some(Tok::Space(_)),
                Some(Tok::Num(y)),
            ) = (
                month_number(w),
                toks.get(i + 1),
                toks.get(i + 2),
                toks.get(i + 3),
                toks.get(i + 4),
            ) && let (Ok(d), Ok(y)) = (d.parse::<u32>(), y.parse::<i32>())
                && y >= 1000
                && let Some(date) = Date::new(y, m, d)
            {
                out.push(Tok::DateLit(date.iso()));
                i += 5;
                continue;
            }
        }
        // "12 January 2027"
        if let (
            Tok::Num(d),
            Some(Tok::Space(_)),
            Some(Tok::Word(mw)),
            Some(Tok::Space(_)),
            Some(Tok::Num(y)),
        ) = (
            &toks[i],
            toks.get(i + 1),
            toks.get(i + 2),
            toks.get(i + 3),
            toks.get(i + 4),
        ) && let (Some(m), Ok(d), Ok(y)) = (month_number(mw), d.parse::<u32>(), y.parse::<i32>())
            && y >= 1000
            && let Some(date) = Date::new(y, m, d)
        {
            out.push(Tok::DateLit(date.iso()));
            i += 5;
            continue;
        }
        // 2026-12-21, written with two-digit month and day and no spaces.
        if let (
            Tok::Num(y),
            Some(Tok::Sym('-')),
            Some(Tok::Num(m)),
            Some(Tok::Sym('-')),
            Some(Tok::Num(d)),
        ) = (
            &toks[i],
            toks.get(i + 1),
            toks.get(i + 2),
            toks.get(i + 3),
            toks.get(i + 4),
        ) && y.len() == 4
            && m.len() == 2
            && d.len() == 2
            && let Some(date) = Date::parse_iso(&format!("{y}-{m}-{d}"))
        {
            out.push(Tok::DateLit(date.iso()));
            i += 5;
            continue;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// "Friday, December 25, 2026" is the date: the weekday before a date is dropped. A wrong one is dropped too,
/// and a date answer shows the right one.
fn weekdays(toks: Vec<Tok>, is_name: &dyn Fn(&str) -> bool) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i]
            && is_weekday(w)
            && !is_name(w)
            && let Some(mut j) = next_nonspace(&toks, i + 1)
        {
            if toks[j] == Tok::Sym(',') {
                j = next_nonspace(&toks, j + 1).unwrap_or(j);
            }
            if matches!(toks[j], Tok::DateLit(_)) {
                i = j;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// An English weekday, in full or by its first three letters, any case.
fn is_weekday(word: &str) -> bool {
    const DAYS: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    let lower = word.to_ascii_lowercase();
    DAYS.iter()
        .any(|d| *d == lower || (lower.len() == 3 && d.starts_with(&lower)))
}

/// Whole calendar months from `a` to `b`, negative when `b` is earlier.
fn months_between(a: Date, b: Date) -> i64 {
    if b.to_days() < a.to_days() {
        return -months_between(b, a);
    }
    let mut n = i64::from(b.year - a.year) * 12 + i64::from(b.month) - i64::from(a.month);
    if a.add_months(n).to_days() > b.to_days() {
        n -= 1;
    }
    n
}

/// "days until Dec 25 2027", "months since Jan 1 2026" and "weeks between A and B" become the count: to or from
/// today, or from the earlier date to the later. Months and years are whole calendar ones.
fn counted_between_dates(toks: Vec<Tok>, today: Date) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Some((count, next)) = count_at(&toks, i, today) {
            out.extend(tokenize(&count));
            i = next;
            continue;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// The count that starts at token `i`, and where the text after it begins.
fn count_at(toks: &[Tok], i: usize, today: Date) -> Option<(String, usize)> {
    let word = |j: usize| match &toks[j] {
        Tok::Word(w) => w.to_ascii_lowercase(),
        _ => String::new(),
    };
    let date = |j: usize| match &toks[j] {
        Tok::DateLit(d) => Date::parse_iso(d),
        _ => None,
    };
    let unit = word(i);
    let unit = unit.strip_suffix('s').unwrap_or(&unit);
    if !matches!(unit, "day" | "week" | "month" | "year") {
        return None;
    }
    let j = next_nonspace(toks, i + 1)?;
    let k = next_nonspace(toks, j + 1)?;
    let first = date(k)?;
    let (from, to, last) = match word(j).as_str() {
        "until" | "till" => (today, first, k),
        "since" => (first, today, k),
        "between" => {
            let and = next_nonspace(toks, k + 1)?;
            let l = next_nonspace(toks, and + 1)?;
            if !matches!(word(and).as_str(), "and" | "to") {
                return None;
            }
            let second = date(l)?;
            (first.min(second), first.max(second), l)
        }
        _ => return None,
    };
    let days = to.to_days() - from.to_days();
    let count = match unit {
        "day" => format!("{days} days"),
        "week" => format!("({days} days to weeks)"),
        "month" => format!("{} months", months_between(from, to)),
        _ => format!("{} years", months_between(from, to) / 12),
    };
    Some((count, last + 1))
}

/// `@d + 3 weeks` and `@d - 2 months` become the date they land on; `@a - @b` becomes a number of days.
fn date_math(toks: Vec<Tok>) -> Vec<Tok> {
    let mut toks = toks;
    for _ in 0..8 {
        let (next, changed) = date_math_pass(&toks);
        toks = next;
        if !changed {
            break;
        }
    }
    toks
}

fn date_math_pass(toks: &[Tok]) -> (Vec<Tok>, bool) {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut changed = false;
    let mut i = 0;
    while i < toks.len() {
        if let Tok::DateLit(d) = &toks[i] {
            let date = Date::parse_iso(d).unwrap();
            let op = next_nonspace(toks, i + 1).filter(|&j| matches!(toks[j], Tok::Sym('+' | '-')));
            let rhs = op.and_then(|j| next_nonspace(toks, j + 1).map(|k| (j, k)));
            if let Some((j, k)) = rhs {
                let sign = if toks[j] == Tok::Sym('-') { -1 } else { 1 };
                if let (Tok::DateLit(d2), -1) = (&toks[k], sign) {
                    let days = date.to_days() - Date::parse_iso(d2).unwrap().to_days();
                    out.extend([
                        Tok::Num(days.to_string()),
                        Tok::Space(" ".into()),
                        Tok::Word("days".into()),
                    ]);
                    i = k + 1;
                    changed = true;
                    continue;
                }
                if let Tok::Num(n) = &toks[k] {
                    let unit = next_nonspace(toks, k + 1).and_then(|u| match &toks[u] {
                        Tok::Word(w) => Some((u, w.to_ascii_lowercase())),
                        _ => None,
                    });
                    if let (Ok(n), Some((u, unit))) = (n.parse::<i64>(), unit) {
                        let moved = match unit.as_str() {
                            "week" | "weeks" => Some(date.add_days(sign * 7 * n)),
                            "month" | "months" => Some(date.add_months(sign * n)),
                            "year" | "years" => Some(date.add_months(sign * 12 * n)),
                            _ => None,
                        };
                        if let Some(m) = moved {
                            out.push(Tok::DateLit(m.iso()));
                            i = u + 1;
                            changed = true;
                            continue;
                        }
                    }
                }
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    (out, changed)
}

/// "5 ft in cm" stays a conversion; "2 ft + 3 in" and "12 in to ft" read `in` as inch.
fn inch(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = toks.clone();
    for i in 0..toks.len() {
        if !toks[i].is_word("in") {
            continue;
        }
        let after_value =
            prev_nonspace(&toks, i).is_some_and(|p| matches!(toks[p], Tok::Num(_) | Tok::Word(_)));
        let ends = match next_nonspace(&toks, i + 1) {
            None => true,
            Some(n) => {
                matches!(toks[n], Tok::Sym('+' | '-' | '*' | '/' | ')' | '^'))
                    || toks[n].is_word("to")
                    || toks[n].is_word("as")
            }
        };
        if after_value && ends {
            out[i] = Tok::Word("inch".into());
        }
    }
    out
}

/// `kgs` and `cms` as people write them after a number or `to`: fend knows neither, and reads `KGS` as a currency.
fn plural_units(toks: Vec<Tok>, is_name: &dyn Fn(&str) -> bool) -> Vec<Tok> {
    let mut out = toks.clone();
    for (i, t) in toks.iter().enumerate() {
        let Tok::Word(w) = t else { continue };
        let unit = match w.as_str() {
            "kgs" => "kg",
            "cms" => "cm",
            _ => continue,
        };
        let placed = prev_nonspace(&toks, i).is_some_and(|p| {
            matches!(toks[p], Tok::Num(_))
                || toks[p].is_word("to")
                || toks[p].is_word("in")
                || toks[p].is_word("as")
        });
        if placed && !is_name(w) {
            out[i] = Tok::Word(unit.into());
        }
    }
    out
}

fn temperature_names(toks: Vec<Tok>) -> Vec<Tok> {
    toks.into_iter()
        .map(|t| match &t {
            Tok::Word(w) if w == "degC" || w == "degc" => Tok::Word("celsius".into()),
            Tok::Word(w) if w == "degF" || w == "degf" => Tok::Word("fahrenheit".into()),
            _ => t,
        })
        .collect()
}

/// Words that may follow a number without being its unit.
const NOT_UNITS: [&str; 25] = [
    "to",
    "as",
    "in",
    "of",
    "off",
    "mod",
    "and",
    "or",
    "xor",
    "not",
    "nCr",
    "nPr",
    "choose",
    "permute",
    "combination",
    "permutation",
    "pi",
    "tau",
    "e",
    "i",
    "phi",
    "at",
    "per",
    "on",
    "x",
];

/// `60 km / 2 hours` is 30 km/h: the unit after the divisor belongs to it. fend multiplies it back in ("30 km
/// hours"). Only a quantity is divided this way: `1/2 cup` is half a cup.
fn divided_by_a_quantity(toks: Vec<Tok>, is_name: &dyn Fn(&str) -> bool) -> Vec<Tok> {
    let is_unit = |t: &Tok| {
        matches!(t, Tok::Word(w) if !NOT_UNITS.contains(&w.as_str())
            && !FUNCTIONS.contains(&w.as_str())
            && !is_name(w))
    };
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    // For each open parenthesis: whether the term being read has a unit so far.
    let mut has_unit = vec![false];
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Sym('(') => has_unit.push(false),
            Tok::Sym(')') if has_unit.len() > 1 => {
                let inner = has_unit.pop() == Some(true);
                if let (true, Some(outer)) = (inner, has_unit.last_mut()) {
                    *outer = true;
                }
            }
            Tok::Sym('+' | '-' | ',') => *has_unit.last_mut().unwrap() = false,
            t if t.is_word("to") => *has_unit.last_mut().unwrap() = false,
            Tok::Sym('/') if has_unit.last() == Some(&true) => {
                if let Some(n) = next_nonspace(&toks, i + 1)
                    && let Some(end) = quantity_end(&toks, n, &is_unit)
                {
                    out.extend([Tok::Sym('/'), Tok::Space(" ".into()), Tok::Sym('(')]);
                    out.extend(toks[n..end].iter().cloned());
                    out.push(Tok::Sym(')'));
                    i = end;
                    continue;
                }
            }
            t if is_unit(t) => *has_unit.last_mut().unwrap() = true,
            _ => {}
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// Where the quantity that starts with the number at `n` ends: `2 hours`, `1 hour 30 min`, `2 s^2`.
fn quantity_end(toks: &[Tok], n: usize, is_unit: &dyn Fn(&Tok) -> bool) -> Option<usize> {
    let mut end = None;
    let mut at = n;
    while let Some(Tok::Num(_)) = toks.get(at)
        && let Some(mut u) = next_nonspace(toks, at + 1)
        && is_unit(&toks[u])
    {
        while let Some(next) = next_nonspace(toks, u + 1)
            && is_unit(&toks[next])
        {
            u = next;
        }
        let mut stop = u + 1;
        if let Some(p) = next_nonspace(toks, stop)
            && toks[p] == Tok::Sym('^')
            && let Some(mut e) = next_nonspace(toks, p + 1)
        {
            if toks[e] == Tok::Sym('-')
                && let Some(after) = next_nonspace(toks, e + 1)
            {
                e = after;
            }
            if matches!(toks[e], Tok::Num(_)) {
                stop = e + 1;
            }
        }
        end = Some(stop);
        match next_nonspace(toks, stop) {
            Some(next) => at = next,
            None => break,
        }
    }
    end
}

/// `X + 15%` means X * 1.15, as on a receipt; fend reads it as X + 0.15. The rule applies inside each
/// parenthesis group: `(100 + 10%) * 2` is 220. A left side that is itself a percentage (`50% + 50%`)
/// is added as it is.
fn percent_of_left(toks: Vec<Tok>) -> Vec<Tok> {
    let mut toks = toks;
    for _ in 0..32 {
        let mut groups: Vec<usize> = vec![0];
        let mut hit = None;
        for (i, t) in toks.iter().enumerate() {
            match t {
                Tok::Sym('(') => groups.push(i + 1),
                Tok::Sym(')') if groups.len() > 1 => {
                    groups.pop();
                }
                Tok::Sym('%') => {
                    let Some(n) = prev_nonspace(&toks, i) else {
                        continue;
                    };
                    let Tok::Num(_) = toks[n] else { continue };
                    let Some(op) = prev_nonspace(&toks, n) else {
                        continue;
                    };
                    let start = *groups.last().unwrap();
                    if !matches!(toks[op], Tok::Sym('+' | '-'))
                        || prev_nonspace(&toks, op).is_none_or(|l| l < start)
                    {
                        continue;
                    }
                    if prev_nonspace(&toks, op).is_some_and(|l| toks[l] == Tok::Sym('%')) {
                        continue;
                    }
                    let follows = match next_nonspace(&toks, i + 1) {
                        None => true,
                        Some(j) => matches!(toks[j], Tok::Sym('+' | '-' | ')')),
                    };
                    if follows {
                        hit = Some((start, op, n, i));
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some((start, op, n, pct)) = hit else {
            break;
        };
        let (Tok::Sym(sign), Tok::Num(num)) = (&toks[op], &toks[n]) else {
            break;
        };
        let rewritten = format!(
            "{}({}) * (1 {sign} {num}/100){}",
            join(&toks[..start]),
            join(&toks[start..op]).trim(),
            join(&toks[pct + 1..])
        );
        toks = tokenize(&rewritten);
    }
    toks
}

/// "50 as a % of 200" is 25%.
fn as_percent_of(toks: Vec<Tok>) -> Vec<Tok> {
    let words: Vec<(usize, &Tok)> = toks
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.is_space())
        .collect();
    for w in 0..words.len() {
        if !words[w].1.is_word("as") {
            continue;
        }
        let mut k = w + 1;
        if words.get(k).is_some_and(|(_, t)| t.is_word("a")) {
            k += 1;
        }
        if words.get(k).is_some_and(|(_, t)| **t == Tok::Sym('%'))
            && words.get(k + 1).is_some_and(|(_, t)| t.is_word("of"))
        {
            let left = join(&toks[..words[w].0]);
            let right = join(&toks[words[k + 1].0 + 1..]);
            if !left.trim().is_empty() && !right.trim().is_empty() {
                return tokenize(&format!("({}) / ({}) to %", left.trim(), right.trim()));
            }
        }
    }
    toks
}

/// Functions fend-core applies to the argument that follows them.
const FUNCTIONS: [&str; 34] = [
    "sqrt",
    "cbrt",
    "real",
    "re",
    "imag",
    "im",
    "conjugate",
    "arg",
    "abs",
    "floor",
    "ceil",
    "round",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "sinh",
    "cosh",
    "tanh",
    "asinh",
    "acosh",
    "atanh",
    "cis",
    "ln",
    "log2",
    "log",
    "log10",
    "exp",
    "fib",
    "fibonacci",
    "Re",
    "Im",
];

/// Index of the `)` that closes the `(` at `open`.
fn matching_close(toks: &[Tok], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (j, t) in toks.iter().enumerate().skip(open) {
        match t {
            Tok::Sym('(') => depth += 1,
            Tok::Sym(')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
    }
    None
}

/// `sin(x)^2` is `(sin(x))^2`. Fend reads the power as part of the call's argument, `sin(x^2)`.
fn powered_calls(toks: &[Tok]) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i]
            && FUNCTIONS.contains(&w.as_str())
            && let Some(open) = next_nonspace(toks, i + 1)
            && toks[open] == Tok::Sym('(')
            && let Some(close) = matching_close(toks, open)
        {
            let mut call = toks[i..=open].to_vec();
            call.extend(powered_calls(&toks[open + 1..close]));
            call.push(Tok::Sym(')'));
            let powered = next_nonspace(toks, close + 1).is_some_and(|n| toks[n] == Tok::Sym('^'));
            if powered {
                out.push(Tok::Sym('('));
                out.extend(call);
                out.push(Tok::Sym(')'));
            } else {
                out.extend(call);
            }
            i = close + 1;
            continue;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

const TRIG: [&str; 3] = ["sin", "cos", "tan"];
const INVERSE_TRIG: [&str; 3] = ["asin", "acos", "atan"];

const ANGLE_UNITS: [&str; 18] = [
    "°",
    "deg",
    "degs",
    "degree",
    "degrees",
    "rad",
    "rads",
    "radian",
    "radians",
    "grad",
    "grads",
    "gradian",
    "gradians",
    "turn",
    "turns",
    "arcmin",
    "arcminute",
    "arcminutes",
];

fn is_angle_unit(t: &Tok) -> bool {
    matches!(t, Tok::Word(w) if ANGLE_UNITS.contains(&w.to_lowercase().as_str()))
}

/// The argument of a trig call written as a call (`sin(30)`, `sin^-1(0.5)`) or as a number (`sin 30`,
/// `sin 30 degrees`): the argument tokens and the index after them.
fn trig_argument(toks: &[Tok], from: usize) -> Option<(Vec<Tok>, usize)> {
    let k = next_nonspace(toks, from)?;
    match &toks[k] {
        Tok::Sym('(') => {
            let close = matching_close(toks, k)?;
            Some((toks[k + 1..close].to_vec(), close + 1))
        }
        Tok::Num(_) => {
            let mut end = k + 1;
            let mut arg = vec![toks[k].clone()];
            // `sin 30^2` is sin(30^2), as in fend.
            while let Some(c) = next_nonspace(toks, end)
                && toks[c] == Tok::Sym('^')
            {
                let mut n = c + 1;
                let mut part = vec![Tok::Sym('^')];
                if toks.get(n) == Some(&Tok::Sym('-')) {
                    part.push(Tok::Sym('-'));
                    n += 1;
                }
                let Some(Tok::Num(_)) = toks.get(n) else {
                    break;
                };
                part.push(toks[n].clone());
                arg.extend(part);
                end = n + 1;
            }
            if let Some(u) = next_nonspace(toks, end)
                && is_angle_unit(&toks[u])
            {
                arg.push(Tok::Space(" ".into()));
                arg.push(toks[u].clone());
                end = u + 1;
            }
            Some((arg, end))
        }
        _ => None,
    }
}

/// `^-1` after a function name: the index after it.
fn inverse_marker(toks: &[Tok], from: usize) -> Option<usize> {
    let c = next_nonspace(toks, from)?;
    if toks[c] != Tok::Sym('^') {
        return None;
    }
    let mut n = next_nonspace(toks, c + 1)?;
    if toks[n] == Tok::Sym('-') {
        n = next_nonspace(toks, n + 1)?;
    } else {
        return None;
    }
    matches!(&toks[n], Tok::Num(one) if one == "1").then_some(n + 1)
}

/// Angle handling. With `unit` set (degree or gradian mode) a plain-number argument is read in that unit and
/// inverse functions answer in it; an argument that already carries an angle unit is left alone. Without a
/// unit only `sin 30 degrees`, which fend reads as `sin(30) degrees`, is put in parentheses.
fn angles(toks: &[Tok], unit: Option<&str>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i] {
            let lower = w.to_ascii_lowercase();
            let is_trig = TRIG.contains(&lower.as_str());
            let is_inv = INVERSE_TRIG.contains(&lower.as_str());
            if is_trig || is_inv {
                let marker = if is_trig {
                    inverse_marker(toks, i + 1)
                } else {
                    None
                };
                let inverse = is_inv || marker.is_some();
                let name = if marker.is_some() {
                    format!("a{lower}")
                } else {
                    w.clone()
                };
                if let Some((arg, end)) = trig_argument(toks, marker.unwrap_or(i + 1)) {
                    let arg = match unit {
                        Some(_) => angles(&arg, unit),
                        None => arg,
                    };
                    let has_unit = arg.iter().any(is_angle_unit);
                    let numeric_form = !matches!(
                        toks[next_nonspace(toks, marker.unwrap_or(i + 1)).unwrap()],
                        Tok::Sym('(')
                    );
                    match unit {
                        Some(u) => {
                            let mut call = vec![Tok::Word(name), Tok::Sym('(')];
                            if inverse || has_unit {
                                call.extend(arg);
                            } else {
                                call.push(Tok::Sym('('));
                                call.extend(arg);
                                call.extend([
                                    Tok::Sym(')'),
                                    Tok::Space(" ".into()),
                                    Tok::Word(u.into()),
                                ]);
                            }
                            call.push(Tok::Sym(')'));
                            if inverse {
                                out.push(Tok::Sym('('));
                                out.extend(call);
                                out.extend([
                                    Tok::Space(" ".into()),
                                    Tok::Word("to".into()),
                                    Tok::Space(" ".into()),
                                    Tok::Word(u.into()),
                                    Tok::Sym(')'),
                                ]);
                            } else {
                                out.extend(call);
                            }
                            i = end;
                            continue;
                        }
                        None if numeric_form && has_unit && !inverse => {
                            out.extend([Tok::Word(name), Tok::Sym('(')]);
                            out.extend(arg);
                            out.push(Tok::Sym(')'));
                            i = end;
                            continue;
                        }
                        None => {}
                    }
                }
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// Typographic operators become ASCII ones, one character for one character.
pub(crate) fn clean(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '\u{2212}' | '\u{2013}' => '-',
            '×' | '·' => '*',
            '÷' => '/',
            c => c,
        })
        .collect()
}

/// Maps a byte span in `clean(orig)` back to `orig`.
pub(crate) fn remap_span(
    orig: &str,
    cleaned: &str,
    span: std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    let to_orig = |b: usize| {
        let chars = cleaned[..b.min(cleaned.len())].chars().count();
        orig.char_indices()
            .nth(chars)
            .map(|(i, _)| i)
            .unwrap_or(orig.len())
    };
    to_orig(span.start)..to_orig(span.end)
}

/// "at" multiplies and "per" divides ("64 hours at $48 per hour"); "sq ft" is "ft^2";
/// "half of X" is "(1/2) * X"; "N% off X" is "X * (1 - N/100)".
fn words(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Word(w)
                if w.eq_ignore_ascii_case("at")
                    && prev_nonspace(&toks, i).is_some()
                    && next_nonspace(&toks, i + 1).is_some() =>
            {
                out.push(Tok::Sym('*'));
            }
            Tok::Word(w)
                if w.eq_ignore_ascii_case("per")
                    && prev_nonspace(&toks, i).is_some()
                    && next_nonspace(&toks, i + 1).is_some() =>
            {
                out.push(Tok::Sym('/'));
            }
            Tok::Word(w)
                if w.eq_ignore_ascii_case("sq")
                    && let Some(n) = next_nonspace(&toks, i + 1)
                    && let Tok::Word(u) = &toks[n] =>
            {
                out.extend([Tok::Word(u.clone()), Tok::Sym('^'), Tok::Num("2".into())]);
                i = n + 1;
                continue;
            }
            Tok::Word(w)
                if let Some(frac) = match w.to_ascii_lowercase().as_str() {
                    "half" => Some("(1/2)"),
                    "third" => Some("(1/3)"),
                    "quarter" => Some("(1/4)"),
                    _ => None,
                } && let Some(n) = next_nonspace(&toks, i + 1)
                    && toks[n].is_word("of") =>
            {
                out.push(Tok::Word(frac.into()));
                out.push(Tok::Space(" ".into()));
                out.push(Tok::Sym('*'));
                i = n + 1;
                continue;
            }
            _ => out.push(toks[i].clone()),
        }
        i += 1;
    }
    // "15% off X"
    let text = join(&out);
    let t = tokenize(&text);
    for k in 0..t.len() {
        if let Tok::Num(n) = &t[k]
            && let Some(p) = next_nonspace(&t, k + 1)
            && t[p] == Tok::Sym('%')
            && let Some(o) = next_nonspace(&t, p + 1)
            && t[o].is_word("off")
            && prev_nonspace(&t, k).is_none()
        {
            let rest = join(&t[o + 1..]);
            return tokenize(&format!("({}) * (1 - {n}/100)", rest.trim()));
        }
    }
    t
}

/// The letter x between two quantities is a multiplication sign: `5% x 1000`, `3x4`, `5 ft x 3 ft`. An x that
/// is a name (a variable, or the variable of a graph) stays one.
fn letter_x(toks: Vec<Tok>, is_name: &dyn Fn(&str) -> bool) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        if let Tok::Word(w) = t
            && let Some(rest) = w.strip_prefix(['x', 'X'])
            && !is_name(w)
            && !is_name("x")
            && !(i > 0 && toks[i - 1] == Tok::Num("0".into())) // a hex number such as 0x10
            && prev_nonspace(&toks, i).is_some_and(|p| {
                matches!(toks[p], Tok::Num(_) | Tok::Word(_) | Tok::Sym('%' | ')'))
            })
        {
            let next = next_nonspace(&toks, i + 1).map(|n| &toks[n]);
            let sign = rest.is_empty()
                && matches!(
                    next,
                    Some(Tok::Num(_) | Tok::Sym('(' | '$' | '€' | '£' | '¥'))
                );
            if sign {
                out.push(Tok::Sym('*'));
                continue;
            }
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                out.extend([Tok::Sym('*'), Tok::Num(rest.into())]);
                continue;
            }
        }
        out.push(t.clone());
    }
    tokenize(&join(&out))
}

/// Everything above, in order.
pub(crate) fn normalize(
    input: &str,
    today: Date,
    angle: Angle,
    is_name: &dyn Fn(&str) -> bool,
) -> String {
    let toks = letter_x(tokenize(&clean(input)), is_name);
    let toks = words(toks);
    let toks = plural_units(toks, is_name);
    let toks = powered_calls(&toks);
    let toks = currency(toks);
    let toks = dates(toks, today, is_name);
    let toks = weekdays(toks, is_name);
    let toks = counted_between_dates(toks, today);
    let toks = date_math(toks);
    let toks = inch(toks);
    let toks = temperature_names(toks);
    let toks = divided_by_a_quantity(toks, is_name);
    let toks = percent_of_left(toks);
    let toks = as_percent_of(toks);
    let unit = match angle {
        Angle::Degrees => Some("degrees"),
        Angle::Gradians => Some("gradians"),
        Angle::Radians => None,
    };
    join(&angles(&toks, unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = Date {
        year: 2026,
        month: 12,
        day: 21,
    };

    fn n(s: &str) -> String {
        normalize(s, TODAY, Angle::Radians, &|_| false)
    }

    #[test]
    fn tokenizing_loses_nothing() {
        for s in [
            "$1,200.50 + 3e-5 * (x_1)",
            "12 in to ft",
            "@2026-12-21 - 3 weeks",
            "a  b\t°C µm",
        ] {
            assert_eq!(join(&tokenize(s)), s);
        }
    }

    #[test]
    fn unbalanced_and_dangling_input_is_rejected_with_positions() {
        let e = validate("(2+3").unwrap_err();
        assert_eq!((e.kind, e.span), (ErrorKind::Syntax, Some(0..1)));
        let e = validate("2 + 3)").unwrap_err();
        assert_eq!(e.span, Some(5..6));
        let e = validate("12 *").unwrap_err();
        assert_eq!(e.span, Some(3..4));
        let e = validate("(1 + ) * 2").unwrap_err();
        assert_eq!(e.span, Some(3..4));
        let e = validate("2 * * 3").unwrap_err();
        assert_eq!(e.span, Some(4..5));
        assert_eq!(validate("   ").unwrap_err().kind, ErrorKind::NotMath);
        assert!(validate("-(2+3) * -4").is_ok());
        assert!(validate("2 ^ -1").is_ok());
    }

    #[test]
    fn currency_symbols_become_codes() {
        assert_eq!(n("$20 to EUR"), "20 USD to EUR");
        assert_eq!(n("€1,200.50"), "1200.50 EUR");
        assert_eq!(n("300 krone in euros"), "300 DKK in euros");
        assert_eq!(n("$ + 1"), "$ + 1");
        assert_eq!(n("USD 5"), "5 USD");
        assert_eq!(n("2 * USD 5"), "2 * 5 USD");
        assert_eq!(n("5 USD"), "5 USD");
    }

    #[test]
    fn date_words_and_literals() {
        assert_eq!(n("today"), "@2026-12-21");
        assert_eq!(n("tomorrow + 2 days"), "@2026-12-22 + 2 days");
        assert_eq!(n("2026-12-21"), "@2026-12-21");
        assert_eq!(n("2026 - 12 - 21"), "2026 - 12 - 21");
        assert_eq!(n("Jan 12 2027"), "@2027-01-12");
        assert_eq!(n("12 January 2027"), "@2027-01-12");
        assert_eq!(
            normalize("today", TODAY, Angle::Radians, &|w| w == "today"),
            "today"
        );
    }

    #[test]
    fn date_arithmetic_is_done_by_calendar() {
        assert_eq!(n("2026-12-21 + 3 weeks"), "@2027-01-11");
        assert_eq!(n("today + 3 weeks"), "@2027-01-11");
        assert_eq!(n("2027-01-31 + 1 month"), "@2027-02-28");
        assert_eq!(n("2026-12-21 - 2 years"), "@2024-12-21");
        assert_eq!(n("2026-12-21 + 3 weeks + 2 days"), "@2027-01-11 + 2 days");
        assert_eq!(n("2027-01-01 - 2026-12-25"), "7 days");
        assert_eq!(n("2026-12-21 + 1 day"), "@2026-12-21 + 1 day");
    }

    #[test]
    fn in_is_inch_only_where_a_conversion_cannot_follow() {
        assert_eq!(n("2 ft + 3 in"), "2 ft + 3 inch");
        assert_eq!(n("12 in to ft"), "12 inch to ft");
        assert_eq!(n("5 ft in cm"), "5 ft in cm");
        assert_eq!(n("5 in"), "5 inch");
    }

    #[test]
    fn percent_adds_to_the_left_side() {
        assert_eq!(n("80 + 15%"), "(80) * (1 + 15/100)");
        assert_eq!(n("200 - 10%"), "(200) * (1 - 10/100)");
        assert_eq!(n("20% of 80"), "20% of 80");
        assert_eq!(n("2 * 3 + 10%"), "(2 * 3) * (1 + 10/100)");
        assert_eq!(n("100 + 10% + 5%"), "((100) * (1 + 10/100)) * (1 + 5/100)");
        assert_eq!(n("15%"), "15%");
        assert_eq!(n("50 as a % of 200"), "(50) / (200) to %");
    }

    #[test]
    fn words_between_quantities() {
        assert_eq!(n("64 hours at 48 USD per hour"), "64 hours * 48 USD / hour");
        assert_eq!(n("38 sq ft at $85 per sq ft"), "38 ft^2 * 85 USD / ft^2");
        assert_eq!(n("half of 8"), "(1/2) * 8");
        assert_eq!(n("15% off $240"), "(240 USD) * (1 - 15/100)");
        assert_eq!(n("3 × 2 − 1"), "3 * 2 - 1");
        assert_eq!(n("5% x 1000"), "5% * 1000");
        assert_eq!(n("3x4.5 + 1"), "3*4.5 + 1");
        assert_eq!(n("5 ft X 3 ft"), "5 ft * 3 ft");
        assert_eq!(n("3x"), "3x");
        assert_eq!(n("x 3"), "x 3");
        assert_eq!(
            normalize("2 x (x + 1)", TODAY, Angle::Radians, &|w| w == "x"),
            "2 x (x + 1)"
        );
        assert_eq!(n("2e−3"), "2e-3");
        assert_eq!(n("at 5"), "at 5");
    }

    #[test]
    fn degree_mode_wraps_trig_arguments() {
        let d = |s: &str| normalize(s, TODAY, Angle::Degrees, &|_| false);
        assert_eq!(d("sin(30)"), "sin((30) degrees)");
        assert_eq!(d("2*cos(60)+1"), "2*cos((60) degrees)+1");
        assert_eq!(d("asin(0.5)"), "(asin(0.5) to degrees)");
        assert_eq!(d("sin(asin(0.5))"), "sin((asin(0.5) to degrees))");
        assert_eq!(d("sqrt(4)"), "sqrt(4)");
    }
}
