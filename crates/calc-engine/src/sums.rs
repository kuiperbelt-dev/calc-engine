//! What the sums of a sheet add up: amounts, and percentage lines as shares of the amounts above them.

use std::borrow::Cow;

use crate::answer::{Answer, Kind, from_fend};
use crate::context::Context;
use crate::eval::evaluate_plain;
use crate::notepad::{LineKind, LineResult};
use crate::numfmt::Decimal;

/// Words in a label that make its percentage take away.
const DISCOUNT_WORDS: [&str; 5] = ["discount", "off", "coupon", "rebate", "savings"];

fn is_percentage(a: &Answer) -> bool {
    a.unit.as_deref() == Some("%")
}

/// An amount a sum adds as it stands: a number or a quantity.
fn is_amount(a: &Answer) -> bool {
    matches!(a.kind, Kind::Number | Kind::Quantity) && !is_percentage(a)
}

/// The words of a line around the part that was evaluated, in lower case.
fn label_words(line: &LineResult) -> impl Iterator<Item = String> {
    let span = line.math_span.clone().unwrap_or(0..0);
    [&line.text[..span.start], &line.text[span.end..]]
        .into_iter()
        .flat_map(|part| part.split(|c: char| !c.is_alphabetic()))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

impl LineResult {
    /// Whether the sums below take this line as a share of the amounts above it: a percentage that is not only a note
    /// of a rate.
    pub fn is_share(&self) -> bool {
        self.answer
            .as_ref()
            .is_some_and(|a| is_percentage(a) && share_percent(self, a).is_some())
    }
}

/// The percent a line adds to a sum, negative when it takes away. None for a line that only notes a rate: an
/// assignment to a name, or a label with the word "rate".
fn share_percent(line: &LineResult, a: &Answer) -> Option<String> {
    if line.name.is_some() || label_words(line).any(|w| w == "rate") {
        return None;
    }
    let size = a.number.trim_start_matches('-');
    let takes_away = a.number.starts_with('-')
        || label_words(line).any(|w| DISCOUNT_WORDS.contains(&w.as_str()));
    Some(format!("{}{size}", if takes_away { "-" } else { "" }))
}

/// The terms of one sum, from the lines it covers, in order. A percentage is taken of the amounts above it, not of
/// other percentages; with no amount above it, or amounts that cannot be added, it has no term.
fn terms<'a>(ctx: &Context, lines: &[&'a LineResult]) -> Vec<Cow<'a, Answer>> {
    let mut amounts: Vec<Cow<'a, Answer>> = Vec::new();
    let mut shares = Vec::new();
    for &line in lines {
        let Some(a) = line.answer.as_ref() else {
            continue;
        };
        if is_amount(a) {
            amounts.push(Cow::Borrowed(a));
        } else if is_percentage(a)
            && let Some(percent) = share_percent(line, a)
            && let Some(sum) = add(&amounts, ctx)
            && let Ok(share) =
                evaluate_plain(&format!("({}) * ({percent}) / 100", sum.definition), ctx)
        {
            shares.push(Cow::Owned(share));
        }
    }
    amounts.append(&mut shares);
    amounts
}

fn add(values: &[Cow<'_, Answer>], ctx: &Context) -> Option<Answer> {
    fast_sum(values, ctx).or_else(|| evaluate_plain(&join_values(values)?, ctx).ok())
}

/// The terms between the nearest blank line, heading or earlier total above, and this line.
pub(crate) fn block_values<'a>(
    ctx: &Context,
    above: &[&'a LineResult],
    index: usize,
) -> Vec<Cow<'a, Answer>> {
    let above = &above[..index.min(above.len())];
    let start = above
        .iter()
        .rposition(|l| matches!(l.kind, LineKind::Blank | LineKind::Heading) || l.is_total)
        .map_or(0, |i| i + 1);
    terms(ctx, &above[start..])
}

/// The terms of every line above that is not a total.
pub(crate) fn all_values<'a>(
    ctx: &Context,
    above: &[&'a LineResult],
    index: usize,
) -> Vec<Cow<'a, Answer>> {
    let lines: Vec<&LineResult> = above[..index.min(above.len())]
        .iter()
        .copied()
        .filter(|l| !l.is_total)
        .collect();
    terms(ctx, &lines)
}

/// The terms as one expression; None when there are none.
pub(crate) fn join_values(values: &[Cow<'_, Answer>]) -> Option<String> {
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

/// Adds exact numbers in the same unit without going through the expression parser: a sum over hundreds of lines
/// is then as cheap as one addition per line.
pub(crate) fn fast_sum(values: &[Cow<'_, Answer>], ctx: &Context) -> Option<Answer> {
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
