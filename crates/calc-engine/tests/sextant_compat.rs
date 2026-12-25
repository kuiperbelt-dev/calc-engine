//! Sextant's answers today come from fend-core with its own rules. These are the cases from its test suite
//! (sextant-answers/src/calc.rs), expected values copied by hand, run through this engine with the quick-answer
//! settings: six significant digits and Sextant's rate table.

use calc_engine::{Context, ErrorKind, Locale, Options, Rates, evaluate};
use std::time::Duration;

fn quick() -> Context {
    let o = Options {
        digits: 6,
        locale: Locale::plain(),
        time_limit: Some(Duration::from_secs(10)),
        ..Options::default()
    };
    let mut c = Context::with_options(o);
    c.set_rates(Rates::from_pairs(
        "2026-12-17",
        &[("USD", 1.10), ("JPY", 160.0), ("DKK", 7.46), ("GBP", 0.85)],
    ));
    c
}

fn value(q: &str) -> String {
    evaluate(q, &quick())
        .unwrap_or_else(|e| panic!("{q:?}: {e}"))
        .text
}

#[test]
fn math_is_exact_where_it_can_be() {
    assert_eq!(value("(17.5*3)^2/7"), "393.75");
    assert_eq!(value("15% of 85"), "12.75");
    assert_eq!(value("sqrt(144)"), "12");
    assert_eq!(value("2^64"), "18446744073709551616");
}

#[test]
fn unit_conversions() {
    assert_eq!(value("5 miles in km"), "8.04672 km");
    assert_eq!(value("32 ft to meters"), "9.7536 meters");
    assert_eq!(value("340K in F"), "152.33 °F");
}

#[test]
fn approximate_results_round_to_six_digits() {
    assert_eq!(value("98.8 F to C"), "37.1111 °C");
    assert_eq!(value("1/3"), "0.333333");
}

#[test]
fn currency_uses_the_given_rates_and_names_their_date() {
    let a = evaluate("100 usd to eur", &quick()).unwrap();
    assert_eq!(a.text, "90.91 EUR");
    assert_eq!(a.rates_date.as_deref(), Some("2026-12-17"));
    assert_eq!(value("300 krone in euros"), "40.2145 euros");
    assert_eq!(value("300 DKK in EUR"), "40.21 EUR");
    assert_eq!(value("€50 in usd"), "55 USD");
    assert_eq!(
        evaluate("5 miles in km", &quick()).unwrap().rates_date,
        None
    );
}

#[test]
fn parses_the_ecb_feed() {
    let xml = "<?xml version='1.0'?><gesmes:Envelope><Cube><Cube time='2026-12-17'>\
        <Cube currency='USD' rate='1.0432'/><Cube currency='JPY' rate='160.5'/></Cube></Cube></gesmes:Envelope>";
    let rates = Rates::from_ecb_xml(xml).unwrap();
    assert_eq!(rates.date(), "2026-12-17");
    let mut c = quick();
    c.set_rates(rates);
    assert_eq!(evaluate("1605 jpy to eur", &c).unwrap().text, "10 EUR");
    assert!(Rates::from_ecb_xml("<html>nope</html>").is_none());
}

#[test]
fn non_math_is_an_error() {
    for q in [
        "firef",
        "sextant launcher",
        "2 +",
        "previewer.rs",
        "hello",
        "",
        "   ",
    ] {
        assert!(evaluate(q, &quick()).is_err(), "{q:?}");
    }
}

#[test]
fn runaway_inputs_time_out_on_a_short_limit() {
    let mut c = quick();
    let mut o = c.options().clone();
    o.time_limit = Some(Duration::from_millis(2));
    c.set_options(o);
    for q in ["10^10^10", "9^9^9", "100000!"] {
        assert_eq!(
            evaluate(q, &c).unwrap_err().kind,
            ErrorKind::Timeout,
            "{q:?}"
        );
    }
}

#[test]
fn tiny_and_huge_approximations_use_scientific_notation() {
    // 1e-30 / 3 = 3.33333e-31, written with six significant digits.
    assert_eq!(value("1e-30/3"), "3.33333e-31");
    // 1 nm / 1 light year = 1e-9 / 9.4607304725808e15 = 1.057e-25 (trailing zeros are not written).
    assert_eq!(value("1 nm to light years"), "1.057e-25 light_years");
}

#[test]
fn variables_do_not_persist_between_queries() {
    let c = quick();
    assert_eq!(evaluate("x = 5", &c).unwrap().text, "5");
    assert_eq!(
        evaluate("x + 1", &c).unwrap_err().kind,
        ErrorKind::UnknownName
    );
}

#[test]
fn one_unreadable_rate_leaves_out_that_currency_only() {
    let xml = "<Cube time='2026-12-17'><Cube currency='USD' rate='1.25'/><Cube currency='XXX' rate='n/a'/>\
               <Cube currency='GBP' rate='0.8'/></Cube>";
    let rates = Rates::from_ecb_xml(xml).unwrap();
    let c = {
        let mut c = calc_engine::Context::new();
        c.set_rates(rates);
        c
    };
    assert_eq!(
        calc_engine::evaluate("10 EUR to GBP", &c).unwrap().text,
        "8 GBP"
    );
    assert_eq!(
        calc_engine::evaluate("5 USD to EUR", &c).unwrap().text,
        "4 EUR"
    );
    assert!(calc_engine::evaluate("1 EUR to XXX", &c).is_err());
}
