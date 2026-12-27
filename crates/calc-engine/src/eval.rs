//! `evaluate`: normalize, run fend-core against a throwaway context holding the named values, read the answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::answer::{Answer, Kind, from_fend};
use crate::context::Context;
use crate::error::{ErrorKind, EvalError};
use crate::normalize::{
    Tok, check_dates_have_years, clean, next_nonspace, normalize, remap_span, tokenize, validate,
};
use crate::numread::{Read, read_numbers};
use crate::rates::Rates;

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
    let is_name = |w: &str| ctx.vars.contains_key(w);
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
            "no exchange rates to convert between currencies",
            None,
        ));
    }
    Ok(answer)
}

fn classify(msg: &str, original: &str, timed_out: bool) -> EvalError {
    if timed_out {
        return EvalError::new(ErrorKind::Timeout, "took too long", None);
    }
    let lower = msg.to_ascii_lowercase();
    if let Some(name) = lower
        .strip_prefix("unknown identifier '")
        .and_then(|r| r.strip_suffix('\''))
    {
        return EvalError::new(ErrorKind::UnknownName, msg, find_word(original, name));
    }
    if lower.contains("exchange rate") || lower.contains("no rate") {
        return EvalError::new(
            ErrorKind::NoRates,
            "no exchange rates for that currency",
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
        return EvalError::new(ErrorKind::Syntax, msg, None);
    }
    EvalError::new(ErrorKind::Math, msg, None)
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
