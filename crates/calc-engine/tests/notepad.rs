mod common;
use calc_engine::{ErrorKind, LineKind, Notepad};
use common::ctx;

fn pad(text: &str) -> Notepad {
    let mut p = Notepad::new(ctx());
    p.set_text(text);
    p
}

fn texts(p: &Notepad) -> Vec<String> {
    p.lines()
        .map(|l| {
            l.answer
                .as_ref()
                .map(|a| a.text.clone())
                .unwrap_or_default()
        })
        .collect()
}

fn kinds(p: &Notepad) -> Vec<LineKind> {
    p.lines().map(|l| l.kind).collect()
}

#[test]
fn variables_labels_and_sums() {
    let p = pad("# Budget\nrent = 1200\nfood = 450.50\nRent per year: rent * 12\nsum");
    assert_eq!(texts(&p), ["", "1200", "450.5", "14400", "16050.5"]);
    assert_eq!(
        kinds(&p),
        [
            LineKind::Heading,
            LineKind::Assignment,
            LineKind::Assignment,
            LineKind::Expression,
            LineKind::Expression
        ]
    );
    assert!(p.lines().nth(4).unwrap().is_total);
    let label = p.lines().nth(3).unwrap();
    assert_eq!(label.math_span, Some(14..24));
}

#[test]
fn sum_covers_the_block_above_and_total_everything() {
    let p = pad("10\n20\nsum\n\n5\n7\nsubtotal\ntotal");
    assert_eq!(texts(&p), ["10", "20", "30", "", "5", "7", "12", "42"]);
}

#[test]
fn above_and_line_references() {
    let p = pad("5 m\nabove * 3\nline 1 + line 2\n$50\nabove to EUR");
    assert_eq!(texts(&p), ["5 m", "15 m", "20 m", "50 USD", "40 EUR"]);
}

#[test]
fn a_reference_to_nothing_is_an_error_on_that_line_only() {
    let p = pad("above + 1\n2 + 2");
    let first = p.lines().next().unwrap();
    assert_eq!(first.kind, LineKind::Error);
    assert_eq!(first.error.as_ref().unwrap().kind, ErrorKind::UnknownName);
    assert_eq!(texts(&p)[1], "4");
}

#[test]
fn text_comments_and_headings_have_no_result() {
    let p = pad("// note\n# Heading\nTotal rent for the year\n\nhello world");
    assert_eq!(
        kinds(&p),
        [
            LineKind::Comment,
            LineKind::Heading,
            LineKind::Text,
            LineKind::Blank,
            LineKind::Text
        ]
    );
    assert!(p.lines().all(|l| l.answer.is_none() && l.error.is_none()));
}

#[test]
fn words_around_numbers_are_ignored() {
    let p = pad("Dinner 45 + 12\nlunch: 8 * 3 for the team\nlabor 64 hours");
    assert_eq!(texts(&p), ["57", "24", "64 hours"]);
    let l = p.lines().next().unwrap();
    assert_eq!(l.math_span, Some(7..14));
}

#[test]
fn math_that_fails_is_an_error_not_a_blank() {
    let p = pad("2 +\n1/0\nrnet * 12\n(3 + 4");
    assert_eq!(kinds(&p), [LineKind::Error; 4]);
    let errs: Vec<ErrorKind> = p.lines().map(|l| l.error.as_ref().unwrap().kind).collect();
    assert_eq!(
        errs,
        [
            ErrorKind::Syntax,
            ErrorKind::Math,
            ErrorKind::UnknownName,
            ErrorKind::Syntax
        ]
    );
    assert_eq!(
        p.lines().nth(3).unwrap().error.as_ref().unwrap().span,
        Some(0..1)
    );
}

#[test]
fn a_name_changes_value_down_the_page() {
    let p = pad("x = 1\ny = x + 1\nx = 10\ny + x");
    assert_eq!(texts(&p), ["1", "2", "10", "12"]);
}

#[test]
fn dates_percent_and_currency_work_in_lines() {
    let p = pad("due = today + 3 weeks\ndue + 1 day\nprice = $80\nprice + 15%\nprice to EUR");
    assert_eq!(
        texts(&p),
        [
            "Monday, 11 January 2027",
            "Tuesday, 12 January 2027",
            "80 USD",
            "92 USD",
            "64 EUR"
        ]
    );
}

#[test]
fn total_is_the_sum_of_numeric_lines() {
    let p = pad("a = 10\n20\nsum\n5");
    assert_eq!(p.total().unwrap().unwrap().text, "35");
    assert!(pad("hello").total().is_none());
}

#[test]
fn text_round_trips_with_crlf_and_trailing_newline() {
    let p = pad("1\r\n2\n");
    assert_eq!(p.text(), "1\n2\n");
    assert_eq!(p.lines().len(), 3);
}

#[test]
fn editing_one_line_reevaluates_only_what_depends_on_it() {
    let mut doc = String::new();
    for i in 0..100 {
        doc.push_str(&format!("v{i} = {i} + 1\n"));
    }
    doc.push_str("v0 + v99\n");
    for i in 0..99 {
        doc.push_str(&format!("{i} * 2\n"));
    }
    let mut p = pad(&doc);
    assert_eq!(p.lines().len(), 201);
    assert_eq!(texts(&p)[100], "101");
    // A line nothing refers to.
    assert_eq!(p.edit_line(150, "7 * 3"), 1);
    assert_eq!(texts(&p)[150], "21");
    // v99 is used by one later line.
    assert_eq!(p.edit_line(99, "v99 = 1000"), 2);
    assert_eq!(texts(&p)[100], "1001");
    // Same text again: nothing to do.
    assert_eq!(p.set_text(&p.text()), 0);
    // Insert a line near the top: the inserted line is evaluated; everything below is kept.
    let mut lines: Vec<String> = p.text().split('\n').map(String::from).collect();
    lines.insert(1, "99 + 1".into());
    assert_eq!(p.set_text(&lines.join("\n")), 1);
    assert_eq!(texts(&p)[1], "100");
    assert_eq!(texts(&p)[101], "1001");
}

#[test]
fn line_references_survive_an_insertion_above_when_the_value_is_the_same() {
    let mut p = pad("5\n6\nline 1 + line 2");
    assert_eq!(texts(&p)[2], "11");
    p.set_text("5\n6\nline 1 + line 2\n");
    assert_eq!(p.evaluations(), 3 + 1);
    p.set_text("9\n5\n6\nline 1 + line 2");
    assert_eq!(texts(&p), ["9", "5", "6", "14"]);
}

#[test]
fn today_dependent_lines_follow_the_date() {
    let mut p = pad("today + 1 day\n2 + 2");
    let first = texts(&p)[0].clone();
    assert_eq!(first, "Tuesday, 22 December 2026");
    let mut c = ctx();
    c.set_today(2026, 12, 22).unwrap();
    p.set_context(c);
    assert_eq!(texts(&p)[0], "Wednesday, 23 December 2026");
}

#[test]
fn sums_of_mixed_units_and_approximate_values_go_through_the_engine() {
    let p = pad("5 USD\n3 EUR\nsum\n\n1/3\n1/3\n1/3\nsum\n\n2 km\n500 m\nsum");
    let t = texts(&p);
    // 3 EUR = 3.75 USD; the sum is written in the first unit.
    assert_eq!(t[2], "8.75 USD");
    assert_eq!(t[7], "1");
    assert_eq!(t[11], "2.5 km");
}

#[test]
fn exact_sums_do_not_drift() {
    let p = pad("0.1\n0.2\nsum\n\n-1.5\n1.5\nsum\n\n10 m\n-3.5 m\nsum");
    let t = texts(&p);
    assert_eq!(
        (t[2].as_str(), t[6].as_str(), t[10].as_str()),
        ("0.3", "0", "6.5 m")
    );
}

#[test]
fn a_sum_stops_at_the_total_above_it() {
    let p = pad("10\n20\nsum\n5\nsum");
    assert_eq!(texts(&p), ["10", "20", "30", "5", "5"]);
}

#[test]
fn quotes_with_words_rates_and_percent() {
    let p = pad(
        "cabinets = $6,400\ncountertop 38 sq ft at $85 per sq ft\nlabor 64 hours at $48/hour\nappliances 3 × $1,150\n15% off $240\nfaucet $240 − 15%\nsubtotal = sum",
    );
    let t = texts(&p);
    assert_eq!(
        t,
        [
            "6400 USD",
            "3230 USD",
            "3072 USD",
            "3450 USD",
            "204 USD",
            "204 USD",
            "16560 USD"
        ]
    );
}

#[test]
fn a_share_of_the_total_and_half_of_a_line() {
    let p = pad("$100\n$200\ndeposit 30% of total\nhalf of line 2");
    assert_eq!(texts(&p), ["100 USD", "200 USD", "90 USD", "100 USD"]);
}

#[test]
fn time_ranges_and_dates_in_lines() {
    let p = pad("9:30 to 17:15\n22:00 to 6:30\n9:30 until 9:30\nJan 12 2027 + 6 weeks");
    assert_eq!(
        texts(&p),
        [
            "7 h 45 min",
            "8 h 30 min",
            "0 min",
            "Tuesday, 23 February 2027"
        ]
    );
}

#[test]
fn a_failed_conversion_reports_the_math_error_not_the_ignored_words() {
    let mut c = ctx();
    c = {
        let mut n = calc_engine::Context::with_options(c.options().clone());
        n.set_today(2026, 12, 21).unwrap();
        n
    };
    let mut p = Notepad::new(c);
    p.set_text("tile quote €1,200 in USD");
    let l = p.lines().next().unwrap();
    assert_eq!(l.kind, LineKind::Error);
    assert_eq!(l.error.as_ref().unwrap().kind, ErrorKind::NoRates);
}

#[test]
fn leading_words_before_a_date_are_skipped() {
    let p = pad("work starts Jan 12 2027 + 6 weeks\nkickoff tomorrow + 1 day\nmay 5");
    let t = texts(&p);
    assert_eq!(t[0], "Tuesday, 23 February 2027");
    assert_eq!(t[1], "Wednesday, 23 December 2026");
    assert_eq!(p.lines().next().unwrap().math_span, Some(12..33));
}

fn line_texts(text: &str) -> Vec<String> {
    texts(&pad(text))
}

#[test]
fn a_total_word_before_a_value_is_a_label() {
    // line 1 is 4
    assert_eq!(line_texts("a = 4\ntotal line 1 + 2")[1], "6");
    assert_eq!(line_texts("a = 4\nsum line 1 + 2")[1], "6");
    assert_eq!(line_texts("10\nabove 5 + 1")[1], "6");
    let p = pad("a = 4\ntotal line 1 + 2");
    assert_eq!(p.lines().nth(1).unwrap().math_span, Some(6..16));
}

#[test]
fn a_variable_or_half_directly_before_a_value_is_an_error_not_a_product() {
    for text in [
        "a = 4\nhalf line 1 / 2",
        "a = 4\na 3",
        "a = 4\nhalf 8",
        "a = 4\nhalf (2 + 2)",
    ] {
        let p = pad(text);
        let l = p.lines().nth(1).unwrap();
        assert_eq!(l.kind, LineKind::Error, "{text}");
        assert!(l.answer.is_none(), "{text}");
        assert_eq!(l.error.as_ref().unwrap().kind, ErrorKind::Syntax, "{text}");
    }
    let p = pad("a = 4\nhalf line 1 / 2");
    assert_eq!(
        p.lines().nth(1).unwrap().error.as_ref().unwrap().span,
        Some(0..4)
    );
}

#[test]
fn deliberate_products_still_work() {
    let t = line_texts(
        "a = 4\n3 × $1,150\n2 ft 3 in\n38 sq ft at $85 per sq ft\nhalf of line 1\n5 kg\n$40\na * 3\nhalf of 8",
    );
    assert_eq!(
        t[1..],
        [
            "3450 USD", "2.25 ft", "3230 USD", "2", "5 kg", "40 USD", "12", "4"
        ]
        .map(String::from)
    );
}

#[test]
fn a_percentage_of_total_uses_the_sum() {
    assert_eq!(line_texts("$200\n30% of total")[1], "60 USD");
}

#[test]
fn a_percentage_name_times_a_number_is_a_number() {
    let p = pad("rate = 5%\n1000 * rate\nrate * 3");
    assert_eq!(texts(&p), ["5%", "50", "0.15"]);
}

#[test]
fn totals_include_areas_and_volumes() {
    let p = pad("Kitchen: 12 ft * 10 ft\nHall: 50 sq ft\ntotal");
    assert_eq!(texts(&p), ["120 ft^2", "50 ft^2", "170 ft^2"]);
    let p = pad("a = 2 m^2\na * 2\n1 m3\nsum");
    // 2 m^2 + 4 m^2 are summed; the volume is a different dimension and says so.
    assert_eq!(texts(&p)[..3], ["2 m^2", "4 m^2", "1 m^3"]);
    assert!(p.lines().nth(3).unwrap().error.is_some());
    let p = pad("a = 2 m^2\na * 2\nsum");
    assert_eq!(texts(&p)[2], "6 m^2");
}

#[test]
fn sums_leave_percentage_lines_out() {
    let p = pad("100\n200\ndiscount 10%\nsum");
    assert_eq!(texts(&p), ["100", "200", "10%", "300"]);
    let p = pad("8%\n100\nsum\ntotal");
    assert_eq!(texts(&p), ["8%", "100", "100", "100"]);
    let p = pad("rate = 5%\n10\n20\ntotal");
    assert_eq!(texts(&p)[3], "30");
    assert_eq!(p.total().unwrap().unwrap().text, "30");
}

#[test]
fn a_name_before_a_value_is_an_error_anywhere_in_the_line() {
    let p = pad("x = 3\n3 x 4");
    let e = p.lines().nth(1).unwrap().error.clone().unwrap();
    assert_eq!(e.kind, ErrorKind::Syntax);
    assert_eq!(e.span, Some(2..3));
    let p = pad("n = 10\n2 n 5\ntip = 3\nDinner 45 + tip 3\n1 + half 8");
    for i in [1, 3, 4] {
        let l = p.lines().nth(i).unwrap();
        assert_eq!(l.kind, LineKind::Error, "line {i}");
        assert!(l.answer.is_none(), "line {i}");
    }
    assert_eq!(
        p.lines().nth(3).unwrap().error.as_ref().unwrap().span,
        Some(12..15)
    );
    // Written with an operator, the same names are fine.
    let p = pad("x = 3\n3 * x * 4\n2 x\nx(2)\n1 + half of 8");
    assert_eq!(texts(&p), ["3", "36", "6", "6", "5"]);
}

#[test]
fn small_words_in_a_sentence_are_not_units() {
    let p =
        pad("Saved 200 in Jan\nMortgage 1500 a month\nlunch 12 at the cafe\nSaved 50 at home\nsum");
    assert_eq!(texts(&p), ["200", "1500", "12", "50", "1762"]);
    // Deliberate uses keep working.
    let p = pad("2 ft + 3 in\n5 ft in cm\n64 hours at $48/hour\n3 a * 2");
    assert_eq!(texts(&p), ["2.25 ft", "152.4 cm", "3072 USD", "6 A"]);
}

#[test]
fn a_minus_between_two_times_subtracts() {
    // 17:15 - 9:30 = 15 minutes short of 8 h = 7 h 45 min; 22:00 - 6:30 = 15 h 30 min.
    let p = pad("9:30 - 17:15\n17:15 - 9:30\n22:00 - 6:30\n22:00 to 6:30");
    assert_eq!(
        texts(&p),
        ["7 h 45 min", "7 h 45 min", "15 h 30 min", "8 h 30 min"]
    );
}

#[test]
fn a_notepad_in_a_decimal_comma_locale_reads_its_lines_and_sums_plain_definitions() {
    let mut c = ctx();
    let mut o = c.options().clone();
    o.locale = calc_engine::Locale::de_de();
    c.set_options(o);
    let mut p = Notepad::new(c);
    p.set_text("rent = 1.200,50\nrent * 2\n\n12,345 m\n1 km\nsum\nDinner 45,50 + 12");
    assert_eq!(
        texts(&p),
        [
            "1.200,5",
            "2.401",
            "",
            "12,345 m",
            "1 km",
            "1.012,345 m",
            "57,5"
        ]
    );
}

#[test]
fn a_reference_to_a_line_that_is_not_there_names_the_line() {
    let p = pad("1\nline 9\nline 0\nline 4 + 1\nline 1 + 1");
    for i in [1, 2, 3] {
        let e = p.lines().nth(i).unwrap().error.clone().unwrap();
        assert_eq!(e.kind, ErrorKind::UnknownName, "line {i}");
        assert!(e.message.starts_with("no line "), "{}", e.message);
    }
    let e = p.lines().nth(1).unwrap().error.clone().unwrap();
    assert_eq!(e.message, "no line 9 with a result above");
    assert_eq!(e.span, Some(0..6));
    assert_eq!(texts(&p)[4], "2");
}

#[test]
fn a_mistyped_unit_to_convert_to_is_an_error_and_not_the_amount_unchanged() {
    for (line, word) in [
        ("5 mi to kmm", "kmm"),
        ("trip 5 mi in kmm", "kmm"),
        ("€50 in GBPxx", "GBPxx"),
        ("$50 to eurr", "eurr"),
    ] {
        let mut pad = calc_engine::Notepad::new(common::ctx());
        pad.set_text(line);
        let l = pad.lines().next().unwrap();
        assert!(l.answer.is_none(), "{line}");
        assert_eq!(
            l.error.as_ref().unwrap().message,
            format!("Unknown unit: {word}")
        );
    }
    // Words that are not meant as a unit stay words.
    for (line, answer) in [
        ("12 days in Paris", "12 days"),
        ("5 to kmm", "5"),
        ("6 feet in cms", "182.88 cm"),
    ] {
        let mut pad = calc_engine::Notepad::new(common::ctx());
        pad.set_text(line);
        let l = pad.lines().next().unwrap();
        assert_eq!(
            l.answer.as_ref().map(|a| a.text.as_str()),
            Some(answer),
            "{line}"
        );
    }
}
