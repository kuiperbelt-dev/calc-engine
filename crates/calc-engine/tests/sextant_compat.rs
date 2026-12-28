//! Sextant's answers today come from fend-core with its own rules. These are the cases from its test suite
//! (sextant-answers/src/calc.rs), expected values copied by hand, run through this engine with the quick-answer
//! settings: six significant digits and Sextant's rate table.

use calc_engine::{Context, Locale, Options, Rates, evaluate};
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
fn units_and_currencies_named_in_words_are_read() {
    let a = evaluate("100 usd to eur", &quick()).unwrap();
    assert_eq!(a.text, "90.91 EUR");
    assert_eq!(a.rates_date.as_deref(), Some("2026-12-17"));
    assert_eq!(value("300 krone in euros"), "40.2145 euros");
    assert_eq!(value("5 miles in km"), "8.04672 km");
    assert_eq!(value("340K in F"), "152.33 °F");
}

#[test]
fn parses_the_ecb_feed() {
    // One unreadable rate leaves out that currency only.
    let xml = "<?xml version='1.0'?><gesmes:Envelope><Cube><Cube time='2026-12-17'>\
        <Cube currency='USD' rate='1.0432'/><Cube currency='XXX' rate='n/a'/>\
        <Cube currency='JPY' rate='160.5'/></Cube></Cube></gesmes:Envelope>";
    let rates = Rates::from_ecb_xml(xml).unwrap();
    assert_eq!(rates.date(), "2026-12-17");
    let mut c = quick();
    c.set_rates(rates);
    assert_eq!(evaluate("1605 jpy to eur", &c).unwrap().text, "10 EUR");
    assert!(evaluate("1 EUR to XXX", &c).is_err());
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
