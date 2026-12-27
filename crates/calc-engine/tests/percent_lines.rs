//! Lines that are a percentage, in the sums of a sheet.

mod common;
use calc_engine::Notepad;
use common::ctx;

fn pad(text: &str) -> Notepad {
    let mut p = Notepad::new(ctx());
    p.set_text(text);
    p
}

/// The result of the last line.
fn last(text: &str) -> String {
    let p = pad(text);
    let l = p.lines().last().unwrap();
    l.answer
        .as_ref()
        .map(|a| a.text.clone())
        .unwrap_or_default()
}

fn footer(p: &Notepad) -> String {
    p.total().unwrap().unwrap().text
}

#[test]
fn a_percentage_line_counts_as_that_share_of_the_lines_above() {
    // 86.40 * 1.18 = 101.952
    for word in ["total", "sum", "subtotal"] {
        let doc = format!("Dinner 86.40\ntip 18%\n{word}");
        assert_eq!(last(&doc), "101.952", "{word}");
    }
    assert_eq!(footer(&pad("Dinner 86.40\ntip 18%")), "101.952");
    assert_eq!(last("Dinner $86.40\ntip 18%\ntotal"), "101.95 USD");
    assert_eq!(last("100\n+5%\ntotal"), "105");
    // A sum used inside a line is the same sum: half of 110.
    assert_eq!(last("100\ntip 10%\nhalf of total"), "55");
}

#[test]
fn each_percentage_is_of_the_plain_amounts_above_it() {
    // 100 + 7 + 18, not 100 + 7 + 18% of 107.
    assert_eq!(last("100\ntax 7%\ntip 18%\ntotal"), "125");
    // 10% of the 100 above it, not of 150.
    assert_eq!(last("100\n10%\n50\ntotal"), "160");
}

#[test]
fn a_discount_takes_away() {
    for line in [
        "-10%",
        "discount 10%",
        "Discount: -10%",
        "10% off",
        "coupon 10%",
        "rebate 10%",
        "member savings 10%",
    ] {
        let doc = format!("200\n{line}\ntotal");
        assert_eq!(last(&doc), "180", "{line}");
    }
    // Only the whole word: an offer is not "off".
    assert_eq!(last("200\noffice fee 10%\ntotal"), "220");
}

#[test]
fn a_line_that_notes_a_rate_does_not_count() {
    for line in ["rate = 5%", "Tax rate: 7%", "7% Rate", "tip = 18%"] {
        // The fee counts, the rate does not.
        let doc = format!("100\n{line}\nfee 10%\ntotal");
        assert_eq!(last(&doc), "110", "{line}");
        assert_eq!(footer(&pad(&doc)), "110", "{line}");
    }
    // 100 + 100 * 18%: the name counts once, where it is used.
    assert_eq!(last("tip = 18%\n100\n100 * tip\ntotal"), "118");
}

#[test]
fn a_total_of_nothing_but_percentages_has_no_result() {
    let p = pad("10%\n20%\ntotal");
    assert!(p.lines().last().unwrap().answer.is_none());
    assert!(p.total().is_none());
}

#[test]
fn a_percentage_with_no_amount_above_is_left_out() {
    assert_eq!(last("8%\n100\ntip 10%\ntotal"), "110");
    assert_eq!(last("100\n\n8%\n50\ntip 10%\nsum"), "55");
}

#[test]
fn the_share_has_the_unit_of_the_sum_above() {
    assert_eq!(last("2 km\n500 m\n10%\nsum"), "2.75 km");
    // 5 USD + 3 EUR = 8.75 USD, and 10% of it.
    assert_eq!(last("$5\n€3\ntip 10%\ntotal"), "9.63 USD");
    let p = pad("5 kg\n2 m\n10%\nsum");
    assert_eq!(
        p.lines().last().unwrap().error.as_ref().unwrap().message,
        "kg and m don't go together"
    );
}

#[test]
fn a_percentage_below_a_subtotal_takes_what_the_next_total_adds_up() {
    // total adds 100 and 200 again, so the tip is of both: 300 + 30.
    assert_eq!(last("100\n200\nsubtotal\ntip 10%\ntotal"), "330");
    // The share in the first block is of that block; the total counts it once: 100 + 10 + 50.
    assert_eq!(last("100\ntip 10%\nsubtotal\n\n50\ntotal"), "160");
    // In the second block, subtotal takes its own lines and total takes all of them.
    let p = pad("100\nsubtotal\n50\ntip 10%\nsubtotal\ntotal");
    let answers: Vec<&str> = p
        .lines()
        .skip(4)
        .map(|l| l.answer.as_ref().unwrap().text.as_str())
        .collect();
    assert_eq!(answers, ["55", "165"]);
}

#[test]
fn an_edit_to_a_percentage_updates_the_total() {
    let mut p = pad("100\ntip 10%\ntotal");
    p.edit_line(1, "tip 20%");
    assert_eq!(
        p.lines().last().unwrap().answer.as_ref().unwrap().text,
        "120"
    );
    p.edit_line(1, "discount 20%");
    assert_eq!(
        p.lines().last().unwrap().answer.as_ref().unwrap().text,
        "80"
    );
}

#[test]
fn a_line_says_whether_it_is_a_share() {
    let p = pad("dinner 80\ntip 18%\ntax rate 7%\nfee = 5%\ntotal");
    let shares: Vec<bool> = p.lines().map(|l| l.is_share()).collect();
    assert_eq!(shares, [false, true, false, false, false]);
}
