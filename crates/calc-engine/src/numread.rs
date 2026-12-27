//! Reads the numbers a person typed the way their locale writes them, so that what the app prints can be typed
//! back: in a decimal-comma locale `2,5` is two and a half and `1.000` is one thousand.
//!
//! Output is the text fend-core reads: period decimal point, no grouping. A number whose separators fit no
//! reading is an error, never a guess: `1,5` typed where `,` groups thousands would otherwise be fifteen.

use std::ops::Range;

use crate::error::{ErrorKind, EvalError};
use crate::options::Locale;

const NARROW_NBSP: char = '\u{202f}';

/// Text with its numbers rewritten, and what is needed to point back into the text it came from.
pub(crate) struct Read {
    pub text: String,
    /// (byte range in the input, byte range in `text`) of every rewritten number, in order.
    edits: Vec<(Range<usize>, Range<usize>)>,
}

impl Read {
    /// Text that is already in the form fend-core reads (definitions of earlier results).
    pub fn unchanged(text: &str) -> Read {
        Read {
            text: text.to_string(),
            edits: Vec::new(),
        }
    }

    /// A byte position in `text` as a byte position in the input. A position inside a rewritten number maps to
    /// its start, or its end when `end` is set.
    pub fn to_input(&self, pos: usize, end: bool) -> usize {
        let mut delta: isize = 0;
        for (from, to) in &self.edits {
            if pos < to.start {
                break;
            }
            if pos < to.end {
                return if end { from.end } else { from.start };
            }
            delta = from.end as isize - to.end as isize;
        }
        (pos as isize + delta) as usize
    }

    pub fn span_to_input(&self, span: Range<usize>) -> Range<usize> {
        self.to_input(span.start, false)..self.to_input(span.end, true)
    }
}

/// Rewrites every number in `input` for `locale`.
pub(crate) fn read_numbers(input: &str, locale: &Locale) -> Result<Read, EvalError> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let byte = |i: usize| chars.get(i).map_or(input.len(), |&(b, _)| b);
    let mut text = String::with_capacity(input.len());
    let mut edits = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].1;
        let prev_digit_or_word =
            i > 0 && (chars[i - 1].1.is_alphanumeric() || chars[i - 1].1 == '_');
        if c.is_alphabetic() || c == '_' {
            // A name such as x1 or e5 is not a number.
            while i < chars.len() && (chars[i].1.is_alphanumeric() || chars[i].1 == '_') {
                text.push(chars[i].1);
                i += 1;
            }
            continue;
        }
        let starts_number = c.is_ascii_digit()
            || (c == '.' || c == ',')
                && !prev_digit_or_word
                && chars.get(i + 1).is_some_and(|n| n.1.is_ascii_digit())
                && is_decimal_mark(c, locale);
        if !starts_number {
            text.push(c);
            i += 1;
            continue;
        }
        let begin = i;
        i += 1;
        while i < chars.len() {
            let ch = chars[i].1;
            let sep = matches!(ch, '.' | ',' | NARROW_NBSP);
            if ch.is_ascii_digit()
                || sep
                    && chars[i - 1].1.is_ascii_digit()
                    && chars.get(i + 1).is_some_and(|n| n.1.is_ascii_digit())
            {
                i += 1;
            } else {
                break;
            }
        }
        let mut run: String = chars[begin..i].iter().map(|c| c.1).collect();
        let grouped = can_start_groups(&run, &text);
        if grouped {
            while let Some(len) = spaced_group(&chars[i..]) {
                run.extend(chars[i + 1..i + len].iter().map(|c| c.1));
                i += len;
            }
        }
        let span = byte(begin)..byte(i);
        let read = read_run(&run, locale).ok_or_else(|| {
            EvalError::new(
                ErrorKind::Syntax,
                format!(
                    "'{run}' is not a number here: the decimal separator is '{}'",
                    locale.decimal
                ),
                Some(span.clone()),
            )
        })?;
        if read != input[span.clone()] {
            edits.push((span, text.len()..text.len() + read.len()));
        }
        text.push_str(&read);
    }
    Ok(Read { text, edits })
}

/// Whether spaces may group the digits that follow `run`: one to three digits, at the start of the expression or
/// after a sign. After a word they are two numbers, as in `hotel 3 120`.
fn can_start_groups(run: &str, before: &str) -> bool {
    let before = before.trim_end();
    let after_sign = match before.chars().next_back() {
        None => true,
        Some('x' | 'X') => {
            let left = before[..before.len() - 1].chars().next_back();
            left.is_some_and(|c| c == ' ' || c == ')' || c == '%' || c.is_ascii_digit())
        }
        Some(c) => "+-*/^(=:,×÷−·$€£¥".contains(c),
    };
    after_sign && (1..=3).contains(&run.len()) && digits(run) && !run.starts_with('0')
}

/// The length of a space and a group of exactly three digits at the start of `rest`, with the decimals the last
/// group may carry.
fn spaced_group(rest: &[(usize, char)]) -> Option<usize> {
    let digit = |i: usize| rest.get(i).is_some_and(|c| c.1.is_ascii_digit());
    let space = rest
        .first()
        .is_some_and(|c| matches!(c.1, ' ' | '\u{a0}' | NARROW_NBSP));
    if !(space && digit(1) && digit(2) && digit(3)) {
        return None;
    }
    let mut len = 4;
    if rest
        .get(len)
        .is_some_and(|c| c.1.is_alphanumeric() && !c.1.is_alphabetic())
    {
        return None;
    }
    if rest.get(len).is_some_and(|c| matches!(c.1, '.' | ',')) && digit(len + 1) {
        len += 1;
        while digit(len) {
            len += 1;
        }
    }
    Some(len)
}

/// A mark that can begin a number without a leading digit (`.5`, `,5`).
fn is_decimal_mark(c: char, locale: &Locale) -> bool {
    c == locale.decimal || c == '.'
}

/// Digits groups of a thousands-grouped integer: one to three digits that do not start with 0, then groups of
/// exactly three.
fn is_grouped(pieces: &[&str]) -> bool {
    let Some((first, rest)) = pieces.split_first() else {
        return false;
    };
    (1..=3).contains(&first.len()) && !first.starts_with('0') && rest.iter().all(|p| p.len() == 3)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// The run as `digits[.digits]`, or None when its separators fit no reading in `locale`.
fn read_run(run: &str, locale: &Locale) -> Option<String> {
    if run.chars().all(|c| c.is_ascii_digit()) {
        return Some(run.to_string());
    }
    let decimal_comma = locale.decimal == ',';
    if decimal_comma {
        read_decimal_comma(run, locale)
    } else {
        read_decimal_point(run)
    }
}

/// en-US and plain: `.` is the decimal point and `,` groups thousands.
fn read_decimal_point(run: &str) -> Option<String> {
    let (int, frac) = match run.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (run, None),
    };
    if let Some(f) = frac {
        // 1.2.3 is left for fend to refuse; a comma after the point has no reading.
        if f.contains('.') {
            return Some(run.to_string());
        }
        if !(f.is_empty() || digits(f)) {
            return None;
        }
    }
    let int_clean = if int.contains([',', NARROW_NBSP]) {
        let pieces: Vec<&str> = int.split([',', NARROW_NBSP]).collect();
        if !is_grouped(&pieces) || !pieces.iter().all(|p| digits(p)) {
            return None;
        }
        pieces.concat()
    } else {
        int.to_string()
    };
    Some(match frac {
        Some(f) => format!("{int_clean}.{f}"),
        None => int_clean,
    })
}

/// de, fr and the rest: `,` is the decimal separator. `.` groups thousands in de; a period that does not fit
/// the grouping pattern (`3.14`) is read as typed.
fn read_decimal_comma(run: &str, locale: &Locale) -> Option<String> {
    let group = locale.group.unwrap_or(NARROW_NBSP);
    let is_group = |c: char| c == group || c == NARROW_NBSP;
    if let Some((int, frac)) = run.split_once(',') {
        if !digits(frac) {
            return None;
        }
        let int_clean = if int.contains(|c: char| c == '.' || is_group(c)) {
            let pieces: Vec<&str> = int.split(|c: char| c == '.' || is_group(c)).collect();
            if !is_grouped(&pieces) || !pieces.iter().all(|p| digits(p)) {
                return None;
            }
            // Mixed marks (1.000 000,5) are not a grouping anyone writes.
            let first_mark = int.chars().find(|c| !c.is_ascii_digit())?;
            if int.chars().any(|c| !c.is_ascii_digit() && c != first_mark) {
                return None;
            }
            pieces.concat()
        } else {
            int.to_string()
        };
        return Some(format!("{int_clean}.{frac}"));
    }
    // No comma: only periods and group marks.
    let pieces: Vec<&str> = run.split(|c: char| c == '.' || is_group(c)).collect();
    if !pieces.iter().all(|p| digits(p) || p.is_empty()) {
        return None;
    }
    let marks: Vec<char> = run.chars().filter(|c| !c.is_ascii_digit()).collect();
    if marks.iter().any(|&m| m != marks[0]) {
        return None;
    }
    if is_grouped(&pieces) && (marks[0] != '.' || group == '.') {
        return Some(pieces.concat());
    }
    // A single period that is not a grouping is a decimal point typed as such (also a leading `.5`).
    if marks == ['.'] && pieces.len() == 2 {
        return Some(run.to_string());
    }
    None
}
