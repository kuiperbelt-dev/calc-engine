mod common;
use calc_engine::{Angle, Context, ErrorKind, Kind, Locale, Notation, evaluate};
use common::{ctx, text};

#[test]
fn arithmetic_follows_precedence_and_associativity() {
    assert_eq!(text("2+3*4"), "14");
    assert_eq!(text("(2+3)*4"), "20");
    assert_eq!(text("2^3^2"), "512");
    assert_eq!(text("-2^2"), "-4");
    assert_eq!(text("10/4"), "2.5");
    assert_eq!(text("3(4+1)"), "15");
    assert_eq!(text("7 mod 3"), "1");
}

#[test]
fn decimals_and_fractions_are_exact() {
    assert_eq!(text("0.1+0.2"), "0.3");
    assert_eq!(text("1/3+1/3+1/3"), "1");
    assert_eq!(text("sqrt(2)*sqrt(2)"), "2");
    let a = evaluate("1/3", &ctx()).unwrap();
    assert!(a.approximate);
    assert_eq!(a.exact.as_deref(), Some("1/3"));
    assert_eq!(a.text, "0.3333333333");
}

#[test]
fn big_numbers_keep_every_digit() {
    assert_eq!(text("2^100"), "1267650600228229401496703205376");
    assert_eq!(text("25!"), "15511210043330985984000000");
    assert_eq!(text("123456789 * 987654321"), "121932631112635269");
    let a = evaluate("2^100", &ctx()).unwrap();
    assert_eq!(a.exact.as_deref(), Some("1267650600228229401496703205376"));
    assert!(!a.approximate);
    assert_eq!(a.value, Some(1.2676506002282294e30));
}

#[test]
fn scientific_input_and_output() {
    assert_eq!(text("1e3 + 2.5e-1"), "1000.25");
    assert_eq!(text("6.022e23 * 2"), "1204400000000000000000000");
    let mut c = ctx();
    let mut o = c.options().clone();
    o.notation = Notation::Scientific;
    c.set_options(o.clone());
    assert_eq!(evaluate("6.022e23 * 2", &c).unwrap().text, "1.2044e24");
    assert_eq!(evaluate("3e-5 * 2", &c).unwrap().text, "6e-5");
    o.notation = Notation::Engineering;
    c.set_options(o);
    assert_eq!(evaluate("12345 m", &c).unwrap().text, "12.345e3 m");
    assert_eq!(evaluate("0.00006", &c).unwrap().text, "60e-6");
}

#[test]
fn approximate_results_use_the_digits_option_and_switch_to_scientific_at_the_extremes() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.digits = 6;
    c.set_options(o);
    assert_eq!(evaluate("1/3", &c).unwrap().text, "0.333333");
    assert_eq!(evaluate("98.8 F to C", &c).unwrap().text, "37.1111 °C");
    assert_eq!(evaluate("1e-30/3", &c).unwrap().text, "3.33333e-31");
    assert_eq!(
        evaluate("1 nm to light years", &c).unwrap().text,
        "1.057e-25 light_years"
    );
    let mut o = c.options().clone();
    o.digits = 20;
    c.set_options(o);
    assert_eq!(evaluate("2/3", &c).unwrap().text, "0.66666666666666666667");
}

#[test]
fn functions_and_constants() {
    assert_eq!(text("sqrt(16)"), "4");
    assert_eq!(text("sin(30 degrees)"), "0.5");
    assert_eq!(text("abs(-5)"), "5");
    assert_eq!(text("round(2.5)"), "3");
    assert_eq!(text("floor(-1.5)"), "-2");
    assert_eq!(text("log10(1000)"), "3");
    assert_eq!(text("pi"), "3.141592654");
    assert_eq!(text("2 pi"), "6.283185307");
    assert_eq!(text("c"), "299792458 m / s");
}

#[test]
fn angle_mode_changes_how_trig_reads_numbers() {
    assert_eq!(text("sin(pi/2)"), "1");
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = Angle::Degrees;
    c.set_options(o);
    assert_eq!(evaluate("sin(30)", &c).unwrap().text, "0.5");
    assert_eq!(evaluate("cos(60) + sin(90)", &c).unwrap().text, "1.5");
    let a = evaluate("asin(0.5)", &c).unwrap();
    assert_eq!(a.text, "30 degrees");
    assert_eq!(a.unit.as_deref(), Some("degrees"));
}

#[test]
fn gradian_mode_reads_a_right_angle_as_one_hundred() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = Angle::Gradians;
    c.set_options(o);
    assert_eq!(evaluate("sin(100)", &c).unwrap().text, "1");
    assert_eq!(evaluate("cos(200)", &c).unwrap().text, "-1");
    assert_eq!(evaluate("sin(50) * 2", &c).unwrap().text, "1.414213562");
    let a = evaluate("asin(0.5)", &c).unwrap();
    assert_eq!(a.text, "33.33333333 gradians");
    assert_eq!(a.unit.as_deref(), Some("gradians"));
}

#[test]
fn units_convert() {
    for (expr, want) in [
        ("5 ft in cm", "152.4 cm"),
        ("60 mph to km/h", "96.56064 km / h"),
        ("1 GiB to MiB", "1024 MiB"),
        ("3 hours + 20 minutes to minutes", "200 minutes"),
        ("100 celsius to fahrenheit", "212 fahrenheit"),
        ("12 in to ft", "1 ft"),
        ("2 ft + 3 in to inches", "27 inches"),
        ("0 degC to K", "273.15 K"),
        ("1 acre to m^2", "4046.8564224 m^2"),
    ] {
        assert_eq!(text(expr), want, "{expr}");
    }
    let a = evaluate("5 ft in cm", &ctx()).unwrap();
    assert_eq!(
        (a.kind, a.value, a.unit.as_deref()),
        (Kind::Quantity, Some(152.4), Some("cm"))
    );
}

#[test]
fn dates_come_from_the_contexts_today() {
    assert_eq!(text("today + 3 weeks"), "Monday, 11 January 2027");
    assert_eq!(text("tomorrow"), "Tuesday, 22 December 2026");
    assert_eq!(text("2026-03-01 - 1 day"), "Saturday, 28 February 2026");
    assert_eq!(text("2027-01-31 + 1 month"), "Sunday, 28 February 2027");
    assert_eq!(text("2027-01-01 - 2026-12-25"), "7 days");
    assert_eq!(text("Jan 12 2027 - today"), "22 days");
    let a = evaluate("today + 3 weeks", &ctx()).unwrap();
    assert_eq!(
        (a.kind, a.iso_date.as_deref(), a.value),
        (Kind::Date, Some("2027-01-11"), None)
    );
}

#[test]
fn percentages_follow_receipt_rules() {
    assert_eq!(text("20% of 80"), "16");
    assert_eq!(text("80 + 15%"), "92");
    assert_eq!(text("200 - 10%"), "180");
    assert_eq!(text("100 + 10% + 5%"), "115.5");
    assert_eq!(text("50 as a % of 200"), "25%");
    assert_eq!(text("15%"), "15%");
}

#[test]
fn currency_uses_the_given_rates() {
    assert_eq!(text("100 USD to EUR"), "80 EUR");
    assert_eq!(text("50 EUR to USD"), "62.50 USD");
    assert_eq!(text("$20 to EUR"), "16 EUR");
    assert_eq!(text("100 GBP to USD"), "156.25 USD");
    assert_eq!(text("1,605 jpy to eur"), "10.03 EUR");
    let a = evaluate("100 USD to EUR", &ctx()).unwrap();
    assert_eq!(a.rates_date.as_deref(), Some("2026-12-17"));
    assert_eq!(evaluate("5 km to m", &ctx()).unwrap().rates_date, None);
}

#[test]
fn currency_without_rates_says_so() {
    let c = Context::new();
    let e = evaluate("100 USD to EUR", &c).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoRates);
}

#[test]
fn locale_changes_separators_and_not_the_value() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.locale = Locale::de_de();
    c.set_options(o);
    let a = evaluate("1234567.891 + 0", &c).unwrap();
    assert_eq!(a.text, "1.234.567,891");
    assert_eq!(a.value, Some(1234567.891));
    assert_eq!(a.plain_text(c.options()), "1234567.891");
    o_us(&mut c);
    assert_eq!(
        evaluate("1234567.891 m", &c).unwrap().text,
        "1,234,567.891 m"
    );
}

fn o_us(c: &mut Context) {
    let mut o = c.options().clone();
    o.locale = Locale::en_us();
    c.set_options(o);
}

#[test]
fn variables_come_from_the_context() {
    let mut c = ctx();
    assert_eq!(c.define("rent", "1200").unwrap().text, "1200");
    assert_eq!(evaluate("rent * 12", &c).unwrap().text, "14400");
    c.define("third", "1/3").unwrap();
    assert_eq!(evaluate("third * 3", &c).unwrap().text, "1");
    c.define("when", "today + 1 week").unwrap();
    assert_eq!(
        evaluate("when + 1 day", &c).unwrap().text,
        "Tuesday, 29 December 2026"
    );
    c.define("today", "5").unwrap();
    assert_eq!(evaluate("today + 1", &c).unwrap().text, "6");
    assert_eq!(
        c.define("not a name", "1").unwrap_err().kind,
        ErrorKind::Syntax
    );
    assert_eq!(
        evaluate("rent2", &c).unwrap_err().kind,
        ErrorKind::UnknownName
    );
}

#[test]
fn context_is_not_changed_by_evaluating() {
    let c = ctx();
    assert_eq!(evaluate("x = 5", &c).unwrap().text, "5");
    assert_eq!(
        evaluate("x + 1", &c).unwrap_err().kind,
        ErrorKind::UnknownName
    );
}

#[test]
fn errors_say_what_and_where() {
    let c = ctx();
    let e = evaluate("(2+3", &c).unwrap_err();
    assert_eq!((e.kind, e.span), (ErrorKind::Syntax, Some(0..1)));
    let e = evaluate("2+", &c).unwrap_err();
    assert_eq!((e.kind, e.span), (ErrorKind::Syntax, Some(1..2)));
    let e = evaluate("3 + foo * 2", &c).unwrap_err();
    assert_eq!((e.kind, e.span), (ErrorKind::UnknownName, Some(4..7)));
    assert_eq!(evaluate("1/0", &c).unwrap_err().kind, ErrorKind::Math);
    assert_eq!(evaluate("5 m + 3 s", &c).unwrap_err().kind, ErrorKind::Math);
    assert_eq!(evaluate("", &c).unwrap_err().kind, ErrorKind::NotMath);
    assert_eq!(evaluate("   ", &c).unwrap_err().kind, ErrorKind::NotMath);
}

#[test]
fn runaway_input_times_out() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.time_limit = Some(std::time::Duration::from_millis(5));
    c.set_options(o);
    for q in ["10^10^10", "9^9^9", "100000!"] {
        assert_eq!(evaluate(q, &c).unwrap_err().kind, ErrorKind::Timeout, "{q}");
    }
}

#[test]
fn hex_and_percent_kinds() {
    let a = evaluate("0xff + 1", &ctx()).unwrap();
    assert_eq!((a.kind, a.value), (Kind::Number, Some(256.0)));
    assert_eq!(a.text, "0x100");
    let p = evaluate("15%", &ctx()).unwrap();
    assert_eq!(
        (p.kind, p.unit.as_deref(), p.value),
        (Kind::Number, Some("%"), Some(15.0))
    );
}

#[test]
fn evaluating_from_many_threads_agrees() {
    let c = std::sync::Arc::new(ctx());
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let c = c.clone();
            std::thread::spawn(move || evaluate(&format!("{i} * 11 + 1"), &c).unwrap().text)
        })
        .collect();
    let got: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(got, ["1", "12", "23", "34", "45", "56", "67", "78"]);
}

#[test]
fn same_currency_math_needs_no_rates() {
    let c = Context::new();
    for (expr, want) in [
        ("$20", "20 USD"),
        ("$5 + $3", "8 USD"),
        ("$6,400", "6,400 USD"),
        ("$85 * 38", "3,230 USD"),
        ("5 USD * 3", "15 USD"),
        ("USD 5", "5 USD"),
        ("€10 + €2.5", "12.50 EUR"),
        ("$100 / 4", "25 USD"),
    ] {
        assert_eq!(evaluate(expr, &c).unwrap().text, want, "{expr}");
    }
    let mut c = Context::new();
    assert_eq!(c.define("cabinets", "$6,400").unwrap().text, "6,400 USD");
    assert_eq!(evaluate("cabinets * 2", &c).unwrap().text, "12,800 USD");
}

#[test]
fn converting_between_currencies_without_rates_is_no_rates() {
    let c = Context::new();
    for expr in ["$5 to EUR", "$5 + €3", "€1,200 in USD"] {
        assert_eq!(
            evaluate(expr, &c).unwrap_err().kind,
            ErrorKind::NoRates,
            "{expr}"
        );
    }
}

#[test]
fn typographic_operators_and_error_spans_after_them() {
    assert_eq!(text("3 × 4 ÷ 2 − 1"), "5");
    assert_eq!(text("2e−3"), "0.002");
    let e = evaluate("3 × (2 +", &ctx()).unwrap_err();
    assert_eq!(e.span, Some(8..9));
    assert_eq!(e.kind, ErrorKind::Syntax);
}

#[test]
fn rate_phrases() {
    assert_eq!(text("38 sq ft at $85 per sq ft"), "3230 USD");
    assert_eq!(text("64 hours at $48/hour"), "3072 USD");
    assert_eq!(text("15% off 240"), "204");
}

#[test]
fn currency_amounts_show_two_decimals_unless_whole() {
    let c = ctx();
    for (expr, want) in [
        ("$2422.8", "2422.80 USD"),
        ("$1,150 * 16.152", "18574.80 USD"),
        ("$6,400", "6400 USD"),
        ("$10.005", "10.01 USD"),
        ("$0.004", "0 USD"),
        ("$0.005", "0.01 USD"),
        ("-$2.5", "-2.50 USD"),
        ("$100 / 3", "33.33 USD"),
        ("$99.999", "100 USD"),
        ("5.5 kg", "5.5 kg"),
        ("1/4", "0.25"),
    ] {
        assert_eq!(evaluate(expr, &c).unwrap().text, want, "{expr}");
    }
    let a = evaluate("$100 / 3", &c).unwrap();
    assert!(
        (a.value.unwrap() - 33.333333333).abs() < 1e-6,
        "value keeps full precision"
    );
}

#[test]
fn a_power_after_a_call_applies_to_the_call_result() {
    // sin(0.5) = 0.479425538604203; squared 0.22984884706593.
    assert_eq!(text("sin(0.5)^2"), "0.2298488471");
    assert_eq!(text("ln(e)^2"), "1");
    assert_eq!(text("2 * cos(0)^3"), "2");
    assert_eq!(text("abs(-2)^3"), "8");
    // The power inside the argument stays inside it.
    assert_eq!(text("ln(e^2)"), "2");
    // Nested: cos(0)^2 = 1, so sin(1)^2 = 0.708073418273571.
    assert_eq!(text("sin(cos(0)^2)^2"), "0.7080734183");
    // A power on the whole group was always right.
    assert_eq!(text("(sin(0.5))^2"), "0.2298488471");
    // Not a call: a name times a group keeps its precedence.
    assert_eq!(text("2(3)^2"), "18");
}

#[test]
fn a_power_after_a_call_applies_in_degree_mode_too() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = Angle::Degrees;
    c.set_options(o);
    // sin(30 degrees) = 0.5, squared 0.25.
    assert_eq!(evaluate("sin(30)^2", &c).unwrap().text, "0.25");
}

fn in_angle(angle: Angle, expr: &str) -> String {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.angle = angle;
    c.set_options(o);
    match evaluate(expr, &c) {
        Ok(a) => a.text,
        Err(e) => panic!("{expr:?} failed: {e}"),
    }
}

#[test]
fn degree_mode_reads_only_plain_numbers_as_degrees() {
    let d = |e: &str| in_angle(Angle::Degrees, e);
    // An argument that carries its own angle unit is not read as degrees again.
    assert_eq!(d("sin(90°)"), "1");
    assert_eq!(d("sin(90 degrees)"), "1");
    assert_eq!(d("sin(1 rad)"), "0.8414709848");
    assert_eq!(d("sin(pi/2 rad)"), "1");
    assert_eq!(d("cos(180°) + 2"), "1");
    // A plain number is degrees.
    assert_eq!(d("sin(30)"), "0.5");
    assert_eq!(d("sin(30)^2"), "0.25");
}

#[test]
fn degree_mode_reads_functions_written_without_parentheses() {
    let d = |e: &str| in_angle(Angle::Degrees, e);
    assert_eq!(d("sin 30 + cos 60"), "1");
    assert_eq!(d("2 sin 30"), "1");
    assert_eq!(d("sin 30 degrees"), "0.5");
}

#[test]
fn degree_mode_inverse_functions_answer_in_degrees() {
    let d = |e: &str| in_angle(Angle::Degrees, e);
    assert_eq!(d("asin(1)"), "90 degrees");
    assert_eq!(d("sin^-1(0.5)"), "30 degrees");
    assert_eq!(d("acos 0.5"), "60 degrees");
    assert_eq!(d("sin(asin(0.5))"), "0.5");
}

#[test]
fn gradian_mode_handles_the_same_forms() {
    let g = |e: &str| in_angle(Angle::Gradians, e);
    assert_eq!(g("sin(100)"), "1");
    assert_eq!(g("sin(90°)"), "1");
    assert_eq!(g("sin 100 + cos 200"), "0");
    assert_eq!(g("asin(1)"), "100 gradians");
    assert_eq!(g("sin^-1(1)"), "100 gradians");
}

#[test]
fn radian_mode_keeps_an_angle_unit_with_its_number() {
    // sin 30° is sin(30 degrees) = 0.5, not sin(30) in degrees.
    assert_eq!(text("sin 30° + 1"), "1.5");
    assert_eq!(text("sin 0.5"), "0.4794255386");
}

#[test]
fn the_percent_rule_applies_inside_parentheses() {
    assert_eq!(text("200 - 50%"), "100");
    assert_eq!(text("(200 - 50%)"), "100");
    assert_eq!(text("(100 + 10%) * 2"), "220");
    assert_eq!(text("2 * (100 + 10%)"), "220");
    assert_eq!(text("sqrt(100 + 21%)"), "11");
    assert_eq!(text("1 + (2 + 50%)"), "4");
    // 100 * 1.1 * 1.05
    assert_eq!(text("(100 + 10%) + 5%"), "115.5");
}

#[test]
fn percentages_add_to_percentages_without_compounding() {
    assert_eq!(text("50% + 50%"), "100%");
    assert_eq!(text("10% + 10%"), "20%");
    assert_eq!(text("50% + 50% + 10%"), "110%");
    assert_eq!(text("10% - 5%"), "5%");
}

#[test]
fn a_percentage_used_as_a_rate_gives_a_plain_number() {
    assert_eq!(text("50 * 20%"), "10");
    assert_eq!(text("5%*1000"), "5000%");
    assert_eq!(text("1000 * 5%"), "50");
    assert_eq!(text("20% * 3"), "60%");
    assert_eq!(text("50% / 2"), "25%");
    assert_eq!(text("3 * 20%"), "0.6");
    assert_eq!(text("100 / 50%"), "200");
    assert_eq!(text("10% / 5%"), "2");
    assert_eq!(text("$50 * 20%"), "10 USD");
    // Still percentages: asked for, added, or just typed.
    assert_eq!(text("50 as a % of 200"), "25%");
    assert_eq!(text("0.25 to %"), "25%");
    assert_eq!(text("10% + 5%"), "15%");
    assert_eq!(text("15%"), "15%");
}

#[test]
fn a_term_scaled_by_a_percentage_adds_as_a_number() {
    assert_eq!(text("10 + 200/50%"), "410");
    assert_eq!(text("8 - 50/4%"), "-1242");
    assert_eq!(text("3 + (6/15%)"), "43");
    assert_eq!(text("200/50% + 10"), "410");
    assert_eq!(text("$10 + $200/50%"), "410 USD");
}

#[test]
fn the_unit_after_a_divisor_belongs_to_it() {
    assert_eq!(text("60 km / 2 hours"), "30 km / hour");
    assert_eq!(text("60 km / (2 hours)"), text("60 km / 2 hours"));
    assert_eq!(text("$300 / 4 weeks"), "75 USD / week");
    assert_eq!(text("10 m / 2 s^2"), "5 m / s^2");
    assert_eq!(text("6 kg / 2 kg"), "3");
    assert_eq!(text("(6 km + 4 km) / 2 hours"), "5 km / hour");
    assert_eq!(text("100 km / 2 hours * 3 hours"), "150 km");
    assert_eq!(text("90 km / 1 hour 30 min"), "60 km / hour");
    assert_eq!(text("10 m / 2 s to km/h"), "18 km / h");
    // A plain number divided is a fraction of the unit.
    assert_eq!(text("1/2 m"), "0.5 m");
    assert_eq!(text("3 km + 1/2 km"), "3.5 km");
}

#[test]
fn the_letter_x_multiplies() {
    assert_eq!(text("5% x 1000"), text("5% * 1000"));
    assert_eq!(text("2.5 x 4 + 1"), "11");
    assert_eq!(text("3x4"), "12");
    assert_eq!(text("3 x (1 + 1)"), "6");
    assert_eq!(text("2 x $5"), "10 USD");
    assert_eq!(text("0 x 5"), "0");
    assert_eq!(text("0x10"), "0x10");
    assert_eq!(text("0xff + 1"), "0x100");
}

#[test]
fn units_with_an_exponent_are_quantities() {
    for (expr, value, unit) in [
        ("12 ft * 10 ft", 120.0, "ft^2"),
        ("50 sq ft", 50.0, "ft^2"),
        ("3 m^3", 3.0, "m^3"),
        ("1 s^-1", 1.0, "s^-1"),
    ] {
        let a = evaluate(expr, &ctx()).unwrap();
        assert_eq!(a.kind, Kind::Quantity, "{expr}");
        assert_eq!(a.value, Some(value), "{expr}");
        assert_eq!(a.unit.as_deref(), Some(unit), "{expr}");
    }
    // Two values with their own units stay one opaque answer.
    assert_eq!(evaluate("1 + 2i", &ctx()).unwrap().kind, Kind::Other);
}

fn in_locale(locale: Locale) -> calc_engine::Context {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.locale = locale;
    c.set_options(o);
    c
}

#[test]
fn a_decimal_comma_locale_reads_what_it_prints() {
    let c = in_locale(Locale::de_de());
    for (expr, want) in [
        ("1,5 + 1", "2,5"),
        ("2,5 * 2", "5"),
        ("0,5 + 0,25", "0,75"),
        // 1.000 is one thousand to a German reader.
        ("1.000 + 1", "1.001"),
        ("1.234,5 * 2", "2.469"),
        ("12.345.678", "12.345.678"),
        // A period that is not a grouping stays a decimal point, as does a leading one.
        ("3.14 * 2", "6,28"),
        ("0.001 * 1000", "1"),
        (".5 + ,25", "0,75"),
        ("2,5e3", "2.500"),
        ("€1.200,50 + €1", "1.201,50 EUR"),
    ] {
        assert_eq!(evaluate(expr, &c).unwrap().text, want, "{expr}");
    }
    let fr = in_locale(Locale::fr_fr());
    assert_eq!(evaluate("1,5 + 1", &fr).unwrap().text, "2,5");
    assert_eq!(
        evaluate("1\u{202f}000 + 1", &fr).unwrap().text,
        "1\u{202f}001"
    );
}

#[test]
fn a_comma_that_is_not_a_thousands_group_is_an_error_where_comma_groups() {
    let c = in_locale(Locale::en_us());
    assert_eq!(evaluate("1,000 + 1", &c).unwrap().text, "1,001");
    assert_eq!(evaluate("12,345,678.5", &c).unwrap().text, "12,345,678.5");
    for expr in ["1,5 + 1", "2,5 * 2", "1,0000", "1,000,00", "0,500"] {
        let e = evaluate(expr, &c).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Syntax, "{expr}");
    }
    let e = evaluate("2 + 1,5", &c).unwrap_err();
    assert_eq!(e.span, Some(4..7));
    // The plain locale of scripts accepts the same grouping.
    assert_eq!(text("1,000 + 1"), "1001");
    assert!(evaluate("1,5 + 1", &ctx()).is_err());
}

#[test]
fn error_spans_point_into_the_text_as_typed_in_a_decimal_comma_locale() {
    let c = in_locale(Locale::de_de());
    // The number is rewritten to 1000, one byte shorter: the span must still land on the parenthesis.
    let e = evaluate("1.000 + (", &c).unwrap_err();
    assert_eq!(e.span, Some(8..9));
    let e = evaluate("1,5.2 + 1", &c).unwrap_err();
    assert_eq!(e.span, Some(0..5));
}

#[test]
fn complex_results_drop_rounding_noise() {
    assert_eq!(text("sqrt(-1)"), "i");
    assert_eq!(text("sqrt(-4)"), "2i");
    assert_eq!(text("sqrt(-2)"), "1.414213562i");
    // asin(2) = pi/2 - i ln(2 + sqrt 3) = 1.5707963268 - 1.3169578969i
    assert_eq!(text("asin(2)"), "1.570796327 - 1.316957897i");
    // The principal cube root of -8 is 1 + i sqrt 3.
    assert_eq!(text("(-8)^(1/3)"), "1 + 1.732050808i");
    assert_eq!(text("e^(i*pi)"), "-1");
    assert_eq!(text("2 + 3i"), "2 + 3i");
    assert_eq!(text("2 - 3i"), "2 - 3i");
}

#[test]
fn approximate_integers_do_not_pad_with_zeros() {
    // 1/3 * 1e15 is 333333333333333.33...: ten shown digits, then an exponent.
    assert_eq!(text("1/3*1e15"), "3.333333333e14");
    assert_eq!(text("1e14/3"), "3.333333333e13");
    assert_eq!(text("sqrt(2)*1000"), "1414.213562");
    // Exact numbers keep every digit.
    assert_eq!(text("1000000000000 * 3"), "3000000000000");
    let mut c = ctx();
    let mut o = c.options().clone();
    o.digits = 4;
    c.set_options(o);
    assert_eq!(evaluate("1/3*1e15", &c).unwrap().text, "3.333e14");
    assert_eq!(evaluate("sqrt(2)*1000", &c).unwrap().text, "1414");
}

#[test]
fn a_date_without_a_year_is_an_error_that_says_so() {
    for (expr, span) in [
        ("Dec 25", 0..6),
        ("dec 25", 0..6),
        ("march 1", 0..7),
        ("25 December", 0..11),
        ("1 + Dec 25", 4..10),
    ] {
        let e = evaluate(expr, &ctx()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Syntax, "{expr}");
        assert!(e.message.contains("year"), "{expr}: {}", e.message);
        assert_eq!(e.span, Some(span), "{expr}");
    }
    for (expr, iso) in [
        ("Dec 25 2026", "2026-12-25"),
        ("Dec 25, 2026", "2026-12-25"),
        ("25 December, 2026", "2026-12-25"),
        ("Dec 25 2026 + 3 weeks", "2027-01-15"),
    ] {
        let a = evaluate(expr, &ctx()).unwrap();
        assert_eq!(a.iso_date.as_deref(), Some(iso), "{expr}");
    }
}

#[test]
fn a_time_of_day_plus_a_length_of_time_is_a_time() {
    for (typed, time) in [
        ("9:30 + 45 min", "10:15"),
        ("9:30 - 45 min", "8:45"),
        ("9am + 90 min", "10:30 am"),
        ("11:45 am + 30 minutes", "12:15 pm"),
        ("12am + 1 hour 5 min", "1:05 am"),
        ("14:00 + 1.5 h - 10 mins", "15:20"),
    ] {
        assert_eq!(text(typed), time, "{typed}");
    }
    let e = evaluate("23:30 + 1 hour", &ctx()).unwrap_err();
    assert_eq!(e.message, "That goes past midnight");
    for doubtful in [
        "9:30 + 45",
        "1:30 + 2:45",
        "25:00 + 1 h",
        "13pm + 1 h",
        "9:5 + 1 min",
    ] {
        assert!(evaluate(doubtful, &ctx()).is_err(), "{doubtful}");
    }
}

#[test]
fn spaces_group_thousands_at_the_start_and_after_a_sign() {
    assert_eq!(text("5 % × 1 000"), "5000%");
    assert_eq!(text("1 000 000 + 1"), "1000001");
    assert_eq!(text("2 * 12 500.5"), "25001");
    assert_eq!(text("3 x 1\u{a0}000"), "3000");
    for not_one_number in ["1 00", "1 0000", "0 500", "1000 000"] {
        assert!(
            evaluate(not_one_number, &ctx()).map_or(true, |a| !a.text.starts_with("1000")),
            "{not_one_number}"
        );
    }
}

#[test]
fn plural_kilograms_and_centimeters_are_read() {
    assert_eq!(text("2 kgs to g"), "2000 g");
    assert_eq!(text("1 m to cms"), "100 cm");
    assert_eq!(text("250 cms in m"), "2.5 m");
}

#[test]
fn messages_say_what_is_wrong_in_plain_words() {
    for (typed, message) in [
        ("Rent + 1", "Unknown word: Rent"),
        ("5 mi to kmm", "Unknown unit: kmm"),
        ("5 kg + 3 m", "kg and m can't be added"),
        ("5 kg to m", "kg can't be converted to m"),
        ("1/0", "Can't divide by zero"),
    ] {
        assert_eq!(
            evaluate(typed, &ctx()).unwrap_err().message,
            message,
            "{typed}"
        );
    }
}

#[test]
fn days_and_weeks_until_or_since_a_date_are_counted() {
    for (typed, shown) in [
        ("days until Dec 25 2027", "369 days"),
        ("days till 25 December 2026", "4 days"),
        ("Days Until 2026-12-22", "1 day"),
        ("days since Jan 1 2026", "354 days"),
        ("days until Dec 1 2026", "-20 days"),
        ("weeks until Jan 4 2027", "2 weeks"),
        ("days until today", "0 days"),
        ("months until Feb 21 2027", "2 months"),
        ("months until Feb 20 2027", "1 month"),
        ("months since Oct 22 2026", "1 month"),
        ("years until Dec 21 2029", "3 years"),
        ("years until Dec 20 2029", "2 years"),
    ] {
        assert_eq!(text(typed), shown, "{typed}");
    }
}

#[test]
fn a_huge_exact_number_is_written_to_the_shown_digits() {
    let a = evaluate("100!", &ctx()).unwrap();
    assert_eq!(a.text, "9.332621544e157");
    assert_eq!(a.exact.as_ref().unwrap().len(), 158);
    assert_eq!(text("170!"), "7.257415615e306");
}

#[test]
fn a_locale_writes_a_plain_number_with_its_separators() {
    assert_eq!(
        Locale::en_us().write("121932631112635269"),
        "121,932,631,112,635,269"
    );
    assert_eq!(Locale::de_de().write("-1234.5"), "-1.234,5");
    assert_eq!(Locale::plain().write("1234.5"), "1234.5");
    assert_eq!(Locale::en_us().write("1/3"), "1/3");
}

#[test]
fn a_date_with_its_weekday_reads_back() {
    for typed in [
        "Friday, December 25, 2026",
        "friday, 25 december 2026",
        "Fri Dec 25 2026",
        // A wrong weekday: the date counts, and the answer shows its own.
        "Monday, December 25, 2026",
    ] {
        assert_eq!(text(typed), "Friday, 25 December 2026", "{typed}");
    }
    assert_eq!(
        text("Friday, December 25, 2026 + 1 day"),
        "Saturday, 26 December 2026"
    );
    assert_eq!(
        text("Friday, 25 December 2026 - Mon, 21 December 2026"),
        "4 days"
    );
}

#[test]
fn the_time_between_two_dates_is_counted_in_either_order() {
    for (typed, shown) in [
        ("days between Jan 1 2027 and Dec 25 2027", "358 days"),
        ("days between Dec 25 2027 and Jan 1 2027", "358 days"),
        ("days between 2027-01-01 to 2027-01-15", "14 days"),
        ("weeks between Jan 1 2027 and Jan 15 2027", "2 weeks"),
        ("months between Mar 15 2027 and Jan 15 2027", "2 months"),
        ("years between Jan 1 2027 and Dec 31 2029", "2 years"),
        ("days between today and Friday, December 25, 2026", "4 days"),
    ] {
        assert_eq!(text(typed), shown, "{typed}");
    }
}
