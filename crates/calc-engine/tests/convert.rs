mod common;
use calc_engine::{Context, ErrorKind, Rates, categories, convert, find_unit, parse_conversion};
use common::ctx;

fn value(amount: &str, from: &str, to: &str) -> f64 {
    value_in(&ctx(), amount, from, to)
}

fn value_in(ctx: &Context, amount: &str, from: &str, to: &str) -> f64 {
    let (_, f) = find_unit(from).unwrap_or_else(|| panic!("no unit {from}"));
    let (_, t) = find_unit(to).unwrap_or_else(|| panic!("no unit {to}"));
    convert(amount, f, t, ctx)
        .unwrap_or_else(|e| panic!("{amount} {from} to {to}: {e}"))
        .value
        .unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= b.abs() * 1e-6 + 1e-12
}

#[test]
fn every_unit_converts_to_and_from_every_other_in_its_category() {
    let mut ctx = ctx();
    let codes: Vec<(&str, f64)> = categories()
        .iter()
        .find(|c| c.id == "currency")
        .unwrap()
        .units
        .iter()
        .map(|u| (u.code, 2.0))
        .collect();
    ctx.set_rates(Rates::from_pairs("2026-12-18", &codes));
    for c in categories() {
        for a in c.units {
            for b in c.units {
                let answer = convert("3", a, b, &ctx);
                let answer = answer.unwrap_or_else(|e| panic!("{} to {}: {e}", a.code, b.code));
                assert!(answer.value.is_some(), "{} to {}", a.code, b.code);
            }
        }
    }
}

#[test]
fn known_factors_in_each_category() {
    for (amount, from, to, want) in [
        ("5", "mi", "km", 8.04672),
        ("1", "in", "cm", 2.54),
        ("2", "hectare", "m^2", 20000.0),
        ("1", "GiB", "MiB", 1024.0),
        ("1", "GB", "Mbit", 8000.0),
        ("1", "kWh", "MJ", 3.6),
        ("1", "kg", "lb", 2.2046226218),
        ("1", "atm", "mmHg", 760.0),
        ("100", "km/h", "mph", 62.1371192237),
        ("100", "°C", "°F", 212.0),
        ("-40", "°F", "°C", -40.0),
        ("0", "°C", "K", 273.15),
        ("2", "week", "h", 336.0),
        ("1", "gal", "L", 3.785411784),
        ("1", "turn", "°", 360.0),
        ("2*3", "ft", "in", 72.0),
    ] {
        let got = value(amount, from, to);
        assert!(
            close(got, want),
            "{amount} {from} to {to}: {got}, not {want}"
        );
    }
}

#[test]
fn fuel_economy_goes_both_ways_between_distance_per_fuel_and_fuel_per_distance() {
    assert!(close(value("8", "L/100km", "km/L"), 12.5));
    assert!(close(value("12.5", "km/L", "L/100km"), 8.0));
    // 100 km / 30 mi per gallon: 100 / 48.28032 * 3.785411784 litres.
    assert!(close(value("30", "mpg", "L/100km"), 7.840486111));
    assert!(close(value("30", "mpg", "km/L"), 12.75431122));
    assert!(close(value("7", "L/100km", "L/100km"), 7.0));
}

#[test]
fn money_uses_the_rates_and_fails_without_them() {
    let (_, usd) = find_unit("USD").unwrap();
    let (_, eur) = find_unit("EUR").unwrap();
    assert_eq!(
        convert("250", usd, eur, &Context::new()).unwrap_err().kind,
        ErrorKind::NoRates
    );
    let mut ctx = ctx();
    ctx.set_rates(Rates::from_pairs("2026-12-18", &[("USD", 1.25)]));
    let a = convert("250", usd, eur, &ctx).unwrap();
    assert_eq!(a.value, Some(200.0));
    assert_eq!(a.rates_date.as_deref(), Some("2026-12-18"));
}

#[test]
fn a_typed_line_is_read_as_a_conversion_of_listed_units() {
    let read = |line: &str| {
        parse_conversion(line).map(|c| (c.category.id, c.amount, c.from.code, c.to.code))
    };
    assert_eq!(
        read("250 USD to EUR"),
        Some(("currency", "250".into(), "USD", "EUR"))
    );
    assert_eq!(read("5 mi to km"), Some(("length", "5".into(), "mi", "km")));
    assert_eq!(read("5mi in km"), Some(("length", "5".into(), "mi", "km")));
    assert_eq!(
        read("2.4 meters to feet"),
        Some(("length", "2.4".into(), "m", "ft"))
    );
    assert_eq!(read("3 ft to in"), Some(("length", "3".into(), "ft", "in")));
    assert_eq!(
        read("12 in to cm"),
        Some(("length", "12".into(), "in", "cm"))
    );
    assert_eq!(
        read("2*3 kg to lb"),
        Some(("mass", "2*3".into(), "kg", "lb"))
    );
    assert_eq!(
        read("10 usd in gbp"),
        Some(("currency", "10".into(), "USD", "GBP"))
    );
    assert_eq!(
        read("-40 °F to °C"),
        Some(("temperature", "-40".into(), "°F", "°C"))
    );
    assert_eq!(
        read("1,000 km to mi"),
        Some(("length", "1,000".into(), "km", "mi"))
    );
    assert_eq!(
        read("1.5e3 m to km"),
        Some(("length", "1.5e3".into(), "m", "km"))
    );
    assert_eq!(read("5 GB to Mb"), Some(("data", "5".into(), "GB", "Mbit")));
    assert_eq!(read("5 MPH to km/h").unwrap().2, "mph");
    // Units from two categories, no unit, or no target are not one.
    assert_eq!(read("5 km to kg"), None);
    assert_eq!(read("5 to km"), None);
    assert_eq!(read("5 km"), None);
    assert_eq!(read("2 + 2"), None);
}

#[test]
fn a_line_whose_amount_has_a_unit_of_its_own_is_not_one() {
    for line in [
        "2 km + 3 km to mi",
        "5 ft 6 in to cm",
        "5'6\" to cm",
        "10 °C + 5 °C to °F",
    ] {
        assert_eq!(parse_conversion(line), None, "{line}");
    }
}

#[test]
fn milli_and_mega_are_not_taken_for_each_other() {
    // Millijoules, megagrams and megameters are not in the catalog.
    for line in [
        "5 mJ to J",
        "5 Mg to kg",
        "5 Mm to km",
        "5 Ms to s",
        "5 ML to L",
    ] {
        assert_eq!(parse_conversion(line), None, "{line}");
    }
    assert_eq!(find_unit("MM").unwrap().1.code, "mm");
    assert_eq!(find_unit("mb").unwrap().1.code, "MB");
    assert_eq!(find_unit("Mi").unwrap().1.code, "mi");
}
