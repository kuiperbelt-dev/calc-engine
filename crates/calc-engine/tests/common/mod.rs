#![allow(dead_code)]
use calc_engine::{Context, Options, Rates};
use std::time::Duration;

/// Rates written by hand: per 1 EUR.
pub fn rates() -> Rates {
    Rates::from_pairs(
        "2026-12-17",
        &[("USD", 1.25), ("GBP", 0.8), ("JPY", 160.0), ("DKK", 7.5)],
    )
}

/// A context for 2026-12-21 (a Monday) with a patient time limit and plain separators.
pub fn ctx() -> Context {
    let o = Options {
        time_limit: Some(Duration::from_secs(10)),
        locale: calc_engine::Locale::plain(),
        ..Options::default()
    };
    let mut c = Context::with_options(o);
    c.set_rates(rates());
    c.set_today(2026, 12, 21).unwrap();
    c
}

pub fn text(expr: &str) -> String {
    match calc_engine::evaluate(expr, &ctx()) {
        Ok(a) => a.text,
        Err(e) => panic!("{expr:?} failed: {e}"),
    }
}
