//! Settings that change how an expression is read or how its result is written.

use std::time::Duration;

/// How trigonometric functions read plain numbers and how inverse functions answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Angle {
    #[default]
    Radians,
    Degrees,
    /// 400 to a full turn.
    Gradians,
}

/// How a number is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Notation {
    /// Plain digits; scientific for approximate values below 1e-6 or from 1e15.
    #[default]
    Auto,
    Plain,
    /// 1.2345e6
    Scientific,
    /// 1.2345e6 with the exponent a multiple of three: 12.345e3
    Engineering,
}

/// Number separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    pub decimal: char,
    /// Thousands separator; None writes digits without grouping.
    pub group: Option<char>,
}

impl Locale {
    pub fn en_us() -> Locale {
        Locale {
            decimal: '.',
            group: Some(','),
        }
    }

    pub fn de_de() -> Locale {
        Locale {
            decimal: ',',
            group: Some('.'),
        }
    }

    pub fn fr_fr() -> Locale {
        Locale {
            decimal: ',',
            group: Some('\u{202f}'),
        }
    }

    /// Period decimal point, no grouping: what scripts and the notepad file format use.
    pub fn plain() -> Locale {
        Locale {
            decimal: '.',
            group: None,
        }
    }

    /// The separators for a BCP 47 or POSIX tag such as "de-DE", "de_DE.UTF-8" or "fr". Unknown tags give en-US.
    pub fn from_tag(tag: &str) -> Locale {
        let lang = tag
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match lang.as_str() {
            "de" | "es" | "it" | "nl" | "pt" | "tr" | "id" | "da" | "el" => Locale::de_de(),
            "fr" | "ru" | "pl" | "cs" | "sv" | "nb" | "no" | "fi" | "uk" | "hu" | "sk" | "bg" => {
                Locale::fr_fr()
            }
            "c" | "posix" => Locale::plain(),
            _ => Locale::en_us(),
        }
    }

    /// A number written with a period and no grouping ("-1234.5"), with these separators. Other text, such as
    /// "1/3", comes back as it is.
    pub fn write(&self, plain: &str) -> String {
        match crate::numfmt::Decimal::parse(plain) {
            Some(_) => crate::numfmt::localize(plain, self),
            None => plain.to_string(),
        }
    }

    /// From LC_ALL, LC_NUMERIC, then LANG.
    pub fn from_env() -> Locale {
        for key in ["LC_ALL", "LC_NUMERIC", "LANG"] {
            if let Ok(v) = std::env::var(key)
                && !v.is_empty()
            {
                return Locale::from_tag(&v);
            }
        }
        Locale::en_us()
    }
}

impl Default for Locale {
    fn default() -> Self {
        Locale::en_us()
    }
}

/// Everything a caller can set on a [`crate::Context`].
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub angle: Angle,
    pub notation: Notation,
    /// Significant digits for approximate results.
    pub digits: usize,
    pub locale: Locale,
    /// An evaluation that runs longer fails with `ErrorKind::Timeout`. None means no limit.
    pub time_limit: Option<Duration>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            angle: Angle::Radians,
            notation: Notation::Auto,
            digits: 10,
            locale: Locale::en_us(),
            time_limit: Some(Duration::from_millis(500)),
        }
    }
}
