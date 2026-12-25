//! Currency rates held in memory. The engine never downloads anything; the app fetches and caches the feed.

use std::collections::HashMap;
use std::sync::Arc;

/// Units of each currency per 1 EUR, and the date they are for.
#[derive(Debug, Clone, PartialEq)]
pub struct Rates {
    date: String,
    per_eur: Arc<HashMap<String, f64>>,
}

impl Rates {
    /// From (ISO code, units per 1 EUR) pairs. EUR itself is added as 1.
    pub fn from_pairs(date: &str, pairs: &[(&str, f64)]) -> Rates {
        let mut per_eur: HashMap<String, f64> = pairs
            .iter()
            .filter(|(_, r)| *r > 0.0 && r.is_finite())
            .map(|(c, r)| (c.to_ascii_uppercase(), *r))
            .collect();
        per_eur.insert("EUR".into(), 1.0);
        Rates {
            date: date.to_string(),
            per_eur: Arc::new(per_eur),
        }
    }

    /// Parses the ECB daily feed: `<Cube time='2026-12-17'>` wrapping `<Cube currency='USD' rate='1.0432'/>`.
    pub fn from_ecb_xml(xml: &str) -> Option<Rates> {
        let date = attr_after(xml, "time=")?;
        let mut pairs = Vec::new();
        let mut rest = xml;
        while let Some(i) = rest.find("currency=") {
            rest = &rest[i..];
            let code = attr_after(rest, "currency=");
            rest = &rest["currency=".len()..];
            let Some(code) = code else { continue };
            // One unreadable rate leaves out that currency, not the whole feed. `rate=` belongs to this
            // entry only when it comes before the next `currency=`.
            let entry = &rest[..rest.find("currency=").unwrap_or(rest.len())];
            if let Some(rate) = attr_after(entry, "rate=").and_then(|r| r.parse::<f64>().ok()) {
                pairs.push((code.to_string(), rate));
            }
        }
        if pairs.is_empty() {
            return None;
        }
        let borrowed: Vec<(&str, f64)> = pairs.iter().map(|(c, r)| (c.as_str(), *r)).collect();
        Some(Rates::from_pairs(date, &borrowed))
    }

    /// The date the rates are for, as the feed wrote it.
    pub fn date(&self) -> &str {
        &self.date
    }

    /// Whether there is a rate for this ISO code.
    pub fn has(&self, code: &str) -> bool {
        self.per_eur(code).is_some()
    }

    pub(crate) fn per_eur(&self, code: &str) -> Option<f64> {
        self.per_eur.get(&code.to_ascii_uppercase()).copied()
    }
}

/// The quoted value following `key` (key='v' or key="v").
fn attr_after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let at = s.find(key)? + key.len();
    let rest = &s[at..];
    let quote = rest.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let body = &rest[1..];
    Some(&body[..body.find(quote)?])
}
