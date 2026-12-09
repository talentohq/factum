//! How numbers, dates and money are written on the document, per language: `share/formats.toml`
//! (embedded), overlaid with `~/.config/factum/formats.toml` if the user has one. Typst can't
//! format per locale, so the template receives ready-made strings.

use crate::{Error, Result, money};
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::{Table, Value};

pub const FORMATS: &str = include_str!("../../../share/formats.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Format {
    pub group: String,
    pub decimal: String,
    pub date: String,
    pub money: String,
    pub percent: String,
    #[serde(default)]
    pub months: Vec<String>,
    /// Short date, without year, for lists: "8 Nov", "8. Nov.".
    #[serde(default = "default_short_date")]
    pub short_date: String,
}

fn default_short_date() -> String {
    "{d} {mon}".into()
}

fn merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

impl Format {
    /// The format for a language (English if there is none), with anything missing taken from English.
    pub fn load(lang: &str) -> Result<Format> {
        let mut all: Table = FORMATS.parse().expect("formats.toml is valid TOML");
        let user = crate::paths::config_dir().join("formats.toml");
        if let Ok(src) = std::fs::read_to_string(&user) {
            let t: Table = src.parse().map_err(|e: toml::de::Error| {
                Error::invalid(
                    "formats_syntax",
                    format!("{} is not valid TOML: {}", user.display(), e.message()),
                )
                .field(user.display().to_string())
            })?;
            merge(&mut all, t);
        }
        let mut sections: BTreeMap<String, Table> = Value::Table(all)
            .try_into()
            .map_err(|e: toml::de::Error| Error::invalid("formats_value", format!("formats: {}", e.message())))?;
        let mut f = sections.remove("en").unwrap_or_default();
        if lang != "en"
            && let Some(t) = sections.remove(lang)
        {
            merge(&mut f, t);
        }
        Value::Table(f)
            .try_into()
            .map_err(|e: toml::de::Error| Error::invalid("formats_value", format!("formats.{lang}: {}", e.message())))
    }

    fn group_digits(&self, int: &str) -> String {
        let mut out = String::new();
        for (i, ch) in int.chars().enumerate() {
            if i > 0 && (int.len() - i).is_multiple_of(3) {
                out.push_str(&self.group);
            }
            out.push(ch);
        }
        out
    }

    /// An exact decimal as text ("8000", "41.2", "-1") written for people: "8.000", "41,2", "−1".
    pub fn decimal(&self, s: &str) -> String {
        let (neg, s) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s),
        };
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        let mut out = String::new();
        if neg {
            out.push('−');
        }
        out.push_str(&self.group_digits(int));
        if !frac.is_empty() {
            out.push_str(&self.decimal);
            out.push_str(frac);
        }
        out
    }

    /// What a person typed ("1.200,50", "12,5", "2.40", "1 000") as a plain decimal for factum
    /// ("1200.50", "12.5", "2.40", "1000"). Only the format changes; nothing is computed.
    ///
    /// People type the way they are used to, not the way the interface writes numbers, so the
    /// separators decide when they can: with both, the last one is the decimal one; a separator
    /// repeated ("1.000.000") groups thousands; a single one followed by other than three digits
    /// ("12,5", "24,20", "2.40") is decimal. Only "1,234" or "1.234" is truly ambiguous: there the
    /// interface language decides.
    pub fn read_typed(&self, typed: &str) -> String {
        let s: String = typed
            .trim()
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '€' | '$' | '£' | '\''))
            .map(|c| if c == '−' { '-' } else { c })
            .collect();
        let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
        let point = |s: &str, sep: char| s.replacen(sep, ".", 1);
        let strip = |s: &str, sep: char| s.replace(sep, "");
        if dots > 0 && commas > 0 {
            let dec = if s.rfind(',') > s.rfind('.') { ',' } else { '.' };
            let group = if dec == ',' { '.' } else { ',' };
            return point(&strip(&s, group), dec);
        }
        let (sep, n) = if dots > 0 { ('.', dots) } else { (',', commas) };
        if n == 0 {
            return s;
        }
        if n > 1 {
            return strip(&s, sep);
        }
        let after = s.len() - s.find(sep).unwrap_or(0) - 1;
        let decimal_here = after != 3 || (sep == ',') == (self.decimal == ",");
        if decimal_here { point(&s, sep) } else { strip(&s, sep) }
    }

    /// Cents with two decimals: 121000 → "1.210,00"; negatives use the typographic minus sign.
    pub fn amount(&self, cents: i64) -> String {
        self.decimal(&money::to_decimal(cents))
    }

    /// Money pattern for the template, with the symbol already in place: "{} €", "€{}".
    pub fn money_pattern(&self, currency: &str) -> String {
        self.money.replace('¤', money::currency_symbol(currency))
    }

    pub fn money(&self, cents: i64, currency: &str) -> String {
        self.money_pattern(currency).replace("{}", &self.amount(cents))
    }

    pub fn percent(&self, rate: &str) -> String {
        self.percent.replace("{}", &self.decimal(rate))
    }

    /// "2026-11-08" → "8 nov", "8. Nov.": `short_date`, for lists.
    pub fn short_date(&self, iso: &str) -> String {
        self.with_pattern(&self.short_date, iso)
    }

    /// "2026-11-30" → "30/11/2026", "30 Nov 2026"…
    pub fn date(&self, iso: &str) -> String {
        self.with_pattern(&self.date, iso)
    }

    fn with_pattern(&self, pattern: &str, iso: &str) -> String {
        let mut it = iso.split('-');
        let (Some(y), Some(m), Some(d)) = (it.next(), it.next(), it.next()) else {
            return iso.to_string();
        };
        let (Ok(mi), Ok(di)) = (m.parse::<usize>(), d.parse::<u32>()) else {
            return iso.to_string();
        };
        let mon = self
            .months
            .get(mi.wrapping_sub(1))
            .cloned()
            .unwrap_or_else(|| m.to_string());
        pattern
            .replace("{dd}", d)
            .replace("{d}", &di.to_string())
            .replace("{mm}", m)
            .replace("{mon}", &mon)
            .replace("{yyyy}", y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_language() {
        let es = Format::load("es").unwrap();
        assert_eq!(es.amount(121000), "1.210,00");
        assert_eq!(es.money(121000, "EUR"), "1.210,00\u{a0}€");
        assert_eq!(es.date("2026-11-30"), "30/11/2026");
        assert_eq!(es.percent("21"), "21\u{a0}%");
        assert_eq!(es.decimal("41.2"), "41,2");
        assert_eq!(es.decimal("8000"), "8.000");
        assert_eq!(es.amount(-303000), "−3.030,00");
        let en = Format::load("en").unwrap();
        assert_eq!(en.money(400000, "USD"), "$4,000.00");
        assert_eq!(en.date("2026-11-02"), "2 Nov 2026");
        let de = Format::load("de").unwrap();
        assert_eq!(de.date("2026-11-02"), "02.11.2026");
        let fr = Format::load("fr").unwrap();
        assert_eq!(fr.amount(100000), "1\u{202f}000,00");
        // A language without its own format uses English.
        assert_eq!(Format::load("sv").unwrap().date("2026-11-02"), "2 Nov 2026");
        // Each language has its own twelve month names.
        assert_eq!(es.months.len(), 12);
    }

    #[test]
    fn reads_what_people_type() {
        let (en, es) = (Format::load("en").unwrap(), Format::load("es").unwrap());
        for f in [&en, &es] {
            // Clear whatever the interface language: a comma or point followed by other than
            // three digits is decimal (a Spaniard with an English desktop types "12,5" hours).
            assert_eq!(f.read_typed("12,5"), "12.5");
            assert_eq!(f.read_typed("24,20"), "24.20");
            assert_eq!(f.read_typed("2.40"), "2.40");
            assert_eq!(f.read_typed("1.200,50"), "1200.50");
            assert_eq!(f.read_typed("1,200.50"), "1200.50");
            assert_eq!(f.read_typed("1.000.000"), "1000000");
            assert_eq!(f.read_typed("1 000 €"), "1000");
            assert_eq!(f.read_typed("−4,5"), "-4.5");
            assert_eq!(f.read_typed("85"), "85");
            assert_eq!(f.read_typed(""), "");
        }
        // Only "1,234" / "1.234" is ambiguous: the interface language decides.
        assert_eq!(en.read_typed("2,400"), "2400");
        assert_eq!(en.read_typed("2.400"), "2.400");
        assert_eq!(es.read_typed("2.400"), "2400");
        assert_eq!(es.read_typed("2,400"), "2.400");
        let fr = Format::load("fr").unwrap();
        assert_eq!(fr.read_typed("1\u{202f}000,50"), "1000.50");
    }
}
