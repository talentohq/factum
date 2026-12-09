//! `factum check`: goes over the text files (yours and your AI's) and the data, and reports
//! what is wrong. **It warns, it doesn't block**: `error` only when something can't be read or
//! factum couldn't work with it; everything else is a `warning`.
//!
//! The agent runs it after changing `~/.config/factum/`, and the person whenever they like.

use crate::config::Config;
use crate::error::Warning;
use crate::formats::Format;
use crate::invoices::{self, Status};
use crate::parties;
use crate::policy::Policy;
use crate::tax::{self, Mentions, Treatment};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    /// `error` or `warning`.
    pub severity: &'static str,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The affected file or record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// `true` if there are no errors (warnings don't count).
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub problems: Vec<Problem>,
}

impl Problem {
    pub fn error(e: crate::Error, at: &str) -> Problem {
        Problem {
            severity: "error",
            code: e.code,
            message: e.message,
            hint: e.hint,
            r#where: Some(at.into()),
        }
    }
    pub fn warning(w: Warning, at: &str) -> Problem {
        Problem {
            severity: "warning",
            code: w.code,
            message: w.message,
            hint: w.hint,
            r#where: Some(at.into()),
        }
    }
}

impl Report {
    /// Adds problems checked outside the core (the template, the hooks).
    pub fn extend(&mut self, more: Vec<Problem>) {
        self.problems.extend(more);
        self.errors = self.problems.iter().filter(|p| p.severity == "error").count();
        self.warnings = self.problems.len() - self.errors;
        self.ok = self.errors == 0;
    }
}

struct Collect(Vec<Problem>);

impl Collect {
    fn error(&mut self, e: crate::Error, at: &str) {
        self.0.push(Problem {
            severity: "error",
            code: e.code,
            message: e.message,
            hint: e.hint,
            r#where: Some(at.into()),
        });
    }
    fn warn(&mut self, w: Warning, at: &str) {
        self.0.push(Problem {
            severity: "warning",
            code: w.code,
            message: w.message,
            hint: w.hint,
            r#where: Some(at.into()),
        });
    }
}

fn files(dir: &std::path::Path, ext: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == ext))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Checks the files and, if a database is given, the data.
pub fn run(conn: Option<&Connection>, today: &str) -> Report {
    let mut c = Collect(vec![]);
    let cfg_dir = crate::paths::config_dir();

    // Settings.
    let cfg = match Config::load() {
        Ok(l) => {
            for w in l.warnings {
                c.warn(w, "config.toml");
            }
            Some(l.config)
        }
        Err(e) => {
            c.error(e, "config.toml");
            None
        }
    };
    if let Some(cfg) = &cfg {
        // Any year will do: this only tries the pattern out.
        let year = today.get(..4).and_then(|y| y.parse().ok()).unwrap_or(2000);
        for (name, s) in &cfg.series {
            if let Err(e) = crate::issuing::format_number(&s.pattern, year, 1) {
                c.error(e, &format!("config.toml [series.{name}]"));
            }
            for w in crate::issuing::series_warnings(name, s) {
                c.warn(w, &format!("config.toml [series.{name}]"));
            }
        }
        let l = cfg.reminders.levels;
        if !(l[0] <= l[1] && l[1] <= l[2]) {
            c.warn(
                Warning::new("reminder_levels_order", "reminders.levels should go up: [1, 15, 45]."),
                "config.toml [reminders]",
            );
        }
    }
    match Policy::load() {
        Ok((_, ws)) => ws.into_iter().for_each(|w| c.warn(w, "agent.toml")),
        Err(e) => c.error(e, "agent.toml"),
    }

    // The user's taxes, mentions, formats and texts.
    for f in files(&cfg_dir.join("taxes.d"), "toml") {
        let stem = f
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if stem == "mentions" {
            if let Err(e) = Mentions::load() {
                c.error(e, &f.display().to_string());
            }
        } else if let Err(e) = tax::country(&stem) {
            c.error(e, &f.display().to_string());
        }
    }
    for lang in ["en", "es", "de", "fr", "it", "pt", "nl", "pl"] {
        if let Err(e) = Format::load(lang) {
            c.error(e, "formats.toml");
            break;
        }
    }
    for f in files(&cfg_dir.join("texts"), "md") {
        let ok = std::fs::read_to_string(&f)
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| !l.starts_with('#') && !l.trim().is_empty())
                    .map(|l| l.starts_with("Subject:"))
            })
            .unwrap_or(false);
        if !ok {
            c.warn(
                Warning::new(
                    "text_no_subject",
                    "A reminder text should start with a `Subject: …` line.",
                )
                .hint("`factum help reminders` shows the format."),
                &f.display().to_string(),
            );
        }
    }

    // Data.
    if let Some(conn) = conn {
        check_data(conn, today, &mut c);
    }

    let errors = c.0.iter().filter(|p| p.severity == "error").count();
    let warnings = c.0.len() - errors;
    Report {
        ok: errors == 0,
        errors,
        warnings,
        problems: c.0,
    }
}

fn check_data(conn: &Connection, today: &str, c: &mut Collect) {
    let issuer = match parties::issuer(conn) {
        Ok(Some(i)) => i,
        Ok(None) => {
            c.warn(
                Warning::new(
                    "no_issuer",
                    "Your own details are not set, so nothing can be issued yet.",
                )
                .hint("factum issuer set --name … --country … (`factum help` for the rest)"),
                "issuer",
            );
            return;
        }
        Err(e) => {
            c.error(e, "database");
            return;
        }
    };
    for w in parties::issuer_gaps(&issuer) {
        c.warn(w, "issuer");
    }
    if let Ok((country, ws)) = tax::country(&issuer.country) {
        ws.into_iter().for_each(|w| c.warn(w, "issuer"));
        if let Some(note) = country.issuing_note {
            c.warn(Warning::new("issuing_not_supported", note), "issuer");
        }
    }
    if let Ok(clients) = parties::list_clients(conn, false) {
        for cl in clients {
            let at = format!("client {}", cl.slug);
            if Treatment::parse(&cl.treatment_in_effect).is_some_and(|t| t.needs_buyer_vat_id()) && cl.vat_id.is_none()
            {
                c.warn(
                    Warning::new(
                        "client_vat_missing",
                        format!(
                            "{} is invoiced as {} but has no VAT number.",
                            cl.name, cl.treatment_in_effect
                        ),
                    )
                    .hint(format!("factum client edit {} --vat-id …", cl.slug)),
                    &at,
                );
            }
            if cl.address.is_none() || cl.city.is_none() {
                c.warn(
                    Warning::new(
                        "client_no_address",
                        format!("{}'s address is incomplete: their invoices cannot be issued.", cl.name),
                    )
                    .hint(format!("factum client edit {} --address … --city …", cl.slug)),
                    &at,
                );
            }
            if let Ok((_, ws)) = tax::country(&cl.country) {
                ws.into_iter().for_each(|w| c.warn(w, &at));
            }
        }
    }
    if let Ok(page) = invoices::list(conn, &invoices::ListQuery::default(), today) {
        for r in page.items {
            let at = format!("invoice {}", r.id);
            if r.status == Status::Draft {
                if let Ok((doc, _)) = invoices::build(conn, r.internal_id, today) {
                    if doc.tax_currency.is_some() && doc.exchange_rate.is_none() {
                        c.warn(
                            Warning::new(
                                "missing_exchange_rate",
                                format!("Draft {} is in {} and has no exchange rate.", r.id, r.currency),
                            )
                            .hint(format!(
                                "factum invoice edit {} --fx … --fx-date … --fx-source ECB",
                                r.id
                            )),
                            &at,
                        );
                    }
                    if doc.lines.is_empty() {
                        c.warn(
                            Warning::new("draft_no_lines", format!("Draft {} has no lines.", r.id)),
                            &at,
                        );
                    }
                }
            } else {
                let stored: Option<String> = conn
                    .query_row("SELECT pdf FROM invoices WHERE id = ?1", [r.internal_id], |x| x.get(0))
                    .ok()
                    .flatten();
                let has_snapshot: bool = conn
                    .query_row(
                        "SELECT snapshot IS NOT NULL FROM invoices WHERE id = ?1",
                        [r.internal_id],
                        |x| x.get(0),
                    )
                    .unwrap_or(false);
                if has_snapshot && !stored.is_some_and(|p| std::path::Path::new(&p).exists()) {
                    c.warn(
                        Warning::new("pdf_missing", format!("The stored PDF of {} is missing.", r.id)).hint(format!(
                            "factum invoice pdf {} makes it again from its frozen copy.",
                            r.id
                        )),
                        &at,
                    );
                }
            }
        }
    }
    if let Ok(exps) = crate::expenses::list(conn, &crate::expenses::Filter::default()) {
        let own = crate::tax::country(&issuer.country)
            .map(|c| c.0.currency)
            .unwrap_or_else(|_| "EUR".into());
        let missing: Vec<String> = exps
            .iter()
            .filter(|e| e.attachment.is_none())
            .map(|e| e.id.clone())
            .collect();
        if !missing.is_empty() {
            c.warn(
                Warning::new(
                    "expense_no_attachment",
                    format!("{} expense(s) have no receipt: {}.", missing.len(), missing.join(", ")),
                )
                .hint("factum expense attach E-… file.pdf"),
                "expenses",
            );
        }
        for e in exps.iter().filter(|e| e.currency != own && e.exchange_rate.is_none()) {
            c.warn(
                Warning::new(
                    "missing_exchange_rate",
                    format!("{} is in {} and has no exchange rate.", e.id, e.currency),
                )
                .hint(format!(
                    "factum expense edit {} --fx … --fx-date … --fx-source ECB",
                    e.id
                )),
                &format!("expense {}", e.id),
            );
        }
    }
    if let Ok(p) = crate::proposals::pending(conn)
        && !p.is_empty()
    {
        c.warn(
            Warning::new(
                "pending_proposals",
                format!("{} action(s) proposed by an agent are waiting for a yes.", p.len()),
            )
            .hint("They do nothing until confirmed; an old one is harmless."),
            "proposals",
        );
    }
}
