//! Calendar dates without time zones: day numbers, month arithmetic and names.

/// A proleptic Gregorian date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// "2026-12-21"
    pub fn parse_iso(s: &str) -> Option<Date> {
        let mut it = s.split('-');
        let y = it.next()?.parse().ok()?;
        let m = it.next()?.parse().ok()?;
        let d = it.next()?.parse().ok()?;
        if it.next().is_some() {
            return None;
        }
        Date::new(y, m, d)
    }

    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Days since 1970-01-01.
    pub fn to_days(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub fn from_days(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Date { year, month, day }
    }

    pub fn add_days(&self, n: i64) -> Date {
        Date::from_days(self.to_days() + n)
    }

    /// Adds calendar months; a day past the end of the target month moves to its last day (Jan 31 + 1 month = Feb 28).
    pub fn add_months(&self, n: i64) -> Date {
        let total = i64::from(self.year) * 12 + i64::from(self.month) - 1 + n;
        let year = total.div_euclid(12) as i32;
        let month = total.rem_euclid(12) as u32 + 1;
        Date {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
        }
    }

    /// Parses fend's long form: "Monday, 11 January 2027".
    pub fn parse_long(s: &str) -> Option<Date> {
        let s = s.split_once(',').map(|(_, r)| r).unwrap_or(s);
        let mut it = s.split_whitespace();
        let day: u32 = it.next()?.parse().ok()?;
        let month = month_number(it.next()?)?;
        let year: i32 = it.next()?.parse().ok()?;
        Date::new(year, month, day)
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// 1 to 12 for a full or three-letter English month name, any case.
pub fn month_number(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    MONTHS
        .iter()
        .position(|m| *m == lower || (lower.len() == 3 && m.starts_with(&lower)))
        .map(|i| i as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_numbers_match_known_dates() {
        assert_eq!(Date::new(1970, 1, 1).unwrap().to_days(), 0);
        assert_eq!(Date::new(2000, 3, 1).unwrap().to_days(), 11_017);
        assert_eq!(Date::new(2026, 12, 21).unwrap().to_days(), 20_808);
        assert_eq!(Date::from_days(20_808), Date::new(2026, 12, 21).unwrap());
        assert_eq!(Date::from_days(-1), Date::new(1969, 12, 31).unwrap());
    }

    #[test]
    fn month_arithmetic_clamps_to_month_end() {
        let jan31 = Date::new(2027, 1, 31).unwrap();
        assert_eq!(jan31.add_months(1), Date::new(2027, 2, 28).unwrap());
        assert_eq!(
            Date::new(2028, 1, 31).unwrap().add_months(1),
            Date::new(2028, 2, 29).unwrap()
        );
        assert_eq!(jan31.add_months(-2), Date::new(2026, 11, 30).unwrap());
        assert_eq!(
            Date::new(2026, 12, 15).unwrap().add_months(3),
            Date::new(2027, 3, 15).unwrap()
        );
    }

    #[test]
    fn parses_long_and_iso_forms() {
        assert_eq!(
            Date::parse_long("Monday, 11 January 2027"),
            Date::new(2027, 1, 11)
        );
        assert_eq!(Date::parse_iso("2026-02-30"), None);
        assert_eq!(Date::parse_iso("2026-12-21").unwrap().iso(), "2026-12-21");
        assert_eq!(month_number("Sep"), Some(9));
        assert_eq!(month_number("mayo"), None);
    }
}
