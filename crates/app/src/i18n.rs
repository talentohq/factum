//! The interface texts.
//!
//! - `share/app/i18n/<lang>.toml` (embedded), overlaid by `~/.config/factum/i18n/<lang>.toml`.
//!   The key is the English text exactly as it appears in the QML; anything missing stays in English.
//! - A plural text uses the English plural form as its key and, as its value, a table with the
//!   language's forms (`one`, `few`, `many`, `other`), chosen with the CLDR rules:
//!   `"%1 invoices" = { one = "%1 faktura", few = "%1 faktury", many = "%1 faktur" }`.
//!   A plain string value is enough for two-form languages (one and many).

use std::collections::HashMap;

pub const EMBEDDED: &[(&str, &str)] = &[
    ("es", include_str!("../../../share/app/i18n/es.toml")),
    ("de", include_str!("../../../share/app/i18n/de.toml")),
    ("fr", include_str!("../../../share/app/i18n/fr.toml")),
    ("it", include_str!("../../../share/app/i18n/it.toml")),
    ("pt", include_str!("../../../share/app/i18n/pt.toml")),
    ("nl", include_str!("../../../share/app/i18n/nl.toml")),
    ("pl", include_str!("../../../share/app/i18n/pl.toml")),
];

/// Phrases that come from code rather than QML (the short status in the list,
/// `factum_core::invoices::relative`): they must be in every language too.
#[cfg_attr(not(test), allow(dead_code))]
pub const CODE_KEYS: &[&str] = &[
    "credit note",
    "draft",
    "void",
    "accepted",
    "rejected",
    "expired",
    "converted",
    "paid %1",
    "paid",
    "%1 day overdue",
    "%1 days overdue",
    "due today",
    "due tomorrow",
    "due in %1 day",
    "due in %1 days",
    "no due date",
];

#[derive(Debug, Clone)]
enum Text {
    Plain(String),
    Plural(HashMap<String, String>),
}

#[derive(Debug, Clone, Default)]
pub struct Strings {
    lang: String,
    texts: HashMap<String, Text>,
    /// factum's messages (errors, warnings, history), in English with `{}` for what varies:
    /// `[messages]` in the language file. The terminal and agents keep the English.
    messages: Vec<(String, String)>,
}

/// The values for the `{}` of `template` in `text`, if it matches (each `{}` takes as little as
/// it can, the last one the rest).
pub fn match_template(template: &str, text: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = template.split("{}").collect();
    if parts.len() == 1 {
        return (template == text).then(Vec::new);
    }
    let mut rest = text.strip_prefix(parts[0])?;
    let mut values = vec![];
    for (i, part) in parts.iter().enumerate().skip(1) {
        let last = i == parts.len() - 1;
        let at = if last {
            if !rest.ends_with(part) {
                return None;
            }
            rest.len() - part.len()
        } else if part.is_empty() {
            return None;
        } else {
            rest.find(part)?
        };
        values.push(rest[..at].to_string());
        rest = &rest[at + part.len()..];
    }
    rest.is_empty().then_some(values)
}

/// Fills `{}` in order, or `{1}`, `{2}`… by position (a translation may reorder them).
fn fill(translation: &str, values: &[String]) -> String {
    let mut out = translation.to_string();
    for (i, v) in values.iter().enumerate() {
        out = out.replace(&format!("{{{}}}", i + 1), v);
    }
    for v in values {
        if let Some(at) = out.find("{}") {
            out.replace_range(at..at + 2, v);
        }
    }
    out
}

/// What a person in the window does not need: the terminal command in brackets
/// ("… (factum client edit acme --address …)").
pub fn without_commands(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(" (factum ") {
        out.push_str(&rest[..at]);
        match rest[at..].find(')') {
            Some(end) => rest = &rest[at + end + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The CLDR plural category of an integer in a language: "one", "few", "many" or "other".
/// Integers only, which is all the interface counts.
pub fn plural_category(lang: &str, n: i64) -> &'static str {
    let n = n.unsigned_abs();
    match lang {
        // Polish: 1 · 2–4 (except 12–14) · the rest.
        "pl" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                "few"
            } else {
                "many"
            }
        }
        // French: 0 and 1 are singular ("0 facture").
        "fr" => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        // Japanese, Chinese, Korean…: a single form.
        "ja" | "zh" | "ko" | "vi" | "th" | "id" => "other",
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

/// A text in English and in every language factum has, for searching: someone with the window
/// in English may still type "cliente".
pub fn in_every_language(english: &str) -> String {
    static ALL: std::sync::OnceLock<Vec<Strings>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| EMBEDDED.iter().map(|(l, _)| Strings::load(l)).collect());
    let mut out = english.split_once('|').map_or(english, |(_, e)| e).to_string();
    for s in all {
        out.push(' ');
        out.push_str(&s.t(english));
    }
    out
}

impl Strings {
    pub fn load(lang: &str) -> Strings {
        let embedded = EMBEDDED.iter().find(|(l, _)| *l == lang).map(|(_, s)| s.to_string());
        let user = std::fs::read_to_string(factum_core::paths::config_dir().join(format!("i18n/{lang}.toml"))).ok();
        let mut texts = HashMap::new();
        let mut messages: Vec<(String, String)> = vec![];
        for src in [embedded, user].into_iter().flatten() {
            if let Ok(t) = src.parse::<toml::Table>() {
                for (k, v) in t {
                    if k == "messages" {
                        if let toml::Value::Table(m) = v {
                            for (en, tr) in m {
                                if let Some(tr) = tr.as_str() {
                                    messages.retain(|(e, _)| *e != en);
                                    messages.push((en, tr.to_string()));
                                }
                            }
                        }
                        continue;
                    }
                    match v {
                        toml::Value::String(s) => {
                            texts.insert(k, Text::Plain(s));
                        }
                        toml::Value::Table(forms) => {
                            let forms = forms
                                .into_iter()
                                .filter_map(|(f, v)| v.as_str().map(|s| (f, s.to_string())))
                                .collect();
                            texts.insert(k, Text::Plural(forms));
                        }
                        _ => {}
                    }
                }
            }
        }
        // The most specific templates first (fewer gaps, more fixed text).
        messages.sort_by_key(|(en, _)| std::cmp::Reverse(en.replace("{}", "").len()));
        Strings {
            lang: lang.to_string(),
            texts,
            messages,
        }
    }

    /// One of factum's messages in this language, without terminal commands. Unknown → English.
    pub fn msg(&self, english: &str) -> String {
        let text = without_commands(english.trim());
        // "D-1 cannot be issued yet: reason; reason." — each reason on its own.
        if let Some(v) = match_template("{} cannot be issued yet: {}.", &text) {
            let reasons: Vec<String> = v[1].split("; ").map(|r| self.one(r)).collect();
            let head = self.one("{} cannot be issued yet: {}.");
            return fill(&head, &[v[0].clone(), reasons.join("; ")]);
        }
        self.one(&text)
    }

    fn one(&self, text: &str) -> String {
        if let Some((_, tr)) = self.messages.iter().find(|(en, _)| en == text) {
            return tr.clone();
        }
        for (en, tr) in &self.messages {
            if en.contains("{}")
                && let Some(values) = match_template(en, text)
            {
                return fill(tr, &values);
            }
        }
        text.to_string()
    }

    pub fn t(&self, english: &str) -> String {
        match self.texts.get(english) {
            Some(Text::Plain(s)) => s.clone(),
            Some(Text::Plural(f)) => f
                .get("other")
                .or_else(|| f.values().next())
                .cloned()
                .unwrap_or_else(|| english.into()),
            // "quote|Issued": a phrase with context (the grammatical gender of "quote"). Untranslated,
            // it falls back to the part after the bar.
            None => english.split_once('|').map_or(english, |(_, e)| e).into(),
        }
    }

    /// `tn(5, "%1 invoice", "%1 invoices")` → "5 faktur", with `%1` filled in.
    pub fn tn(&self, n: i64, one: &str, many: &str) -> String {
        let cat = plural_category(&self.lang, n);
        let pick = match self.texts.get(many) {
            Some(Text::Plural(forms)) => forms
                .get(cat)
                .or_else(|| forms.get("other"))
                .or_else(|| forms.get("many"))
                .cloned()
                .unwrap_or_else(|| many.into()),
            // Two forms: the "one" form under its own key, the "many" form under its own.
            _ if cat == "one" => self.t(one),
            _ => self.t(many),
        };
        pick.replace("%1", &n.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every message in share/app/messages.txt (bin/messages) is translated in every language,
    /// with the same number of gaps, and nothing stale is left.
    #[test]
    fn every_message_is_in_every_language() {
        let catalogue: Vec<&str> = include_str!("../../../share/app/messages.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .collect();
        let gaps = |t: &str| t.matches("{}").count() + (1..=9).filter(|i| t.contains(&format!("{{{i}}}"))).count();
        let mut problems = vec![];
        for (lang, src) in EMBEDDED {
            let table: toml::Table = src.parse().unwrap();
            let m = table
                .get("messages")
                .and_then(|v| v.as_table())
                .cloned()
                .unwrap_or_default();
            for en in &catalogue {
                match m.get(*en).and_then(|v| v.as_str()) {
                    None => problems.push(format!("{lang}: missing {en:?}")),
                    Some(tr) if gaps(tr) != gaps(en) => {
                        problems.push(format!("{lang}: gaps differ in {en:?} → {tr:?}"))
                    }
                    _ => {}
                }
            }
            for k in m.keys() {
                if !catalogue.contains(&k.as_str()) {
                    problems.push(format!("{lang}: stale {k:?}"));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} problems:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }

    #[test]
    fn messages_by_template() {
        let s = Strings {
            lang: "es".into(),
            texts: HashMap::new(),
            messages: vec![
                (
                    "{} cannot be issued yet: {}.".into(),
                    "{} aún no se puede emitir: {}.".into(),
                ),
                ("{}'s address is incomplete".into(), "falta la dirección de {}".into()),
                ("it has no lines".into(), "no tiene líneas".into()),
                (
                    "Payment {} of {} {} recorded on {}".into(),
                    "Cobro {1} de {2} {3} en la {4}".into(),
                ),
            ],
        };
        assert_eq!(
            s.msg("D-1 cannot be issued yet: Acme SL's address is incomplete (factum client edit acme --address … --city …); it has no lines (factum invoice add-line D-1 …)."),
            "D-1 aún no se puede emitir: falta la dirección de Acme SL; no tiene líneas."
        );
        assert_eq!(
            s.msg("Payment P-7 of 248.00 EUR recorded on 2026-001"),
            "Cobro P-7 de 248.00 EUR en la 2026-001"
        );
        assert_eq!(s.msg("Something new"), "Something new");
        assert_eq!(
            match_template("a {} b {}", "a x b y z"),
            Some(vec!["x".into(), "y z".into()])
        );
    }

    #[test]
    fn polish_has_three_forms() {
        let s = Strings {
            lang: "pl".into(),
            messages: vec![],
            texts: HashMap::from([(
                "%1 invoices".to_string(),
                Text::Plural(HashMap::from([
                    ("one".into(), "%1 faktura".into()),
                    ("few".into(), "%1 faktury".into()),
                    ("many".into(), "%1 faktur".into()),
                ])),
            )]),
        };
        let f = |n| s.tn(n, "%1 invoice", "%1 invoices");
        assert_eq!(f(1), "1 faktura");
        assert_eq!(f(2), "2 faktury");
        assert_eq!(f(5), "5 faktur");
        assert_eq!(f(12), "12 faktur");
        assert_eq!(f(22), "22 faktury");
        assert_eq!(f(0), "0 faktur");
    }

    #[test]
    fn two_forms_and_french_zero() {
        assert_eq!(plural_category("fr", 0), "one");
        assert_eq!(plural_category("es", 0), "other");
        assert_eq!(plural_category("de", 1), "one");
        let en = Strings::default();
        assert_eq!(en.tn(1, "%1 invoice", "%1 invoices"), "1 invoice");
        assert_eq!(en.tn(3, "%1 invoice", "%1 invoices"), "3 invoices");
    }
}
