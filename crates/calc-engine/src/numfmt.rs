//! Decimal text handling: rounding to significant digits, plain, scientific and engineering output, and
//! locale separators. Works on digit strings, so big exact numbers lose nothing.

use crate::options::{Locale, Notation};

/// A decimal number as digits and a decimal point position: value = 0.DIGITS x 10^point.
/// `digits` has no leading zeros (zero is "0" with point 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decimal {
    pub neg: bool,
    pub digits: String,
    pub point: i32,
}

impl Decimal {
    /// Parses "-12.50", "0.001", "1.5e-7" (ASCII, period decimal point, no grouping).
    pub fn parse(text: &str) -> Option<Decimal> {
        let t = text.trim();
        let (neg, t) = match t.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, t.strip_prefix('+').unwrap_or(t)),
        };
        let (mantissa, exp) = match t.find(['e', 'E']) {
            Some(i) => (&t[..i], t[i + 1..].parse::<i32>().ok()?),
            None => (t, 0),
        };
        let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if int.is_empty() && frac.is_empty() {
            return None;
        }
        if !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let all = format!("{int}{frac}");
        let lead = all.bytes().take_while(|b| *b == b'0').count();
        let trimmed = all[lead..].trim_end_matches('0');
        if trimmed.is_empty() {
            return Some(Decimal {
                neg: false,
                digits: "0".into(),
                point: 0,
            });
        }
        Some(Decimal {
            neg,
            digits: trimmed.to_string(),
            point: int.len() as i32 - lead as i32 + exp,
        })
    }

    /// Exact sum, None when the operands do not fit 38 digits at a common scale.
    pub fn sum(values: &[Decimal]) -> Option<Decimal> {
        // Fractional digits of each value: len - point, at least 0.
        let scale = values
            .iter()
            .map(|d| (d.digits.len() as i32 - d.point).max(0))
            .max()?;
        let mut total: i128 = 0;
        for d in values {
            if d.is_zero() {
                continue;
            }
            let shift = scale - (d.digits.len() as i32 - d.point);
            let magnitude: i128 = d.digits.parse().ok()?;
            let scaled = magnitude.checked_mul(10i128.checked_pow(u32::try_from(shift).ok()?)?)?;
            total = total.checked_add(if d.neg { -scaled } else { scaled })?;
        }
        let neg = total < 0;
        let digits = total.unsigned_abs().to_string();
        let point = digits.len() as i32 - scale;
        let text = format!(
            "{}{}e{}",
            if neg { "-" } else { "" },
            digits,
            point - digits.len() as i32
        );
        Decimal::parse(&text)
    }

    pub fn is_zero(&self) -> bool {
        self.digits == "0"
    }

    /// Exponent of the first digit: 1234.5 is 3, 0.0123 is -2.
    pub fn exponent(&self) -> i32 {
        self.point - 1
    }

    /// Rounds half away from zero to `n` significant digits (n >= 1).
    pub fn round_sig(&self, n: usize) -> Decimal {
        if self.is_zero() || self.digits.len() <= n {
            return self.clone();
        }
        let bytes = self.digits.as_bytes();
        let mut kept: Vec<u8> = bytes[..n].to_vec();
        let mut point = self.point;
        if bytes[n] >= b'5' {
            let mut i = n;
            loop {
                if i == 0 {
                    kept.insert(0, b'1');
                    kept.truncate(n);
                    point += 1;
                    break;
                }
                i -= 1;
                if kept[i] == b'9' {
                    kept[i] = b'0';
                } else {
                    kept[i] += 1;
                    break;
                }
            }
        }
        let digits = String::from_utf8(kept).unwrap();
        let digits = digits.trim_end_matches('0');
        Decimal {
            neg: self.neg,
            digits: if digits.is_empty() {
                "0".into()
            } else {
                digits.to_string()
            },
            point,
        }
    }

    /// Rounds half away from zero to `places` decimals (the result keeps its sign unless it becomes zero).
    pub fn round_places(&self, places: i32) -> Decimal {
        if self.is_zero() {
            return self.clone();
        }
        let n = self.point + places;
        if n > 0 {
            return self.round_sig(n as usize);
        }
        let up = n == 0 && self.digits.as_bytes()[0] >= b'5';
        Decimal {
            neg: self.neg,
            digits: if up { "1".into() } else { "0".into() },
            point: if up { 1 - places } else { 1 },
        }
    }

    /// Plain digits with a period: "12345.678", "0.00012".
    pub fn plain(&self) -> String {
        let sign = if self.neg { "-" } else { "" };
        if self.is_zero() {
            return "0".into();
        }
        let d = &self.digits;
        let body = if self.point <= 0 {
            format!("0.{}{}", "0".repeat((-self.point) as usize), d)
        } else if self.point as usize >= d.len() {
            format!("{}{}", d, "0".repeat(self.point as usize - d.len()))
        } else {
            format!(
                "{}.{}",
                &d[..self.point as usize],
                &d[self.point as usize..]
            )
        };
        format!("{sign}{body}")
    }

    /// "1.2345e-7"; with `engineering` the exponent is a multiple of three and the mantissa is 1 to 999.
    pub fn scientific(&self, engineering: bool) -> String {
        if self.is_zero() {
            return "0".into();
        }
        let sign = if self.neg { "-" } else { "" };
        let e = self.exponent();
        let (int_len, exp) = if engineering {
            let shifted = e.rem_euclid(3);
            (1 + shifted as usize, e - shifted)
        } else {
            (1, e)
        };
        let mut digits = self.digits.clone();
        while digits.len() < int_len {
            digits.push('0');
        }
        let (int, frac) = digits.split_at(int_len);
        let mant = if frac.is_empty() {
            int.to_string()
        } else {
            format!("{int}.{frac}")
        };
        format!("{sign}{mant}e{exp}")
    }
}

/// Applies locale separators to a number written with a period and no grouping ("-1234.5", "1.5e-7").
pub(crate) fn localize(number: &str, locale: &Locale) -> String {
    let (mantissa, exp) = match number.find('e') {
        Some(i) => (&number[..i], &number[i..]),
        None => (number, ""),
    };
    let (neg, mantissa) = match mantissa.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, mantissa),
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    match locale.group {
        Some(sep) if int.len() > 3 && exp.is_empty() => {
            let first = int.len() % 3;
            if first > 0 {
                out.push_str(&int[..first]);
            }
            for (i, chunk) in int.as_bytes()[first..].chunks(3).enumerate() {
                if i > 0 || first > 0 {
                    out.push(sep);
                }
                out.push_str(std::str::from_utf8(chunk).unwrap());
            }
        }
        _ => out.push_str(int),
    }
    if !frac.is_empty() {
        out.push(locale.decimal);
        out.push_str(frac);
    }
    out.push_str(exp);
    out
}

/// Formats `d` for display. `exact` numbers keep every digit unless a notation is forced.
pub(crate) fn format_decimal(
    d: &Decimal,
    exact: bool,
    notation: Notation,
    digits: usize,
) -> String {
    let rounded = if exact && notation == Notation::Auto {
        d.clone()
    } else {
        d.round_sig(digits.max(1))
    };
    match notation {
        Notation::Scientific => rounded.scientific(false),
        Notation::Engineering => rounded.scientific(true),
        Notation::Plain => rounded.plain(),
        Notation::Auto => {
            let e = rounded.exponent();
            let too_small = e < -6;
            let too_big = if exact {
                rounded.digits.len() > 60 || e >= 60
            } else {
                // Past the shown digits an integer would be padded with zeros that look exact.
                e >= 15 || e >= digits as i32
            };
            if !rounded.is_zero() && (too_small || too_big) {
                // Hundreds of digits before the exponent say nothing; `Answer::exact` keeps them all.
                rounded.round_sig(digits.max(1)).scientific(false)
            } else {
                rounded.plain()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::parse(s).unwrap()
    }

    #[test]
    fn plain_round_trips() {
        assert_eq!(d("12345.678").plain(), "12345.678");
        assert_eq!(d("0.00012").plain(), "0.00012");
        assert_eq!(d("-0.5").plain(), "-0.5");
        assert_eq!(d("1500").plain(), "1500");
        assert_eq!(d("000.50").plain(), "0.5");
        assert_eq!(d("0").plain(), "0");
        assert_eq!(d("1.5e-7").plain(), "0.00000015");
        assert_eq!(d("2e3").plain(), "2000");
    }

    #[test]
    fn sums_are_exact() {
        let sum = |v: &[&str]| {
            Decimal::sum(&v.iter().map(|s| d(s)).collect::<Vec<_>>())
                .unwrap()
                .plain()
        };
        assert_eq!(sum(&["0.1", "0.2"]), "0.3");
        assert_eq!(sum(&["1200", "450.5", "14400"]), "16050.5");
        assert_eq!(sum(&["-1.5", "1.5"]), "0");
        assert_eq!(sum(&["-3", "1"]), "-2");
        assert_eq!(
            sum(&["1000000000000000000000", "0.001"]),
            "1000000000000000000000.001"
        );
        assert_eq!(sum(&["0.001", "0.0005"]), "0.0015");
        assert!(Decimal::sum(&[d("1e40"), d("1")]).is_none());
    }

    #[test]
    fn rounds_half_away_and_carries() {
        assert_eq!(d("0.333333333").round_sig(6).plain(), "0.333333");
        assert_eq!(d("2.5").round_sig(1).plain(), "3");
        assert_eq!(d("99.96").round_sig(3).plain(), "100");
        assert_eq!(d("-1.25").round_sig(2).plain(), "-1.3");
        assert_eq!(d("123456").round_sig(2).plain(), "120000");
    }

    #[test]
    fn scientific_and_engineering() {
        assert_eq!(
            d("1204400000000000000000000").scientific(false),
            "1.2044e24"
        );
        assert_eq!(d("0.00006").scientific(false), "6e-5");
        assert_eq!(d("12345").scientific(true), "12.345e3");
        assert_eq!(d("0.00006").scientific(true), "60e-6");
        assert_eq!(d("1000").scientific(true), "1e3");
        assert_eq!(d("100").scientific(true), "100e0");
    }

    #[test]
    fn locale_separators() {
        let us = Locale::en_us();
        let de = Locale::de_de();
        assert_eq!(localize("1234567.891", &us), "1,234,567.891");
        assert_eq!(localize("1234567.891", &de), "1.234.567,891");
        assert_eq!(localize("-999", &us), "-999");
        assert_eq!(localize("-1000", &us), "-1,000");
        assert_eq!(localize("1.5e-7", &de), "1,5e-7");
        assert_eq!(localize("123456", &Locale::plain()), "123456");
    }

    #[test]
    fn auto_notation_matches_the_quick_answer_thresholds() {
        let auto = |s: &str, exact: bool| format_decimal(&d(s), exact, Notation::Auto, 6);
        assert_eq!(auto("0.3333333333", false), "0.333333");
        assert_eq!(auto("0.0000001234567", false), "1.23457e-7");
        assert_eq!(auto("1234567890123456", false), "1.23457e15");
        assert_eq!(auto("18446744073709551616", true), "18446744073709551616");
        assert_eq!(auto("0.000001", false), "0.000001");
    }
}
