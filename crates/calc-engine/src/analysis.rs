//! Points of interest of plotted functions: roots, local extrema and intersections, found numerically, and the
//! free letters of a function that a slider can drive.

use crate::context::Context;
use crate::fexpr::T;
use crate::graph::Compiled;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureKind {
    /// The function crosses or touches zero.
    Root,
    Minimum,
    Maximum,
    /// Two functions have the same value.
    Intersection,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feature {
    pub kind: FeatureKind,
    pub x: f64,
    pub y: f64,
    /// The function (index into the list given to `features`); for an intersection the first of the two.
    pub curve: usize,
    /// The second function of an intersection.
    pub other: Option<usize>,
}

/// Bisection stops when the bracket is this narrow relative to x.
const X_TOLERANCE: f64 = 1e-14;
/// A minimum this close to zero counts as a root where the curve only touches the axis.
const TOUCH_TOLERANCE: f64 = 1e-9;

/// Roots, local extrema and intersections of the functions in `range`, from `n` samples per function, ordered by x.
/// Each function comes with the context that defines its names and angle unit. Functions that are empty or cannot
/// be read, or that need the full engine (units, percent, dates), are skipped; the others keep their positions in
/// `curves`.
pub fn features(curves: &[(&str, &Context)], range: (f64, f64), n: usize) -> Vec<Feature> {
    let (lo, hi) = range;
    if n < 3 || !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return Vec::new();
    }
    let grid: Vec<f64> = (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
        .collect();
    let funcs: Vec<Option<(Compiled, Vec<f64>)>> = curves
        .iter()
        .map(|(e, ctx)| {
            if e.trim().is_empty() {
                return None;
            }
            let f = Compiled::new(e, ctx).ok()?;
            // Units, percent and dates go through the full engine point by point: too slow to search.
            if !f.is_fast() {
                return None;
            }
            let ys = f.values(&grid).ok()?;
            Some((f, ys))
        })
        .collect();
    let mut out = Vec::new();
    for (i, f) in funcs.iter().enumerate() {
        let Some((f, ys)) = f else { continue };
        let mut roots = roots_of(&grid, ys, &|x| f.at(x));
        for m in extrema_of(&grid, ys, &|x| f.at(x)) {
            if m.1.abs() < TOUCH_TOLERANCE {
                roots.push(m.0);
            }
            out.push(Feature {
                kind: if m.2 {
                    FeatureKind::Maximum
                } else {
                    FeatureKind::Minimum
                },
                x: m.0,
                y: m.1,
                curve: i,
                other: None,
            });
        }
        roots.sort_by(f64::total_cmp);
        roots.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        out.extend(roots.into_iter().map(|x| Feature {
            kind: FeatureKind::Root,
            x,
            y: 0.0,
            curve: i,
            other: None,
        }));
    }
    for (i, a) in funcs.iter().enumerate() {
        let Some((fa, ya)) = a else { continue };
        for (j, b) in funcs.iter().enumerate().skip(i + 1) {
            let Some((fb, yb)) = b else { continue };
            let diff: Vec<f64> = ya.iter().zip(yb).map(|(a, b)| a - b).collect();
            for x in roots_of(&grid, &diff, &|x| fa.at(x) - fb.at(x)) {
                out.push(Feature {
                    kind: FeatureKind::Intersection,
                    x,
                    y: fa.at(x),
                    curve: i,
                    other: Some(j),
                });
            }
        }
    }
    out.sort_by(|a, b| a.x.total_cmp(&b.x));
    out
}

/// Where `g` is zero, given its samples `ys` on `xs`: each sign change between neighbors is narrowed by bisection.
/// A change across a pole or a jump is not a root: there the value does not shrink as the bracket does.
fn roots_of(xs: &[f64], ys: &[f64], g: &dyn Fn(f64) -> f64) -> Vec<f64> {
    let mut roots = Vec::new();
    for i in 0..xs.len() {
        let y = ys[i];
        if y == 0.0 {
            // A run of zeros is a stretch where the function is zero (or two curves are the same), not a point.
            let alone = [i.checked_sub(1), Some(i + 1)]
                .iter()
                .flatten()
                .all(|&j| ys.get(j).is_none_or(|v| *v != 0.0));
            if alone {
                roots.push(xs[i]);
            }
            continue;
        }
        if i == 0 || !y.is_finite() || !ys[i - 1].is_finite() || ys[i - 1] == 0.0 {
            continue;
        }
        if (ys[i - 1] < 0.0) == (y < 0.0) {
            continue;
        }
        let (mut a, mut b) = (xs[i - 1], xs[i]);
        let (mut ga, gb) = (ys[i - 1], y);
        let bracket = ga.abs().min(gb.abs());
        for _ in 0..200 {
            let m = a + (b - a) / 2.0;
            let gm = g(m);
            if !gm.is_finite() {
                break;
            }
            if gm == 0.0 {
                a = m;
                b = m;
                break;
            }
            if (gm < 0.0) == (ga < 0.0) {
                a = m;
                ga = gm;
            } else {
                b = m;
            }
            if (b - a).abs() <= X_TOLERANCE * a.abs().max(1.0) {
                break;
            }
        }
        let x = a + (b - a) / 2.0;
        if g(x).abs() <= 1e-9 + 1e-6 * bracket {
            roots.push(x);
        }
    }
    roots
}

/// Local extrema of `f` as (x, y, is_maximum), found where a sample is above or below both neighbors
/// and refined by golden-section search between those neighbors.
fn extrema_of(xs: &[f64], ys: &[f64], f: &dyn Fn(f64) -> f64) -> Vec<(f64, f64, bool)> {
    let mut out = Vec::new();
    for i in 1..xs.len().saturating_sub(1) {
        let (p, y, q) = (ys[i - 1], ys[i], ys[i + 1]);
        if !(p.is_finite() && y.is_finite() && q.is_finite()) {
            continue;
        }
        // Strict on one side only, so two equal samples straddling a peak give one extremum.
        let is_max = y > p && y >= q;
        if !(is_max || (y < p && y <= q)) {
            continue;
        }
        let sign = if is_max { 1.0 } else { -1.0 };
        let (mut a, mut b) = (xs[i - 1], xs[i + 1]);
        let phi = (5f64.sqrt() - 1.0) / 2.0;
        let (mut c, mut d) = (b - phi * (b - a), a + phi * (b - a));
        let (mut fc, mut fd) = (sign * f(c), sign * f(d));
        for _ in 0..100 {
            if fc.is_nan() || fd.is_nan() {
                break;
            }
            if fc > fd {
                b = d;
                d = c;
                fd = fc;
                c = b - phi * (b - a);
                fc = sign * f(c);
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + phi * (b - a);
                fd = sign * f(d);
            }
            if (b - a).abs() <= 1e-12 * a.abs().max(1.0) {
                break;
            }
        }
        let x = a + (b - a) / 2.0;
        let fx = f(x);
        // Near a pole the search runs off to ever larger values; a real extremum is only a little beyond its sample.
        if fx.is_finite() && (fx - y).abs() <= (y - p).abs() + (y - q).abs() {
            out.push((x, fx, is_max));
        }
    }
    out
}

/// The letters other than `x` that a function uses and nothing defines: the parameters a slider can drive,
/// in order of first use. `e`, `pi` and names defined in `ctx` are not parameters.
pub fn free_parameters(expr: &str, ctx: &Context) -> Vec<String> {
    let typed = crate::graph::strip_function_head(expr);
    let Some(tokens) = crate::fexpr::lex(typed) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for t in tokens {
        if let T::Id(name) = t {
            let mut chars = name.chars();
            let single = chars.next().is_some_and(|c| c.is_alphabetic()) && chars.next().is_none();
            if single
                && name != "x"
                && name != "e"
                && name != "π"
                && !ctx.vars.contains_key(&name)
                && !out.contains(&name)
            {
                out.push(name);
            }
        }
    }
    out
}
