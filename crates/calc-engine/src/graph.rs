//! Sampling an expression in `x` for plotting.

use crate::context::Context;
use crate::error::{ErrorKind, EvalError};
use crate::eval::evaluate;
use crate::fexpr::{Node, compile, eval};
use crate::numread::read_numbers;

/// One sample of the curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    /// NaN where the function is undefined (square root of a negative, division by zero).
    pub y: f64,
    /// True when no line should be drawn from the previous point to this one: the function is undefined at
    /// either end, or jumps across a gap such as the asymptote of tan(x) or 1/x.
    pub break_before: bool,
}

/// `n` evenly spaced samples of `expr` for x from `range.0` to `range.1`, both included.
/// `expr` may start with `y =` or `f(x) =`. Names defined in `ctx` count as constants.
pub fn sample(
    expr: &str,
    range: (f64, f64),
    n: usize,
    ctx: &Context,
) -> Result<Vec<Point>, EvalError> {
    let (lo, hi) = range;
    if n < 2 || !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return Err(EvalError::new(
            ErrorKind::Math,
            "needs at least two points over a range with start before end",
            None,
        ));
    }
    let f = Compiled::new(expr, ctx)?;
    let xs: Vec<f64> = (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
        .collect();
    let ys = f.values(&xs)?;
    Ok(mark_breaks(&xs, &ys))
}

/// An expression in `x`, read once and ready to evaluate at many points.
pub(crate) struct Compiled {
    node: Option<Node>,
    /// The expression after the reading rules, for the full engine when `node` is None.
    body: String,
    ctx: Context,
}

impl Compiled {
    pub(crate) fn new(expr: &str, ctx: &Context) -> Result<Compiled, EvalError> {
        let typed = strip_function_head(expr);
        let head_len = typed.as_ptr() as usize - expr.as_ptr() as usize;
        let read = read_numbers(typed, &ctx.options.locale).map_err(|mut e| {
            e.span = e.span.map(|s| s.start + head_len..s.end + head_len);
            e
        })?;
        let consts = |name: &str| {
            ctx.vars
                .get(name)
                .filter(|a| a.unit.is_none())
                .and_then(|a| a.value)
        };
        let node = compile(&read.text, "x", &consts);
        let body = if node.is_some() {
            read.text
        } else {
            // The reading rules (percent, dates, angle) apply to the body before it is wrapped in the lambda.
            let is_name = |w: &str| w == "x" || ctx.vars.contains_key(w);
            crate::normalize::normalize(&read.text, ctx.today(), ctx.options.angle, &is_name)
        };
        // The points are written with a period: no locale applies to the text the engine sees.
        let mut plain = ctx.clone();
        plain.options.locale = crate::options::Locale::plain();
        Ok(Compiled {
            node,
            body,
            ctx: plain,
        })
    }

    /// The value at each x; NaN where the function is undefined. An expression the engine cannot read or does
    /// not know a name in is reported once, from the first point.
    pub(crate) fn values(&self, xs: &[f64]) -> Result<Vec<f64>, EvalError> {
        if let Some(node) = &self.node {
            return Ok(xs
                .iter()
                .map(|&x| eval(node, x, self.ctx.options.angle))
                .collect());
        }
        let mut out = Vec::with_capacity(xs.len());
        for (i, &x) in xs.iter().enumerate() {
            match self.engine_at(x) {
                Ok(v) => out.push(v),
                // A bad expression is bad at every point: report it once, from the first.
                Err(e)
                    if i == 0
                        && matches!(
                            e.kind,
                            ErrorKind::Syntax | ErrorKind::UnknownName | ErrorKind::Timeout
                        ) =>
                {
                    return Err(e);
                }
                Err(_) => out.push(f64::NAN),
            }
        }
        Ok(out)
    }

    /// Whether the built-in evaluator reads it, which is what makes a point cost microseconds; anything else runs
    /// the full engine once per point.
    pub(crate) fn is_fast(&self) -> bool {
        self.node.is_some()
    }

    /// The value at one x; NaN where undefined.
    pub(crate) fn at(&self, x: f64) -> f64 {
        match &self.node {
            Some(node) => eval(node, x, self.ctx.options.angle),
            None => self.engine_at(x).unwrap_or(f64::NAN),
        }
    }

    fn engine_at(&self, x: f64) -> Result<f64, EvalError> {
        let a = evaluate(&format!("(\\x. {}) {x:?}", self.body), &self.ctx)?;
        Ok(match (a.unit.as_deref(), a.value) {
            // A percentage plots as the number it stands for, as the calculator reads it: 2% is 0.02.
            (Some("%"), Some(v)) => v / 100.0,
            (_, v) => v.unwrap_or(f64::NAN),
        })
    }
}

/// "y = x^2" and "f(x) = x^2" give "x^2".
pub(crate) fn strip_function_head(expr: &str) -> &str {
    match expr.split_once('=') {
        Some((head, rest)) if !rest.starts_with('=') => {
            let h = head.trim();
            let is_head = h == "y"
                || (h.starts_with(|c: char| c.is_alphabetic())
                    && h.ends_with("(x)")
                    && !h[..h.len() - 3].contains(|c: char| !c.is_alphanumeric()));
            if is_head { rest.trim() } else { expr }
        }
        _ => expr,
    }
}

fn mark_breaks(xs: &[f64], ys: &[f64]) -> Vec<Point> {
    let ys: Vec<f64> = ys
        .iter()
        .map(|&y| if y.is_finite() { y } else { f64::NAN })
        .collect();
    let deltas: Vec<f64> = ys.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let mut finite_deltas: Vec<f64> = deltas.iter().copied().filter(|d| d.is_finite()).collect();
    finite_deltas.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_delta = finite_deltas
        .get(finite_deltas.len() / 2)
        .copied()
        .unwrap_or(0.0);
    let mut mags: Vec<f64> = ys
        .iter()
        .filter(|y| y.is_finite())
        .map(|y| y.abs())
        .collect();
    mags.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_mag = mags.get(mags.len() / 2).copied().unwrap_or(0.0);
    xs.iter()
        .zip(&ys)
        .enumerate()
        .map(|(i, (&x, &y))| {
            let mut brk = false;
            if i > 0 {
                let prev = ys[i - 1];
                if y.is_nan() || prev.is_nan() {
                    brk = true;
                } else {
                    let d = deltas[i - 1];
                    let neighbors = [i.checked_sub(2).map(|j| deltas[j]), deltas.get(i).copied()];
                    let local: Vec<f64> = neighbors
                        .iter()
                        .flatten()
                        .copied()
                        .filter(|v| v.is_finite())
                        .collect();
                    let local_avg = if local.is_empty() {
                        0.0
                    } else {
                        local.iter().sum::<f64>() / local.len() as f64
                    };
                    let sudden = d > 20.0 * local_avg + 1e-9;
                    // A pole: the sign flips while the magnitude grows toward the gap from both sides.
                    let before = i
                        .checked_sub(2)
                        .map(|j| ys[j].abs())
                        .filter(|v| v.is_finite());
                    let after = ys.get(i + 1).map(|v| v.abs()).filter(|v| v.is_finite());
                    let pole = (prev < 0.0) != (y < 0.0)
                        && before.is_none_or(|b| prev.abs() >= b)
                        && after.is_none_or(|a| y.abs() >= a)
                        && prev.abs().min(y.abs()) > 2.0 * median_mag;
                    brk = sudden && d > 10.0 * median_delta || pole;
                }
            }
            Point {
                x,
                y,
                break_before: brk,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::mark_breaks;

    fn breaks(ys: &[f64]) -> Vec<usize> {
        let xs: Vec<f64> = (0..ys.len()).map(|i| i as f64).collect();
        mark_breaks(&xs, ys)
            .iter()
            .enumerate()
            .filter(|(_, p)| p.break_before)
            .map(|(i, _)| i)
            .collect()
    }

    #[test]
    fn a_pole_is_magnitude_growing_toward_the_gap_from_both_sides() {
        assert_eq!(
            breaks(&[1.0, 1.0, 1.0, 1.0, 10.0, -9.0, -2.0, -1.0, -1.0]),
            [5]
        );
    }

    #[test]
    fn a_sign_flip_that_keeps_growing_is_a_steep_crossing_not_a_pole() {
        assert!(breaks(&[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 10.0, -9.0, -20.0]).is_empty());
    }

    #[test]
    fn undefined_points_break_on_both_sides() {
        assert_eq!(breaks(&[1.0, 2.0, f64::NAN, 4.0, 5.0]), [2, 3]);
    }
}
