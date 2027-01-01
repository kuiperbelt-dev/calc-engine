//! `evaluate`: normalize, run fend-core against a throwaway context holding the named values, read the answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::answer::{Answer, Kind, from_fend, from_rate};
use crate::context::Context;
use crate::error::{ErrorKind, EvalError};
use crate::normalize::{
    Tok, check_dates_have_years, clean, next_nonspace, normalize, remap_span, tokenize, validate,
};
use crate::numread::{Read, read_numbers};
use crate::rates::{Rates, rate_pair};

struct Deadline {
    at: Option<Instant>,
    fired: AtomicBool,
}

impl fend_core::Interrupt for Deadline {
    fn should_interrupt(&self) -> bool {
        let over = self.at.is_some_and(|at| Instant::now() >= at);
        if over {
            self.fired.store(true, Ordering::Relaxed);
        }
        over
    }
}

/// Without rates every currency counts as 1, so arithmetic within one currency works; a second distinct
/// currency in the same evaluation is reported as `NoRates` afterwards.
struct RateLookup {
    rates: Option<Rates>,
    used: std::sync::Arc<AtomicBool>,
    seen: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
}

impl fend_core::ExchangeRateFnV2 for RateLookup {
    fn relative_to_base_currency(
        &self,
        currency: &str,
        _options: &fend_core::ExchangeRateFnV2Options,
    ) -> Result<f64, Box<dyn std::error::Error + Send + Sync + 'static>> {
        let code = currency.to_ascii_uppercase();
        self.seen.lock().unwrap().insert(code);
        let Some(rates) = &self.rates else {
            return Ok(1.0);
        };
        let rate = rates
            .per_eur(currency)
            .ok_or_else(|| format!("no rate for {currency}"))?;
        self.used.store(true, Ordering::Relaxed);
        Ok(rate)
    }
}

/// Evaluates one expression against `ctx`. A leading `name =` is allowed and ignored here; use
/// [`Context::define`] or a [`crate::Notepad`] to keep the value.
pub fn evaluate(expr: &str, ctx: &Context) -> Result<Answer, EvalError> {
    evaluate_expanded(strip_assignment(expr), expr_text_same, ctx)
}

fn expr_text_same(s: &str) -> String {
    s.to_string()
}

/// Evaluates `shown` after `expand` rewrites it (a notepad substitutes line references first). Syntax is checked
/// and error positions are found in `shown`, the text the person sees.
pub(crate) fn evaluate_expanded(
    shown: &str,
    expand: impl Fn(&str) -> String,
    ctx: &Context,
) -> Result<Answer, EvalError> {
    let read = read_numbers(shown, &ctx.options.locale)?;
    evaluate_read(shown, &read, expand, ctx)
}

/// Like [`evaluate_expanded`] for text built from earlier answers, whose numbers use a period and no grouping
/// whatever the locale.
pub(crate) fn evaluate_plain(text: &str, ctx: &Context) -> Result<Answer, EvalError> {
    evaluate_read(text, &Read::unchanged(text), expr_text_same, ctx)
}

fn evaluate_read(
    shown: &str,
    read: &Read,
    expand: impl Fn(&str) -> String,
    ctx: &Context,
) -> Result<Answer, EvalError> {
    let cleaned = clean(&read.text);
    validate(&cleaned).map_err(|mut e| {
        e.span = e
            .span
            .map(|s| read.span_to_input(remap_span(&read.text, &cleaned, s)));
        e
    })?;
    if let Some(minutes) = time_range(&cleaned) {
        return Ok(duration_answer(minutes, ctx));
    }
    if let Some(time) = clock_sum(&cleaned) {
        return time.map(|t| from_fend(&t, &ctx.options, None));
    }
    let is_name = |w: &str| ctx.vars.contains_key(w);
    if let Some((from, to)) = rate_pair(&cleaned)
        && !cleaned.split([' ', '/']).any(is_name)
    {
        return rate(from, to, ctx);
    }
    check_dates_have_years(&cleaned, &is_name).map_err(|mut e| {
        e.span = e
            .span
            .map(|s| read.span_to_input(remap_span(&read.text, &cleaned, s)));
        e
    })?;
    let text = normalize(
        &expand(&read.text),
        ctx.today(),
        ctx.options.angle,
        &is_name,
    );
    run(&text, shown, ctx)
}

/// What one `from` is in `to`.
fn rate(from: &str, to: &str, ctx: &Context) -> Result<Answer, EvalError> {
    let missing = |what: &str| EvalError::new(ErrorKind::NoRates, what, None);
    let Some(rates) = &ctx.rates else {
        return Err(missing("No exchange rates yet"));
    };
    match (rates.per_eur(from), rates.per_eur(to)) {
        (Some(f), Some(t)) => Ok(from_rate(t / f, to, rates.date(), &ctx.options)),
        _ => Err(missing("No exchange rate for that currency")),
    }
}

/// Text after a leading `name =` (but not `==`), or the text itself.
pub(crate) fn strip_assignment(expr: &str) -> &str {
    match split_assignment(expr) {
        Some((_, rhs)) => rhs,
        None => expr,
    }
}

/// ("rent", "1200") for "rent = 1200".
pub(crate) fn split_assignment(expr: &str) -> Option<(&str, &str)> {
    let i = expr.find('=')?;
    let (lhs, rhs) = (&expr[..i], &expr[i + 1..]);
    if rhs.starts_with('=') || lhs.ends_with(['<', '>', '!']) {
        return None;
    }
    let name = lhs.trim();
    crate::context::is_valid_name(name).then_some((name, rhs.trim_start()))
}

/// `5%` becomes `(5/100)`, so a percentage used as a rate is the plain number it stands for.
fn percents_as_numbers(text: &str) -> String {
    let toks = tokenize(text);
    let mut out = String::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Num(n) = &toks[i]
            && let Some(p) = next_nonspace(&toks, i + 1)
            && toks[p] == Tok::Sym('%')
        {
            out.push_str(&format!("({n}/100)"));
            i = p + 1;
            continue;
        }
        out.push_str(&toks[i].text());
        i += 1;
    }
    out
}

/// True when the text multiplies or divides and a percentage takes part, typed in it or through a variable.
fn scales_a_percentage(text: &str, ctx: &Context) -> bool {
    let toks = tokenize(text);
    let percent = |toks: &[Tok]| {
        toks.windows(2)
            .any(|w| matches!(w, [Tok::Num(_), Tok::Sym('%')]))
            || toks
                .windows(3)
                .any(|w| matches!(w, [Tok::Num(_), Tok::Space(_), Tok::Sym('%')]))
    };
    toks.iter().any(|t| matches!(t, Tok::Sym('*' | '/')))
        && (percent(&toks)
            || toks.iter().any(|t| {
                matches!(t, Tok::Word(w) if ctx.vars.get(w).is_some_and(|v| percent(&tokenize(&v.definition))))
            }))
}

/// `20% * 3` and `50% / 2`: a percentage typed first, scaled by plain numbers, is still a percentage.
fn percent_scaled_by_numbers(text: &str) -> bool {
    let toks = tokenize(text);
    let mut nonspace = toks.iter().filter(|t| !matches!(t, Tok::Space(_)));
    let starts =
        matches!(nonspace.next(), Some(Tok::Num(_))) && nonspace.next() == Some(&Tok::Sym('%'));
    starts && toks.iter().filter(|t| **t == Tok::Sym('%')).count() == 1
}

/// Runs already normalized text. A percentage that is multiplied or divided is a rate, so it is calculated as
/// the number it stands for: `50 * 20%` is 10, not "1000%", and `10 + 200/50%` is 410, where fend adds the
/// 4 per percent as 0.04. A percentage typed first and scaled by plain numbers stays one (`20% * 3` is 60%).
fn run(text: &str, original: &str, ctx: &Context) -> Result<Answer, EvalError> {
    if scales_a_percentage(text, ctx)
        && !percent_scaled_by_numbers(text)
        && let Ok(plain) = run_with(&percents_as_numbers(text), original, ctx, true)
    {
        return Ok(plain);
    }
    run_with(text, original, ctx, false)
}

fn run_with(
    text: &str,
    original: &str,
    ctx: &Context,
    percents_are_numbers: bool,
) -> Result<Answer, EvalError> {
    let digits = ctx.options.digits.clamp(1, 60);
    let deadline = Deadline {
        at: ctx.options.time_limit.map(|d| Instant::now() + d),
        fired: AtomicBool::new(false),
    };
    let used = std::sync::Arc::new(AtomicBool::new(false));
    let mut fend = fend_core::Context::new();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeSet::new()));
    fend.set_exchange_rate_handler_v2(RateLookup {
        rates: ctx.rates.clone(),
        used: used.clone(),
        seen: seen.clone(),
    });
    for tok in tokenize(text) {
        if let Tok::Word(w) = &tok
            && let Some(v) = ctx.vars.get(w)
        {
            let definition = if percents_are_numbers {
                percents_as_numbers(&v.definition)
            } else {
                v.definition.clone()
            };
            let _ = fend_core::evaluate_with_interrupt(
                &format!("{w} = {definition}"),
                &mut fend,
                &deadline,
            );
        }
    }
    let go = |input: &str, fend: &mut fend_core::Context| {
        fend_core::evaluate_with_interrupt(input, fend, &deadline)
            .map(|r| r.get_main_result().to_string())
    };
    let first = match go(text, &mut fend) {
        Ok(r) => r,
        Err(msg) => {
            return Err(classify(
                &msg,
                original,
                deadline.fired.load(Ordering::Relaxed),
            ));
        }
    };
    let raw = if first.trim_start().starts_with("approx.") {
        // fend prints ten decimals; asking for significant figures keeps tiny and wide values.
        let sf = digits.max(15);
        go(&format!("({text}) to {sf} sf"), &mut fend).unwrap_or(first)
    } else {
        first
    };
    let rates_date = used
        .load(Ordering::Relaxed)
        .then(|| ctx.rates.as_ref().map(|r| r.date().to_string()))
        .flatten();
    let mut answer = from_fend(&raw, &ctx.options, rates_date);
    if answer.approximate
        && answer.unit.is_none()
        && answer.kind == Kind::Number
        && let Ok(f) = go(&format!("({text}) to fraction"), &mut fend)
    {
        let f = f.trim();
        if !f.starts_with("approx.") && f.contains('/') && f.len() <= 40 {
            answer.exact = Some(f.to_string());
            // Variables and line references use the fraction, so 1/3 * 3 is 1.
            answer.definition = format!("({f})");
        }
    }
    if ctx.rates.is_none() && seen.lock().unwrap().len() > 1 {
        return Err(EvalError::new(
            ErrorKind::NoRates,
            "No exchange rates yet",
            None,
        ));
    }
    Ok(answer)
}

fn classify(msg: &str, original: &str, timed_out: bool) -> EvalError {
    if timed_out {
        return EvalError::new(ErrorKind::Timeout, "Took too long", None);
    }
    let lower = msg.to_ascii_lowercase();
    if let Some(name) = lower
        .strip_prefix("unknown identifier '")
        .and_then(|r| r.strip_suffix('\''))
    {
        let span = find_word(original, name);
        let said = span.clone().map_or(name, |s| &original[s]);
        let converted_to = span
            .as_ref()
            .is_some_and(|s| follows_conversion_word(&original[..s.start]));
        let what = if converted_to { "unit" } else { "word" };
        let message = format!("Unknown {what}: {said}");
        return EvalError::new(ErrorKind::UnknownName, message, span);
    }
    if lower.contains("exchange rate") || lower.contains("no rate") {
        return EvalError::new(
            ErrorKind::NoRates,
            "No exchange rate for that currency",
            None,
        );
    }
    let syntax = [
        "unexpected",
        "expected",
        "unbalanced",
        "invalid",
        "unclosed",
    ];
    if syntax.iter().any(|p| lower.starts_with(p)) {
        return EvalError::new(ErrorKind::Syntax, "This could not be read", None);
    }
    EvalError::new(ErrorKind::Math, plain_message(msg, original), None)
}

/// Whether text ends in `to`, `in` or `as`, so what comes next names a unit.
fn follows_conversion_word(before: &str) -> bool {
    tokenize(before.trim_end())
        .last()
        .is_some_and(|t| t.is_word("to") || t.is_word("in") || t.is_word("as"))
}

/// fend's message about math that cannot be done, in words for a person.
fn plain_message(msg: &str, original: &str) -> String {
    if msg.contains("division by zero") {
        return "Can't divide by zero".into();
    }
    if msg.ends_with("is not a function") {
        return "A sign is missing, such as + or ×".into();
    }
    // "cannot convert from m to kg: units ... are incompatible": fend converts the right side to the left.
    if let Some((from, to)) = msg
        .strip_prefix("cannot convert from ")
        .and_then(|r| r.split_once(':'))
        .and_then(|(units, _)| units.split_once(" to "))
    {
        let named = |u: &str| match u {
            "" | "unitless" => "a plain number".to_string(),
            u => u.to_string(),
        };
        let (from, to) = (named(from), named(to));
        let toks = tokenize(original);
        let message = if toks
            .iter()
            .any(|t| t.is_word("to") || t.is_word("in") || t.is_word("as"))
        {
            format!("{from} can't be converted to {to}")
        } else if toks.contains(&Tok::Sym('+')) {
            format!("{to} and {from} can't be added")
        } else if toks.iter().any(|t| matches!(t, Tok::Sym('-' | '−'))) {
            format!("{from} can't be subtracted from {to}")
        } else {
            format!("{to} and {from} don't go together")
        };
        return capitalized(&message);
    }
    capitalized(msg)
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        // A unit keeps its own case.
        Some(c) if text.split(' ').next().is_some_and(|w| w.len() > 3) => {
            c.to_uppercase().chain(chars).collect()
        }
        _ => text.to_string(),
    }
}

/// Byte range of the first whole-word, case-insensitive occurrence of `word`.
pub(crate) fn find_word(text: &str, word: &str) -> Option<std::ops::Range<usize>> {
    let mut offset = 0;
    for t in tokenize(text) {
        let len = t.text().len();
        if let Tok::Word(w) = &t
            && w.eq_ignore_ascii_case(word)
        {
            return Some(offset..offset + len);
        }
        offset += len;
    }
    None
}

/// Minutes between "9:30 to 17:15" (also "until"); an end before the start means the next day. With "-" the
/// two times are subtracted, larger minus smaller: "17:15 - 9:30" is 7 h 45 min, never a night shift.
fn time_range(text: &str) -> Option<i64> {
    let toks: Vec<Tok> = tokenize(text.trim())
        .into_iter()
        .filter(|t| !matches!(t, Tok::Space(_)))
        .collect();
    let time = |i: usize| -> Option<i64> {
        let (Tok::Num(h), Tok::Sym(':'), Tok::Num(m)) =
            (toks.get(i)?, toks.get(i + 1)?, toks.get(i + 2)?)
        else {
            return None;
        };
        let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let minus = matches!(toks.get(3)?, Tok::Sym('-'));
    let range_word = matches!(toks.get(3)?, Tok::Word(w) if w.eq_ignore_ascii_case("to") || w.eq_ignore_ascii_case("until"));
    if toks.len() != 7 || !(minus || range_word) {
        return None;
    }
    let (a, b) = (time(0)?, time(4)?);
    Some(match (b >= a, minus) {
        (true, _) => b - a,
        (false, true) => a - b,
        (false, false) => b + 24 * 60 - a,
    })
}

/// A time of day with lengths of time added or taken away: "9:30 + 45 min" is "10:15", "9am + 90 min" is
/// "10:30 am". None when the text is anything else.
fn clock_sum(text: &str) -> Option<Result<String, EvalError>> {
    let toks: Vec<Tok> = tokenize(text.trim())
        .into_iter()
        .filter(|t| !matches!(t, Tok::Space(_)))
        .collect();
    let number = |i: usize| match toks.get(i) {
        Some(Tok::Num(n)) => Some(n.as_str()),
        _ => None,
    };
    let hour: i64 = number(0)?.parse().ok()?;
    let mut i = 1;
    let mut minute = 0;
    let colon = toks.get(i) == Some(&Tok::Sym(':'));
    if colon {
        let m = number(i + 1)?;
        minute = m.parse().ok().filter(|v| m.len() == 2 && *v < 60)?;
        i += 2;
    }
    let half = match toks.get(i) {
        Some(Tok::Word(w)) if w.eq_ignore_ascii_case("am") => Some(0),
        Some(Tok::Word(w)) if w.eq_ignore_ascii_case("pm") => Some(12),
        _ => None,
    };
    i += usize::from(half.is_some());
    let start = match half {
        Some(add) if (1..=12).contains(&hour) => (hour % 12 + add) * 60 + minute,
        None if colon && (0..24).contains(&hour) => hour * 60 + minute,
        _ => return None,
    };
    let mut total = start as f64;
    let mut terms = 0;
    while i < toks.len() {
        let sign = match toks[i] {
            Tok::Sym('+') => 1.0,
            Tok::Sym('-') => -1.0,
            _ => return None,
        };
        i += 1;
        let mut length = 0.0;
        let mut parts = 0;
        while let (Some(n), Some(Tok::Word(unit))) = (number(i), toks.get(i + 1)) {
            let per = match unit.to_ascii_lowercase().as_str() {
                "h" | "hr" | "hrs" | "hour" | "hours" => 60.0,
                "min" | "mins" | "minute" | "minutes" => 1.0,
                _ => return None,
            };
            length += n.parse::<f64>().ok()? * per;
            parts += 1;
            i += 2;
        }
        if parts == 0 {
            return None;
        }
        total += sign * length;
        terms += 1;
    }
    if terms == 0 || total.fract() != 0.0 {
        return None;
    }
    if !(0.0..1440.0).contains(&total) {
        return Some(Err(EvalError::new(
            ErrorKind::Math,
            "That goes past midnight",
            None,
        )));
    }
    let (h, m) = (total as i64 / 60, total as i64 % 60);
    Some(Ok(match half {
        None => format!("{h}:{m:02}"),
        Some(_) => {
            let twelve = if h % 12 == 0 { 12 } else { h % 12 };
            let half = if h < 12 { "am" } else { "pm" };
            format!("{twelve}:{m:02} {half}")
        }
    }))
}

/// "7.75 hours", written "7 h 45 min".
fn duration_answer(minutes: i64, ctx: &Context) -> Answer {
    let mut a = from_fend(&format!("{minutes} minutes"), &ctx.options, None);
    let (h, m) = (minutes / 60, minutes % 60);
    a.text = match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    };
    a
}
