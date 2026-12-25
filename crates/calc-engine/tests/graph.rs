mod common;
use calc_engine::{Angle, ErrorKind, sample};
use common::ctx;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + b.abs())
}

#[test]
fn samples_include_both_ends_and_are_evenly_spaced() {
    let pts = sample("x^2", (-2.0, 2.0), 5, &ctx()).unwrap();
    let xs: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    assert_eq!(xs, [-2.0, -1.0, 0.0, 1.0, 2.0]);
    assert_eq!(ys, [4.0, 1.0, 0.0, 1.0, 4.0]);
    assert!(pts.iter().all(|p| !p.break_before));
}

#[test]
fn precedence_powers_and_implicit_multiplication() {
    let y = |e: &str, x: f64| sample(e, (x, x + 1.0), 2, &ctx()).unwrap()[0].y;
    assert_eq!(y("2x + 1", 3.0), 7.0);
    assert_eq!(y("-x^2", 3.0), -9.0);
    assert_eq!(y("2^3^2", 0.0), 512.0);
    assert_eq!(y("x(x+1)", 3.0), 12.0);
    assert_eq!(y("2^-1", 0.0), 0.5);
    assert_eq!(y("10 - x - 1", 3.0), 6.0);
    assert!(close(
        y("sin(x)/x + x^2", 2.0),
        0.9092974268256817 / 2.0 + 4.0
    ));
    assert!(close(y("2 pi", 0.0), std::f64::consts::TAU));
    assert_eq!(y("y = x*2", 4.0), 8.0);
    assert_eq!(y("f(x) = x*3", 4.0), 12.0);
    assert_eq!(y("max(x, 2)", 1.0), 2.0);
}

#[test]
fn degree_mode_applies_to_trig() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = Angle::Degrees;
    c.set_options(o);
    let pts = sample("sin(x)", (0.0, 90.0), 3, &c).unwrap();
    assert!(close(pts[1].y, 2f64.sqrt() / 2.0) && close(pts[2].y, 1.0));
}

#[test]
fn gradian_mode_applies_to_trig() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = Angle::Gradians;
    c.set_options(o);
    let pts = sample("sin(x)", (0.0, 100.0), 3, &c).unwrap();
    assert!(close(pts[1].y, 2f64.sqrt() / 2.0) && close(pts[2].y, 1.0));
}

#[test]
fn defined_names_are_constants() {
    let mut c = ctx();
    c.define("k", "3").unwrap();
    assert_eq!(sample("k*x", (1.0, 2.0), 2, &c).unwrap()[1].y, 6.0);
}

#[test]
fn undefined_regions_are_nan_with_a_break() {
    let pts = sample("sqrt(x)", (-2.0, 2.0), 5, &ctx()).unwrap();
    assert!(pts[0].y.is_nan() && pts[1].y.is_nan());
    assert_eq!(pts[2].y, 0.0);
    // The line starts again at the first defined point.
    assert!(pts[2].break_before && !pts[3].break_before);
}

#[test]
fn asymptotes_break_the_line() {
    // 1/x across zero: the grid has no sample at 0 (n even), so only the jump marks it.
    let pts = sample("1/x", (-1.0, 1.0), 100, &ctx()).unwrap();
    let breaks: Vec<usize> = pts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.break_before)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(breaks, [50]);
    // tan over (0, 2 pi) jumps at pi/2 and 3 pi/2.
    let pts = sample("tan(x)", (0.1, 6.2), 500, &ctx()).unwrap();
    let xs: Vec<f64> = pts.iter().filter(|p| p.break_before).map(|p| p.x).collect();
    assert_eq!(xs.len(), 2);
    assert!((xs[0] - std::f64::consts::FRAC_PI_2).abs() < 0.02, "{xs:?}");
    assert!(
        (xs[1] - 3.0 * std::f64::consts::FRAC_PI_2).abs() < 0.02,
        "{xs:?}"
    );
}

#[test]
fn smooth_steep_curves_are_not_broken() {
    for e in ["x^3", "exp(x)", "sin(10x)", "x^6 - 3x^2", "1/(x^2+0.1)"] {
        let pts = sample(e, (-3.0, 3.0), 400, &ctx()).unwrap();
        assert!(pts.iter().all(|p| !p.break_before), "{e}");
    }
}

#[test]
fn floor_samples_are_exact() {
    let pts = sample("floor(x)", (-2.5, 2.5), 11, &ctx()).unwrap();
    let ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    assert_eq!(
        ys,
        [-3.0, -2.0, -2.0, -1.0, -1.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0]
    );
}

#[test]
fn expressions_the_compiler_does_not_know_use_the_engine() {
    let pts = sample("x^2 + 3 m", (1.0, 3.0), 3, &ctx());
    // Mixed dimensions are an error at every point, reported from the engine.
    assert!(pts.is_err() || pts.unwrap().iter().all(|p| p.y.is_nan()));
    let pts = sample("x + 10%", (1.0, 3.0), 3, &ctx()).unwrap();
    assert!(close(pts[0].y, 1.1) && close(pts[2].y, 3.3));
}

#[test]
fn bad_input_is_an_error() {
    assert_eq!(
        sample("x +", (0.0, 1.0), 10, &ctx()).unwrap_err().kind,
        ErrorKind::Syntax
    );
    assert_eq!(
        sample("foo + x", (0.0, 1.0), 10, &ctx()).unwrap_err().kind,
        ErrorKind::UnknownName
    );
    assert!(sample("x", (1.0, 0.0), 10, &ctx()).is_err());
    assert!(sample("x", (0.0, 1.0), 1, &ctx()).is_err());
    assert!(sample("x", (0.0, f64::INFINITY), 10, &ctx()).is_err());
}

#[test]
fn graphs_read_numbers_in_the_locale_and_keep_their_own_points_plain() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.locale = calc_engine::Locale::de_de();
    c.set_options(o);
    // x = 0, 0.5, 1, 1.5, 2: the point 12.345 must not be read as a grouping.
    let pts = sample("2,5 * x + 1", (0.0, 2.0), 5, &c).unwrap();
    let ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    assert_eq!(ys, [1.0, 2.25, 3.5, 4.75, 6.0]);
    let pts = sample("12,345% * x", (12.345, 12.345 + 1.0), 2, &c).unwrap();
    // 12.345% = 0.12345; times 12.345 = 1.52399... and times 13.345 = 1.64745...
    assert!((pts[0].y - 0.12345 * 12.345).abs() < 1e-9, "{}", pts[0].y);
    assert!((pts[1].y - 0.12345 * 13.345).abs() < 1e-9, "{}", pts[1].y);
}

#[test]
fn a_percentage_plots_as_the_number_it_stands_for() {
    let pts = sample("x%", (0.0, 50.0), 3, &ctx()).unwrap();
    let ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    assert_eq!(ys, [0.0, 0.25, 0.5]);
}
