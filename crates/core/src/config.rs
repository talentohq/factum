//! Layered configuration: the package defaults (`share/defaults/config.toml`, embedded in the
//! binary), overlaid with `~/.config/factum/config.toml`, which only holds the changed keys. An
//! unknown key is a warning, not an error: help without blocking.

use crate::error::{Error, Result, Warning};
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml::{Table, Value};

/// The defaults file, exactly as installed in `/usr/share/factum/defaults/`.
pub const DEFAULTS: &str = include_str!("../../../share/defaults/config.toml");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub general: General,
    pub invoice: InvoiceDefaults,
    /// Numbering series by name: `invoice`, `credit_note` and any the user adds.
    pub series: std::collections::BTreeMap<String, Series>,
    pub reminders: Reminders,
    pub pdf: Pdf,
}

/// How the PDF looks without touching the template: the template's knobs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pdf {
    pub logo_position: String,
    pub accent: String,
    pub font: Vec<String>,
    pub display_font: Vec<String>,
    pub size: String,
    pub paper: String,
    pub show_qr: bool,
    pub footer: String,
}

impl Pdf {
    /// The knobs as Typst inputs (`knob.<name>`), as the template reads them.
    pub fn knobs(&self) -> Vec<(String, String)> {
        vec![
            ("logo-position".into(), self.logo_position.clone()),
            ("accent".into(), self.accent.clone()),
            ("font".into(), self.font.join(",")),
            ("display-font".into(), self.display_font.join(",")),
            ("size".into(), self.size.clone()),
            ("paper".into(), self.paper.clone()),
            ("show-qr".into(), self.show_qr.to_string()),
            ("footer".into(), self.footer.clone()),
        ]
    }

    /// What doesn't make sense in `[pdf]`, with its key and why. Used by `factum check` and by
    /// the PDF (which then falls back to that key's default and warns).
    pub fn problems(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![];
        if !["left", "right"].contains(&self.logo_position.as_str()) {
            out.push((
                "logo_position",
                format!("`{}` is not \"left\" or \"right\".", self.logo_position),
            ));
        }
        let hex = |c: &str| {
            c.strip_prefix('#')
                .is_some_and(|h| (h.len() == 6 || h.len() == 3) && h.chars().all(|x| x.is_ascii_hexdigit()))
        };
        if !(self.accent == "auto" || self.accent == "none" || hex(&self.accent)) {
            out.push((
                "accent",
                format!(
                    "`{}` is not \"auto\", \"none\" or a hex colour like \"#1f6b52\".",
                    self.accent
                ),
            ));
        }
        let size_ok = self
            .size
            .strip_suffix("pt")
            .and_then(|n| n.trim().parse::<f64>().ok())
            .is_some_and(|n| (5.0..=20.0).contains(&n));
        if !size_ok {
            out.push((
                "size",
                format!(
                    "`{}` is not a size in points between 5pt and 20pt, like \"9.5pt\".",
                    self.size
                ),
            ));
        }
        if !["a4", "us-letter"].contains(&self.paper.as_str()) {
            out.push(("paper", format!("`{}` is not \"a4\" or \"us-letter\".", self.paper)));
        }
        if self.font.is_empty() {
            out.push(("font", "The font list is empty.".into()));
        }
        if self.display_font.is_empty() {
            out.push(("display_font", "The font list is empty.".into()));
        }
        out
    }

    /// A copy with the defaults wherever there are problems.
    pub fn sane(&self) -> Pdf {
        let def = Config::from_sources(None, "").expect("defaults").config.pdf;
        let mut p = self.clone();
        for (k, _) in self.problems() {
            match k {
                "logo_position" => p.logo_position = def.logo_position.clone(),
                "accent" => p.accent = def.accent.clone(),
                "size" => p.size = def.size.clone(),
                "paper" => p.paper = def.paper.clone(),
                "font" => p.font = def.font.clone(),
                _ => p.display_font = def.display_font.clone(),
            }
        }
        p
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Reminders {
    /// Days overdue from which levels 1, 2 and 3 apply.
    pub levels: [i64; 3],
}

impl Reminders {
    /// The level that applies for these days overdue (0 if none yet).
    pub fn level_for(&self, days_overdue: i64) -> u8 {
        self.levels.iter().filter(|d| days_overdue >= **d).count() as u8
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Series {
    /// Number template: `{year}`, `{yy}`, `{n}` and `{n:03}` (zero-padded), plus literal text.
    pub pattern: String,
    /// `yearly` (restarts every year) or `never`.
    pub reset: String,
    /// First number to use: to carry on where you left off (in the current year if `yearly`).
    pub start: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct General {
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InvoiceDefaults {
    pub currency: String,
    pub payment_days: u32,
    /// An issued invoice can be reopened while it is neither sent nor paid.
    pub reopen: bool,
    /// Days a quote is valid.
    pub quote_days: u32,
}

/// Resolved configuration and the warnings collected along the way.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub config: Config,
    pub warnings: Vec<Warning>,
}

impl Config {
    /// Reads the defaults and the user's file, if it exists.
    pub fn load() -> Result<Loaded> {
        Self::load_from(&crate::paths::user_config_file())
    }

    pub fn load_from(user_file: &Path) -> Result<Loaded> {
        let user = match std::fs::read_to_string(user_file) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Self::from_sources(user.as_deref(), &user_file.display().to_string())
    }

    pub fn from_sources(user: Option<&str>, user_name: &str) -> Result<Loaded> {
        let mut merged: Table = DEFAULTS.parse().expect("defaults are valid TOML");
        let mut warnings = vec![];
        if let Some(src) = user {
            let user: Table = src.parse().map_err(|e: toml::de::Error| {
                Error::invalid(
                    "config_syntax",
                    format!("{user_name} is not valid TOML: {}", e.message()),
                )
                .field(user_name)
                .hint("Fix the file or move it away; `factum help config` explains the format.")
            })?;
            overlay(&mut merged, user, "", &mut warnings);
        }
        let config: Config = Value::Table(merged).try_into().map_err(|e: toml::de::Error| {
            Error::invalid("config_value", format!("{user_name}: {}", e.message()))
                .field(user_name)
                .hint("`factum help config` lists every key with its type.")
        })?;
        Ok(Loaded { config, warnings })
    }

    /// The resulting configuration, as TOML.
    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Effective language for people: config → Omarchy → LANG → English.
    pub fn language(&self) -> String {
        resolve_language(&self.general.language)
    }
}

/// Puts the user's keys over the package's. Keys that don't exist in the package are ignored
/// with a warning: most likely a typo.
fn overlay(base: &mut Table, user: Table, prefix: &str, warnings: &mut Vec<Warning>) {
    for (k, v) in user {
        let path = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(u)) => overlay(b, u, &path, warnings),
            (Some(slot), v) => *slot = v,
            // New series: filled in from the invoice series.
            (None, Value::Table(u)) if prefix == "series" => {
                let mut t = match base.get("invoice") {
                    Some(Value::Table(inv)) => inv.clone(),
                    _ => Table::new(),
                };
                overlay(&mut t, u, &path, warnings);
                base.insert(k, Value::Table(t));
            }
            (None, _) => warnings.push(
                Warning::new(
                    "unknown_config_key",
                    format!("Unknown setting `{path}` in your config.toml; it is ignored."),
                )
                .hint("`factum help config` lists the valid keys."),
            ),
        }
    }
}

pub fn resolve_language(setting: &str) -> String {
    let pick = |s: &str| {
        let code: String = s
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect::<String>()
            .to_lowercase();
        (code.len() == 2).then_some(code)
    };
    if setting != "auto"
        && let Some(c) = pick(setting)
    {
        return c;
    }
    let omarchy = std::env::home_dir().map(|h| h.join(".config/omarchy/language"));
    if let Some(c) = omarchy
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| pick(&s))
    {
        return c;
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(c) = std::env::var(var)
            .ok()
            .filter(|v| v != "C" && v != "POSIX")
            .and_then(|v| pick(&v))
        {
            return c;
        }
    }
    "en".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_alone() {
        let l = Config::from_sources(None, "x").unwrap();
        assert_eq!(l.config.invoice.currency, "EUR");
        assert_eq!(l.config.invoice.payment_days, 30);
        assert!(l.warnings.is_empty());
    }

    #[test]
    fn user_overrides_only_what_it_says() {
        let l = Config::from_sources(Some("[invoice]\npayment_days = 15\n"), "x").unwrap();
        assert_eq!(l.config.invoice.payment_days, 15);
        assert_eq!(l.config.invoice.currency, "EUR");
    }

    #[test]
    fn unknown_key_warns_but_works() {
        let l = Config::from_sources(Some("[invoice]\npayment_dayz = 15\n"), "x").unwrap();
        assert_eq!(l.config.invoice.payment_days, 30);
        assert_eq!(l.warnings[0].code, "unknown_config_key");
        assert!(l.warnings[0].message.contains("invoice.payment_dayz"));
    }

    #[test]
    fn bad_type_is_an_error_with_hint() {
        let e = Config::from_sources(Some("[invoice]\npayment_days = \"soon\"\n"), "x").unwrap_err();
        assert_eq!(e.code, "config_value");
        assert!(e.hint.is_some());
        let e = Config::from_sources(Some("[invoice\n"), "x").unwrap_err();
        assert_eq!(e.code, "config_syntax");
    }

    #[test]
    fn series_can_be_changed_and_added() {
        let l = Config::from_sources(
            Some("[series.invoice]\nstart = 15\n[series.other-brand]\npattern = \"B{year}-{n:03}\"\n"),
            "x",
        )
        .unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.config.series["invoice"].start, 15);
        assert_eq!(l.config.series["invoice"].pattern, "{year}-{n:03}");
        assert_eq!(
            l.config.series["other-brand"].reset, "yearly",
            "inherits what it doesn't set"
        );
        assert_eq!(l.config.series["credit_note"].pattern, "R{year}-{n:03}");
    }

    #[test]
    fn pdf_knobs_and_their_problems() {
        let l = Config::from_sources(Some("[pdf]\nlogo_position = \"right\"\nsize = \"11pt\"\n"), "x").unwrap();
        assert!(l.warnings.is_empty());
        assert!(l.config.pdf.problems().is_empty());
        assert!(l.config.pdf.knobs().contains(&("logo-position".into(), "right".into())));
        let l = Config::from_sources(
            Some("[pdf]\nlogo_position = \"top\"\naccent = \"green\"\nsize = \"11\"\n"),
            "x",
        )
        .unwrap();
        let keys: Vec<_> = l.config.pdf.problems().into_iter().map(|p| p.0).collect();
        assert_eq!(keys, ["logo_position", "accent", "size"]);
        let s = l.config.pdf.sane();
        assert_eq!(
            (s.logo_position.as_str(), s.accent.as_str(), s.size.as_str()),
            ("left", "auto", "9.5pt")
        );
    }

    #[test]
    fn explicit_language_wins() {
        assert_eq!(resolve_language("es"), "es");
        assert_eq!(resolve_language("pt_BR"), "pt");
    }
}
