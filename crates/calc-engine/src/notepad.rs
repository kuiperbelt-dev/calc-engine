//! A document evaluated line by line: variables, references to earlier lines, totals, and re-evaluation of only
//! what an edit can change.

use std::ops::Range;

use crate::answer::{Answer, Kind, from_fend};
use crate::context::Context;
use crate::error::{ErrorKind, EvalError};
use crate::eval::{evaluate_expanded, evaluate_plain, split_assignment};
use crate::normalize::{Tok, next_nonspace, prev_nonspace, tokenize};
use crate::numfmt::Decimal;

/// What a line turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Blank,
    /// `# Heading`
    Heading,
    /// `// note`
    Comment,
    /// Words with no math in them.
    Text,
    /// An expression with a result.
    Expression,
    /// `name = expression`
    Assignment,
    /// Math that failed; `LineResult::error` says why.
    Error,
}

/// One line of a sheet and what it evaluates to.
#[derive(Debug, Clone, PartialEq)]
pub struct LineResult {
    pub text: String,
    pub kind: LineKind,
    pub answer: Option<Answer>,
    pub error: Option<EvalError>,
    /// The name an assignment defines.
    pub name: Option<String>,
    /// The part of `text` that was evaluated; the rest (a label, ignored words) can be shown dimmed.
    pub math_span: Option<Range<usize>>,
    /// True for a line that is `sum`, `subtotal` or `total` and nothing else.
    pub is_total: bool,
}

/// A reference found in a line, resolved against the lines above when the line is evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ref {
    /// Any word: a name when one is defined by now.
    Word(String),
    Above,
    Line(usize),
    /// sum, subtotal: the block above.
    Block,
    /// total: every number above.
    Everything,
    Today,
}

#[derive(Debug, Clone)]
struct Line {
    result: LineResult,
    refs: Vec<Ref>,
    /// What the references resolved to when `result` was computed.
    deps: Vec<String>,
}

/// A sheet. Create with [`Notepad::new`], replace the text with [`Notepad::set_text`], read [`Notepad::lines`].
#[derive(Debug, Clone)]
pub struct Notepad {
    ctx: Context,
    lines: Vec<Line>,
    evaluations: usize,
}

impl Notepad {
    pub fn new(ctx: Context) -> Notepad {
        Notepad {
            ctx,
            lines: Vec::new(),
            evaluations: 0,
        }
    }

    /// Replaces the document. Lines that are unchanged at the start and the end keep their results unless a
    /// value they use changed. Returns the number of lines evaluated.
    pub fn set_text(&mut self, text: &str) -> usize {
        let new: Vec<&str> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();
        self.recompute(&new)
    }

    /// Replaces one line (0-based). Returns the number of lines evaluated.
    pub fn edit_line(&mut self, index: usize, text: &str) -> usize {
        let mut texts: Vec<String> = self.lines.iter().map(|l| l.result.text.clone()).collect();
        if index >= texts.len() {
            texts.resize(index + 1, String::new());
        }
        texts[index] = text.to_string();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.recompute(&refs)
    }

    /// The document text, lines joined with newlines.
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.result.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn lines(&self) -> impl ExactSizeIterator<Item = &LineResult> {
        self.lines.iter().map(|l| &l.result)
    }

    /// Lines evaluated since creation, across all edits.
    pub fn evaluations(&self) -> usize {
        self.evaluations
    }

    /// Replaces options, rates and date and evaluates everything again.
    pub fn set_context(&mut self, ctx: Context) {
        self.ctx = ctx;
        self.ctx.vars.clear();
        let texts: Vec<String> = self.lines.iter().map(|l| l.result.text.clone()).collect();
        self.lines.clear();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.recompute(&refs);
    }

    pub fn context(&self) -> &Context {
        &self.ctx
    }

    /// The sum of every numeric line that is not itself a total; None when there are none.
    pub fn total(&self) -> Option<Result<Answer, EvalError>> {
        let results: Vec<&LineResult> = self.lines.iter().map(|l| &l.result).collect();
        let values = all_values(&results, results.len());
        if values.is_empty() {
            return None;
        }
        if let Some(a) = fast_sum(&values, &self.ctx) {
            return Some(Ok(a));
        }
        let text = join_values(&values)?;
        Some(evaluate_plain(&text, &self.ctx_with_all_vars()))
    }

    fn ctx_with_all_vars(&self) -> Context {
        let mut c = self.ctx.clone();
        for l in &self.lines {
            if let (Some(n), Some(a)) = (&l.result.name, &l.result.answer) {
                c.vars.insert(n.clone(), a.clone());
            }
        }
        c
    }

    fn recompute(&mut self, new: &[&str]) -> usize {
        let old = std::mem::take(&mut self.lines);
        let prefix = old
            .iter()
            .zip(new)
            .take_while(|(o, n)| o.result.text == **n)
            .count();
        let max_suffix = old.len().min(new.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(max_suffix)
            .take_while(|(o, n)| o.result.text == **n)
            .count();
        self.ctx.vars.clear();
        let mut out: Vec<Line> = Vec::with_capacity(new.len());
        let mut evaluated = 0;
        for (i, text) in new.iter().enumerate() {
            let cached = if i < prefix {
                old.get(i)
            } else if i >= new.len() - suffix {
                old.get(old.len() - (new.len() - i))
            } else {
                None
            };
            let results: Vec<&LineResult> = out.iter().map(|l| &l.result).collect();
            let (refs, parsed) = match cached {
                Some(c) => (c.refs.clone(), None),
                None => {
                    let p = parse_line(text);
                    (p.refs.clone(), Some(p))
                }
            };
            let deps = resolve_deps(&refs, &self.ctx, &results, i);
            let line = match cached {
                Some(c) if c.deps == deps => c.clone(),
                _ => {
                    evaluated += 1;
                    let p = parsed.unwrap_or_else(|| parse_line(text));
                    let result = self.evaluate_line(&p, &results, i);
                    Line { result, refs, deps }
                }
            };
            if let (Some(name), Some(answer)) = (&line.result.name, &line.result.answer) {
                self.ctx.vars.insert(name.clone(), answer.clone());
            }
            out.push(line);
        }
        self.evaluations += evaluated;
        self.lines = out;
        evaluated
    }

    fn evaluate_line(&self, p: &Parsed, above: &[&LineResult], index: usize) -> LineResult {
        let mut result = LineResult {
            text: p.text.clone(),
            kind: p.kind,
            answer: None,
            error: None,
            name: p.name.clone(),
            math_span: None,
            is_total: p.is_total,
        };
        if !matches!(p.kind, LineKind::Expression | LineKind::Assignment) {
            return result;
        }
        let is_ref = |w: &str| {
            self.ctx.vars.contains_key(w)
                || matches!(
                    w.to_ascii_lowercase().as_str(),
                    "above"
                        | "prev"
                        | "previous"
                        | "ans"
                        | "sum"
                        | "subtotal"
                        | "total"
                        | "line"
                        | "today"
                        | "tomorrow"
                        | "yesterday"
                )
        };
        if p.is_total {
            let word = p.text[p.expr_start..].trim().to_ascii_lowercase();
            let values = if word == "total" {
                all_values(above, index)
            } else {
                block_values(above, index)
            };
            if !self.ctx.vars.contains_key(&word)
                && let Some(answer) = fast_sum(&values, &self.ctx)
            {
                result.answer = Some(answer);
                result.math_span = Some(p.expr_start..p.text.trim_end().len());
                return result;
            }
        }
        let mut start = p.expr_start;
        let product = match leading_word(&p.text, p.expr_start, &self.ctx) {
            Lead::Plain => None,
            Lead::Label(after) => {
                start = after;
                None
            }
            Lead::Product(span) => Some(span),
        }
        .or_else(|| product_word(&p.text, start, &self.ctx));
        if let Some(span) = product {
            result.kind = LineKind::Error;
            result.error = Some(EvalError::new(
                ErrorKind::Syntax,
                "A sign is missing after the name: write × or of",
                Some(span),
            ));
            return result;
        }
        if let Some(span) = unit_typo(&p.text, start, &self.ctx) {
            result.kind = LineKind::Error;
            result.error = Some(EvalError::new(
                ErrorKind::UnknownName,
                format!("Unknown unit: {}", &p.text[span.clone()]),
                Some(span),
            ));
            return result;
        }
        let candidates = candidate_spans(&p.text, start, &is_ref);
        let mut first_error: Option<EvalError> = None;
        for span in candidates {
            let shown = &p.text[span.clone()];
            let expand = |s: &str| expand_refs(s, &self.ctx, above, index);
            match evaluate_expanded(shown, expand, &self.ctx) {
                Ok(answer) => {
                    result.answer = Some(answer);
                    result.math_span = Some(span);
                    return result;
                }
                Err(e) => {
                    let e = shift(e, span.start);
                    if first_error.is_none() {
                        first_error = Some(e.clone());
                    }
                    if !matches!(
                        e.kind,
                        ErrorKind::UnknownName | ErrorKind::Syntax | ErrorKind::NotMath
                    ) {
                        // The math itself failed once the words were set aside: that is the error to show.
                        first_error = Some(e);
                        break;
                    }
                }
            }
        }
        let mut error = first_error.unwrap();
        if let Some((n, span)) = missing_line_ref(&p.text, start, above) {
            error = EvalError::new(
                ErrorKind::UnknownName,
                format!("no line {n} with a result above"),
                Some(span),
            );
        }
        let looks_like_math = p.text[p.expr_start..]
            .chars()
            .any(|c| "+-*/^=%()".contains(c) || c.is_ascii_digit());
        let is_words_only =
            matches!(error.kind, ErrorKind::NotMath | ErrorKind::UnknownName) && !looks_like_math;
        if is_words_only || p.kind == LineKind::Expression && error.kind == ErrorKind::NotMath {
            result.kind = LineKind::Text;
            result.name = None;
        } else {
            result.kind = LineKind::Error;
            result.error = Some(error);
        }
        result
    }
}

/// How a line's first word relates to the value right after it.
enum Lead {
    /// Nothing special.
    Plain,
    /// A total keyword used as a label (`total line 1 + 2`); the math starts at this byte.
    Label(usize),
    /// A variable or `half` directly followed by a value, which would silently multiply; the word's span.
    Product(Range<usize>),
}

fn leading_word(text: &str, start: usize, ctx: &Context) -> Lead {
    let toks = tokenize(&text[start..]);
    let mut i = 0;
    let mut off = start;
    while let Some(Tok::Space(s)) = toks.get(i) {
        off += s.len();
        i += 1;
    }
    let Some(Tok::Word(w)) = toks.get(i) else {
        return Lead::Plain;
    };
    let word_end = off + w.len();
    let mut j = i + 1;
    let mut after = word_end;
    while let Some(Tok::Space(s)) = toks.get(j) {
        after += s.len();
        j += 1;
    }
    if j == i + 1 {
        return Lead::Plain;
    }
    if !value_follows(&toks, j) {
        return Lead::Plain;
    }
    let lower = w.to_ascii_lowercase();
    if ctx.vars.contains_key(w) || lower == "half" {
        return Lead::Product(off..word_end);
    }
    if matches!(
        lower.as_str(),
        "total" | "sum" | "subtotal" | "above" | "prev" | "previous" | "ans"
    ) {
        return Lead::Label(after);
    }
    Lead::Plain
}

/// True when a value starts at token `j`: a number, a group, a currency symbol or `line N`.
fn value_follows(toks: &[Tok], j: usize) -> bool {
    match toks.get(j) {
        Some(Tok::Num(_) | Tok::Sym('(' | '$' | '€' | '£' | '¥')) => true,
        Some(Tok::Word(n)) => {
            n.eq_ignore_ascii_case("line")
                && matches!(toks.get(j + 1), Some(Tok::Space(_)))
                && matches!(toks.get(j + 2), Some(Tok::Num(_)))
        }
        _ => false,
    }
}

/// The span of a defined name (or `half`) that sits directly before a value anywhere in the line
/// (`3 x 4`, `2 n 5`): fend would multiply them silently.
fn product_word(text: &str, start: usize, ctx: &Context) -> Option<Range<usize>> {
    let toks = tokenize(&text[start..]);
    let mut off = start;
    for (i, t) in toks.iter().enumerate() {
        if let Tok::Word(w) = t
            && (ctx.vars.contains_key(w) || w.eq_ignore_ascii_case("half"))
            && matches!(toks.get(i + 1), Some(Tok::Space(_)))
            && value_follows(&toks, i + 2)
        {
            return Some(off..off + w.len());
        }
        off += t.text().len();
    }
    None
}

/// The span of a last word that stands where a unit to convert to belongs and names none: `5 mi to kmm`. Dropping
/// it, as other words around math are dropped, would give the amount unconverted as the answer.
fn unit_typo(text: &str, start: usize, ctx: &Context) -> Option<Range<usize>> {
    let end = text.trim_end().len();
    let toks: Vec<Tok> = tokenize(&text[start..end])
        .into_iter()
        .filter(|t| !matches!(t, Tok::Space(_)))
        .collect();
    let [.., amount, joiner, Tok::Word(word)] = toks.as_slice() else {
        return None;
    };
    let by_in = joiner.is_word("in");
    if !(by_in || joiner.is_word("to")) || ctx.vars.contains_key(word) {
        return None;
    }
    let quantity = match amount {
        Tok::Num(_) => toks[..toks.len() - 2]
            .iter()
            .any(|t| matches!(t, Tok::Sym('$' | '€' | '£' | '¥'))),
        Tok::Word(unit) => {
            evaluate_plain(&format!("1 {unit}"), ctx).is_ok_and(|a| a.kind == Kind::Quantity)
        }
        _ => false,
    };
    if !quantity {
        return None;
    }
    let unknown = crate::evaluate(&format!("1 m to {word}"), ctx)
        .is_err_and(|e| e.kind == ErrorKind::UnknownName);
    // "12 days in Paris" names a place; a capitalized word after "in" counts only when it starts as a currency does.
    let a_name = by_in && word.starts_with(char::is_uppercase);
    let code = word.get(..3).is_some_and(|c| {
        crate::convert::find_unit(c).is_some_and(|(category, _)| category.id == "currency")
    });
    (unknown && (!a_name || code)).then(|| end - word.len()..end)
}

/// The first `line N` in the text that names no earlier line with a result: (N, span of `line N`).
fn missing_line_ref(
    text: &str,
    start: usize,
    above: &[&LineResult],
) -> Option<(usize, Range<usize>)> {
    let toks = tokenize(&text[start..]);
    let mut off = start;
    for (i, t) in toks.iter().enumerate() {
        if let (Tok::Word(w), Some(Tok::Space(sp)), Some(Tok::Num(n))) =
            (t, toks.get(i + 1), toks.get(i + 2))
            && w.eq_ignore_ascii_case("line")
            && let Ok(num) = n.parse::<usize>()
            && line_answer(above, num).is_none()
        {
            return Some((num, off..off + w.len() + sp.len() + n.len()));
        }
        off += t.text().len();
    }
    None
}

fn shift(mut e: EvalError, by: usize) -> EvalError {
    if let Some(s) = &e.span {
        e.span = Some(s.start + by..s.end + by);
    }
    e
}

struct Parsed {
    text: String,
    kind: LineKind,
    name: Option<String>,
    /// Byte offset where the expression starts, after a label or `name =`.
    expr_start: usize,
    refs: Vec<Ref>,
    is_total: bool,
}

fn parse_line(text: &str) -> Parsed {
    let trimmed = text.trim_start();
    let lead = text.len() - trimmed.len();
    let mk = |kind| Parsed {
        text: text.to_string(),
        kind,
        name: None,
        expr_start: 0,
        refs: Vec::new(),
        is_total: false,
    };
    if trimmed.trim().is_empty() {
        return mk(LineKind::Blank);
    }
    if trimmed.starts_with('#') {
        return mk(LineKind::Heading);
    }
    if trimmed.starts_with("//") {
        return mk(LineKind::Comment);
    }
    let mut expr_start = lead;
    let mut name = None;
    // "Label: expression": letters and spaces before a colon. "9:30" is a time and stays.
    if let Some(c) = trimmed.find(':') {
        let label = &trimmed[..c];
        if !label.is_empty()
            && label
                .chars()
                .all(|ch| ch.is_alphabetic() || ch == ' ' || ch == '_')
            && !trimmed[c + 1..].trim().is_empty()
        {
            expr_start = lead + c + 1;
        }
    }
    let rest = &text[expr_start..];
    if let Some((n, _)) = split_assignment(rest) {
        let eq = rest.find('=').unwrap();
        name = Some(n.to_string());
        expr_start += eq + 1;
    }
    let expr = &text[expr_start..];
    let expr_trim = expr.trim();
    let is_total = matches!(
        expr_trim.to_ascii_lowercase().as_str(),
        "sum" | "subtotal" | "total"
    );
    let kind = if name.is_some() {
        LineKind::Assignment
    } else {
        LineKind::Expression
    };
    Parsed {
        text: text.to_string(),
        kind,
        name,
        expr_start,
        refs: find_refs(expr),
        is_total,
    }
}

fn find_refs(expr: &str) -> Vec<Ref> {
    let toks = tokenize(expr);
    let mut refs = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i] {
            match w.to_ascii_lowercase().as_str() {
                "above" | "prev" | "previous" | "ans" => refs.push(Ref::Above),
                "sum" | "subtotal" => refs.push(Ref::Block),
                "total" => refs.push(Ref::Everything),
                "today" | "tomorrow" | "yesterday" => refs.push(Ref::Today),
                "line" => {
                    if let (Some(Tok::Space(_)), Some(Tok::Num(n))) =
                        (toks.get(i + 1), toks.get(i + 2))
                        && let Ok(n) = n.parse()
                    {
                        refs.push(Ref::Line(n));
                        i += 3;
                        continue;
                    }
                }
                _ => {}
            }
            refs.push(Ref::Word(w.clone()));
        }
        i += 1;
    }
    refs
}

/// What each reference means right now, as text; compared to decide whether a cached result still holds.
fn resolve_deps(refs: &[Ref], ctx: &Context, above: &[&LineResult], index: usize) -> Vec<String> {
    let mut deps = Vec::new();
    for r in refs {
        match r {
            Ref::Word(w) => {
                if let Some(v) = ctx.vars.get(w) {
                    deps.push(format!("{w}={}", v.definition));
                }
            }
            Ref::Above => deps.push(format!(
                "above={:?}",
                previous_answer(above).map(|a| a.definition.clone())
            )),
            Ref::Line(n) => deps.push(format!(
                "line{n}={:?}",
                line_answer(above, *n).map(|a| a.definition.clone())
            )),
            Ref::Block => deps.push(format!("block={:?}", block_above(above, index))),
            Ref::Everything => deps.push(format!("all={:?}", everything_above(above, index))),
            Ref::Today => deps.push(format!("today={}", ctx.today().iso())),
        }
    }
    deps
}

/// What a sum adds: numbers and quantities. A percentage is a rate, not an amount, and adding it to amounts
/// has no one right reading (`discount 10%` could take off or add), so sums leave it out.
fn numeric(a: &Answer) -> bool {
    matches!(a.kind, Kind::Number | Kind::Quantity) && a.unit.as_deref() != Some("%")
}

fn previous_answer<'a>(above: &[&'a LineResult]) -> Option<&'a Answer> {
    above.iter().rev().find_map(|l| l.answer.as_ref())
}

fn line_answer<'a>(above: &[&'a LineResult], n: usize) -> Option<&'a Answer> {
    above.get(n.checked_sub(1)?).and_then(|l| l.answer.as_ref())
}

fn join_values(values: &[&Answer]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    Some(
        values
            .iter()
            .map(|a| format!("({})", a.definition))
            .collect::<Vec<_>>()
            .join(" + "),
    )
}

/// The numbers between the nearest blank line, heading or earlier total above, and this line.
fn block_values<'a>(above: &[&'a LineResult], index: usize) -> Vec<&'a Answer> {
    let mut values = Vec::new();
    for l in above[..index.min(above.len())].iter().rev() {
        if matches!(l.kind, LineKind::Blank | LineKind::Heading) || l.is_total {
            break;
        }
        if let Some(a) = l.answer.as_ref().filter(|a| numeric(a)) {
            values.push(a);
        }
    }
    values.reverse();
    values
}

fn all_values<'a>(above: &[&'a LineResult], index: usize) -> Vec<&'a Answer> {
    above[..index.min(above.len())]
        .iter()
        .filter(|l| !l.is_total)
        .filter_map(|l| l.answer.as_ref().filter(|a| numeric(a)))
        .collect()
}

fn block_above(above: &[&LineResult], index: usize) -> Option<String> {
    join_values(&block_values(above, index))
}

fn everything_above(above: &[&LineResult], index: usize) -> Option<String> {
    join_values(&all_values(above, index))
}

/// Adds exact numbers in the same unit without going through the expression parser: a sum over hundreds of lines
/// is then as cheap as one addition per line.
fn fast_sum(values: &[&Answer], ctx: &Context) -> Option<Answer> {
    let first = values.first()?;
    if values.iter().any(|a| a.approximate || a.unit != first.unit) {
        return None;
    }
    let decimals: Vec<Decimal> = values
        .iter()
        .map(|a| Decimal::parse(&a.number))
        .collect::<Option<_>>()?;
    let total = Decimal::sum(&decimals)?;
    let raw = match &first.unit {
        Some(u) => format!("{} {u}", total.plain()),
        None => total.plain(),
    };
    Some(from_fend(&raw, &ctx.options, None))
}

/// Replaces `sum`, `above` and `line N` with the values they stand for. Unresolvable references become an
/// unknown name, which the line reports.
fn expand_refs(expr: &str, _ctx: &Context, above: &[&LineResult], index: usize) -> String {
    let toks = tokenize(expr);
    let mut out = String::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Word(w) = &toks[i] {
            let sub = match w.to_ascii_lowercase().as_str() {
                "above" | "prev" | "previous" | "ans" => {
                    previous_answer(above).map(|a| a.definition.clone())
                }
                "sum" | "subtotal" => block_above(above, index),
                "total" => everything_above(above, index),
                "line" => match (toks.get(i + 1), toks.get(i + 2)) {
                    (Some(Tok::Space(_)), Some(Tok::Num(n))) => {
                        let v = n
                            .parse()
                            .ok()
                            .and_then(|n: usize| line_answer(above, n))
                            .map(|a| a.definition.clone());
                        if let Some(v) = v {
                            out.push_str(&format!("({v})"));
                            i += 3;
                            continue;
                        }
                        None
                    }
                    _ => None,
                },
                _ => None,
            };
            // A defined name wins over a keyword of the same spelling.
            if let Some(v) = sub
                && !_ctx.vars.contains_key(w)
            {
                out.push_str(&format!("({v})"));
                i += 1;
                continue;
            }
        }
        out.push_str(&toks[i].text());
        i += 1;
    }
    out
}

/// Small words that join a sentence. Fend reads some of them as units (`in` inch, `a` ampere, `at` technical
/// atmosphere), so a line that only evaluates by turning one into a unit is not read that way.
const CONNECTORS: [&str; 17] = [
    "a", "an", "the", "in", "at", "on", "of", "for", "and", "or", "to", "as", "by", "from", "with",
    "per", "is",
];

fn is_connector(t: &Tok) -> bool {
    matches!(t, Tok::Word(w) if CONNECTORS.contains(&w.to_ascii_lowercase().as_str()))
}

/// The last word of `text` is a connector (`200 in`).
fn ends_with_connector(text: &str) -> bool {
    tokenize(text)
        .iter()
        .rfind(|t| !matches!(t, Tok::Space(_)))
        .is_some_and(is_connector)
}

/// A number, then `a` or `an`, then another word (`1500 a month`): an article, not an ampere.
fn has_article_after_number(text: &str) -> bool {
    let toks = tokenize(text);
    toks.iter().enumerate().any(|(i, t)| {
        matches!(t, Tok::Word(w) if w.eq_ignore_ascii_case("a") || w.eq_ignore_ascii_case("an"))
            && prev_nonspace(&toks, i).is_some_and(|p| matches!(toks[p], Tok::Num(_)))
            && next_nonspace(&toks, i + 1).is_some_and(|n| matches!(toks[n], Tok::Word(_)))
    })
}

/// The spans of the line to try, widest first: the whole expression, then with leading words dropped, then with
/// trailing words peeled off.
fn candidate_spans(text: &str, start: usize, is_ref: &dyn Fn(&str) -> bool) -> Vec<Range<usize>> {
    let end = text.trim_end().len();
    let mut spans = Vec::new();
    spans.push(start..end.max(start));
    let toks = tokenize(&text[start..]);
    let mut offsets = Vec::with_capacity(toks.len());
    let mut o = start;
    for t in &toks {
        offsets.push(o);
        o += t.text().len();
    }
    let mathy = |t: &Tok| {
        matches!(
            t,
            Tok::Num(_) | Tok::DateLit(_) | Tok::Sym('(' | '-' | '$' | '€' | '£' | '¥' | '.')
        )
    };
    let date_word = |i: usize| match &toks[i] {
        Tok::Word(w) => {
            matches!(
                w.to_ascii_lowercase().as_str(),
                "today" | "tomorrow" | "yesterday"
            ) || crate::civil::month_number(w).is_some()
                && matches!(toks.get(i + 2), Some(Tok::Num(_)))
        }
        _ => false,
    };
    let Some(first) = (0..toks.len()).find(|&i| mathy(&toks[i]) || date_word(i)) else {
        return spans;
    };
    let math_start = offsets[first];
    // Only plain words may be dropped; an operator or a name that means something stays and fails honestly.
    let droppable = toks[..first].iter().all(|t| match t {
        Tok::Space(_) => true,
        Tok::Word(w) => !is_ref(w),
        _ => false,
    });
    if !droppable {
        return spans;
    }
    if math_start > start {
        spans.push(math_start..end);
    }
    let mut cut = end;
    for _ in 0..3 {
        let slice = &text[math_start..cut];
        let ts = tokenize(slice);
        let Some(last) = ts.iter().rposition(|t| !matches!(t, Tok::Space(_))) else {
            break;
        };
        if !matches!(&ts[last], Tok::Word(w) if !is_ref(w)) || last == 0 {
            break;
        }
        let keep: usize = ts[..last].iter().map(|t| t.text().len()).sum();
        cut = math_start + slice[..keep].trim_end().len();
        if cut <= math_start {
            break;
        }
        if !ends_with_connector(&text[math_start..cut]) {
            spans.push(math_start..cut);
        }
    }
    spans.dedup();
    let unambiguous: Vec<Range<usize>> = spans
        .iter()
        .filter(|s| !has_article_after_number(&text[(*s).clone()]))
        .cloned()
        .collect();
    if unambiguous.is_empty() {
        spans
    } else {
        unambiguous
    }
}
