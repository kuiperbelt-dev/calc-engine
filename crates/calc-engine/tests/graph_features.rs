//! Roots, extrema, intersections and free parameters of plotted functions. Expected values are worked out by hand.

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

use calc_engine::{Context, Feature, FeatureKind, free_parameters};

/// Every function in `exprs` read in `ctx`.
fn features(exprs: &[&str], range: (f64, f64), n: usize, ctx: &Context) -> Vec<Feature> {
    let curves: Vec<(&str, &Context)> = exprs.iter().map(|e| (*e, ctx)).collect();
    calc_engine::features(&curves, range, n)
}

const RANGE: (f64, f64) = (-10.0, 10.0);

fn of_kind(fs: &[Feature], kind: FeatureKind) -> Vec<&Feature> {
    fs.iter().filter(|f| f.kind == kind).collect()
}

fn xs(fs: &[&Feature]) -> Vec<f64> {
    fs.iter().map(|f| f.x).collect()
}

fn assert_all_close(got: &[f64], want: &[f64], tol: f64) {
    assert_eq!(got.len(), want.len(), "got {got:?} want {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < tol, "got {got:?} want {want:?}");
    }
}

#[test]
fn the_roots_of_x_squared_minus_two_are_plus_and_minus_the_square_root_of_two() {
    let fs = features(&["x^2-2"], RANGE, 2000, &Context::new());
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_all_close(&xs(&roots), &[-SQRT_2, SQRT_2], 1e-8);
    assert!(roots.iter().all(|r| r.y == 0.0 && r.curve == 0));
}

#[test]
fn a_parabola_has_one_minimum_at_its_vertex() {
    let fs = features(&["x^2-2"], RANGE, 2000, &Context::new());
    let min = of_kind(&fs, FeatureKind::Minimum);
    assert_eq!(min.len(), 1);
    assert!(min[0].x.abs() < 1e-6 && (min[0].y + 2.0).abs() < 1e-9);
    assert!(of_kind(&fs, FeatureKind::Maximum).is_empty());
}

#[test]
fn sine_has_a_maximum_at_a_quarter_turn_and_a_minimum_at_three_quarters() {
    let fs = features(&["sin(x)"], (-4.0, 6.0), 2000, &Context::new());
    let max = of_kind(&fs, FeatureKind::Maximum);
    let min = of_kind(&fs, FeatureKind::Minimum);
    // Maximum at pi/2 = 1.5707963, minimum at -pi/2 and 3pi/2 = 4.7123890.
    assert_all_close(&xs(&max), &[FRAC_PI_2], 1e-6);
    assert_all_close(&xs(&min), &[-FRAC_PI_2, 3.0 * FRAC_PI_2], 1e-6);
    assert!((max[0].y - 1.0).abs() < 1e-9);
    assert!((min[0].y + 1.0).abs() < 1e-9);
}

#[test]
fn sine_crosses_zero_at_every_multiple_of_pi() {
    let fs = features(&["sin(x)"], (-4.0, 4.0), 2000, &Context::new());
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_all_close(&xs(&roots), &[-PI, 0.0, PI], 1e-8);
}

#[test]
fn a_function_that_only_touches_zero_still_has_a_root_there() {
    let fs = features(&["x^2"], RANGE, 2000, &Context::new());
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_eq!(roots.len(), 1);
    assert!(roots[0].x.abs() < 1e-6);
}

#[test]
fn sine_and_half_x_meet_at_zero_and_plus_minus_1_895494267() {
    let fs = features(&["sin(x)", "x/2"], RANGE, 2000, &Context::new());
    let meets = of_kind(&fs, FeatureKind::Intersection);
    assert_all_close(&xs(&meets), &[-1.895494267, 0.0, 1.895494267], 1e-8);
    // At 1.895494267 both are 0.9477471335.
    assert!((meets[2].y - 0.9477471335).abs() < 1e-8);
    assert_eq!((meets[2].curve, meets[2].other), (0, Some(1)));
}

#[test]
fn a_curve_laid_over_itself_has_no_intersections() {
    let fs = features(&["x", "x"], RANGE, 2000, &Context::new());
    assert!(of_kind(&fs, FeatureKind::Intersection).is_empty());
}

#[test]
fn the_poles_of_tangent_are_not_roots() {
    let fs = features(&["tan(x)"], (-5.0, 5.0), 2000, &Context::new());
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_all_close(&xs(&roots), &[-PI, 0.0, PI], 1e-8);
}

#[test]
fn one_over_x_and_one_over_x_squared_have_nothing_of_interest() {
    for e in ["1/x", "1/x^2"] {
        let fs = features(&[e], RANGE, 2000, &Context::new());
        assert!(fs.is_empty(), "{e}: {fs:?}");
    }
}

#[test]
fn a_jump_is_not_a_crossing() {
    let fs = features(&["floor(x)-0.5"], (-3.0, 3.0), 2000, &Context::new());
    assert!(of_kind(&fs, FeatureKind::Root).is_empty());
}

#[test]
fn a_pole_of_one_curve_is_not_an_intersection() {
    let fs = features(&["tan(x)", "0.3"], (-2.0, 2.0), 2000, &Context::new());
    let meets = of_kind(&fs, FeatureKind::Intersection);
    // tan(x) = 0.3 at atan(0.3) = 0.2914567945 only.
    assert_all_close(&xs(&meets), &[0.2914567945], 1e-8);
}

#[test]
fn an_empty_or_unreadable_function_is_skipped_and_the_others_keep_their_numbers() {
    let fs = features(&["x +", "", "x-1"], RANGE, 2000, &Context::new());
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_all_close(&xs(&roots), &[1.0], 1e-9);
    assert_eq!(roots[0].curve, 2);
}

#[test]
fn features_come_in_order_of_x() {
    let fs = features(&["sin(x)", "x^2-2"], RANGE, 2000, &Context::new());
    assert!(fs.windows(2).all(|w| w[0].x <= w[1].x));
}

#[test]
fn defined_names_are_constants_in_the_features_too() {
    let mut ctx = Context::new();
    ctx.define("a", "3").unwrap();
    let fs = features(&["x^2-a"], RANGE, 2000, &ctx);
    let roots = of_kind(&fs, FeatureKind::Root);
    assert_all_close(&xs(&roots), &[-1.732050808, 1.732050808], 1e-8);
}

#[test]
fn letters_other_than_x_are_parameters_in_order_of_appearance() {
    let ctx = Context::new();
    assert_eq!(free_parameters("a*sin(b*x)", &ctx), ["a", "b"]);
    assert_eq!(free_parameters("y = m*x + c", &ctx), ["m", "c"]);
    assert_eq!(free_parameters("a*x + a", &ctx), ["a"]);
}

#[test]
fn x_constants_functions_and_defined_names_are_not_parameters() {
    let mut ctx = Context::new();
    ctx.define("k", "2").unwrap();
    assert!(free_parameters("x^2 + e + pi + sin(x)", &ctx).is_empty());
    assert_eq!(free_parameters("k*x + a", &ctx), ["a"]);
    assert!(free_parameters("x +", &ctx).is_empty());
}

#[test]
fn each_function_has_its_own_names() {
    let (mut a, mut b) = (Context::new(), Context::new());
    a.define("k", "1").unwrap();
    b.define("k", "4").unwrap();
    // x - 1 and x - 4 have roots 1 and 4.
    let fs = calc_engine::features(&[("x-k", &a), ("x-k", &b)], RANGE, 2000);
    let roots: Vec<(usize, f64)> = fs.iter().map(|f| (f.curve, f.x)).collect();
    assert_eq!(roots.len(), 2);
    assert!(roots.iter().any(|r| r.0 == 0 && (r.1 - 1.0).abs() < 1e-9));
    assert!(roots.iter().any(|r| r.0 == 1 && (r.1 - 4.0).abs() < 1e-9));
}

#[test]
fn a_function_that_needs_the_full_engine_is_left_out() {
    // 50% is a percentage, which only the full engine reads: it plots, but is not searched.
    let fs = features(&["x*50%-1", "x-1"], RANGE, 2000, &Context::new());
    assert!(fs.iter().all(|f| f.curve == 1), "{fs:?}");
    assert!(!fs.is_empty());
}
