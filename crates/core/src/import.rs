//! Importing invoices from another tool (usually your spreadsheet), the first thing a new user does.
//! The agent turns the Excel or CSV into JSON; factum validates it row by row, creates any
//! missing clients and stores the invoices as **issued, with their original number** (they are
//! not renumbered and get no generated PDF). Then it leaves the series ready to continue with the
//! next number. All or nothing.

use crate::audit::{self, Actor};
use crate::calc;
use crate::config::Config;
use crate::drafts::check_date;
use crate::error::{Error, Result, Warning};
use crate::issuing;
use crate::money;
use crate::parties::{self, ClientPatch};
use crate::tax::Treatment;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportClient {
    pub name: String,
    #[serde(default)]
    pub vat_id: Option<String>,
    pub country: String,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub postcode: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

/// The client: the slug of an existing one, or its details.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ClientRef {
    Slug(String),
    New(ImportClient),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportLine {
    pub name: String,
    #[serde(default)]
    pub quantity: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    pub unit_price: String,
    /// VAT rate as a percentage ("21", "0").
    #[serde(default)]
    pub vat_rate: Option<String>,
    /// EN 16931 category, if it isn't the one from the tax treatment.
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportInvoice {
    pub number: String,
    pub issue_date: String,
    #[serde(default)]
    pub due_date: Option<String>,
    pub client: ClientRef,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub treatment: Option<String>,
    #[serde(default)]
    pub withholding: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    pub lines: Vec<ImportLine>,
    /// Amount paid and when, if already paid.
    #[serde(default)]
    pub paid: Option<String>,
    #[serde(default)]
    pub paid_date: Option<String>,
    #[serde(default)]
    pub sent: Option<bool>,
    /// The original PDF, if available: stored as is.
    #[serde(default)]
    pub pdf: Option<String>,
    #[serde(default)]
    pub series: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub invoices: Vec<String>,
    pub new_clients: Vec<String>,
    /// The next number of each affected series, ready to use.
    pub next_numbers: Vec<(String, String)>,
}

fn row_err(n: usize, e: Error) -> Error {
    Error {
        message: format!("Row {}: {}", n + 1, e.message),
        field: Some(format!("row {}", n + 1)),
        ..e
    }
}

pub fn invoices(
    conn: &mut Connection,
    db_path: &Path,
    rows: &[ImportInvoice],
    cfg: &Config,
    actor: Actor,
) -> Result<(ImportResult, Vec<Warning>)> {
    let issuer = parties::require_issuer(conn)?;
    let mut w = vec![];
    let mut result = ImportResult {
        invoices: vec![],
        new_clients: vec![],
        next_numbers: vec![],
    };
    let mut series_touched: Vec<(String, String)> = vec![];
    let tx = conn.transaction()?;
    let now = crate::db::now_utc();
    for (n, row) in rows.iter().enumerate() {
        let series = row.series.clone().unwrap_or_else(|| "invoice".into());
        let s = cfg.series.get(&series).ok_or_else(|| {
            row_err(
                n,
                Error::invalid("unknown_series", format!("There is no series `{series}`.")),
            )
        })?;
        let issue_date = check_date(&row.issue_date, "issue_date").map_err(|e| row_err(n, e))?;
        let due_date = row
            .due_date
            .as_deref()
            .map(|d| check_date(d, "due_date"))
            .transpose()
            .map_err(|e| row_err(n, e))?;
        let taken: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM invoices WHERE series = ?1 AND number = ?2)",
            params![series, row.number],
            |r| r.get(0),
        )?;
        if taken {
            return Err(row_err(
                n,
                Error::conflict("number_taken", format!("Invoice {} already exists.", row.number)),
            ));
        }
        // Client: the existing one, or a new one (or the same one from an earlier row).
        let client_id = match &row.client {
            ClientRef::Slug(slug) => parties::resolve_client(&tx, slug).map_err(|e| row_err(n, e))?,
            ClientRef::New(c) => {
                let vat = c.vat_id.as_deref().map(parties::normalize_vat_id);
                let existing: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM clients WHERE (?1 IS NOT NULL AND vat_id = ?1) OR name = ?2 LIMIT 1",
                        params![vat, c.name.trim()],
                        |r| r.get(0),
                    )
                    .optional()?;
                match existing {
                    Some(id) => id,
                    None => {
                        let patch = ClientPatch {
                            name: Some(c.name.clone()),
                            vat_id: c.vat_id.clone(),
                            country: Some(c.country.clone()),
                            address: c.address.clone(),
                            postcode: c.postcode.clone(),
                            city: c.city.clone(),
                            email: c.email.clone(),
                            language: c.language.clone(),
                            ..Default::default()
                        };
                        let (client, cw) = parties::add_client_in(&tx, &patch, &issuer_currency(&issuer), actor)
                            .map_err(|e| row_err(n, e))?;
                        w.extend(cw.into_iter().filter(|x| x.code != "client_no_address"));
                        result.new_clients.push(client.slug.clone());
                        client.id
                    }
                }
            }
        };
        let client = parties::client_by_id(&tx, client_id)?.0;
        let treatment = match &row.treatment {
            Some(t) => Treatment::parse(t).ok_or_else(|| {
                row_err(
                    n,
                    Error::invalid("bad_treatment", format!("`{t}` is not a tax treatment.")),
                )
            })?,
            None => Treatment::parse(&client.treatment_in_effect).unwrap_or(Treatment::Domestic),
        };
        if row.lines.is_empty() {
            return Err(row_err(
                n,
                Error::invalid("import_no_lines", "An invoice needs at least one line."),
            ));
        }
        tx.execute(
            "INSERT INTO invoices (kind, status, series, number, client_id, treatment, issue_date, due_date, currency, withholding,
                                   reference, sent_at, imported, issued_at, created_at, updated_at)
             VALUES ('invoice', 'issued', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11, ?11)",
            params![
                series,
                row.number.trim(),
                client_id,
                treatment.as_str(),
                issue_date,
                due_date,
                row.currency.clone().unwrap_or_else(|| client.currency.clone()).to_uppercase(),
                row.withholding,
                row.reference,
                row.sent.unwrap_or(true).then(|| issue_date.clone()),
                now
            ],
        )?;
        let id = tx.last_insert_rowid();
        for (pos, l) in row.lines.iter().enumerate() {
            let quantity = l.quantity.clone().unwrap_or_else(|| "1".into());
            calc::quantity_milli(&quantity).map_err(|e| row_err(n, e))?;
            let price = parties::price(&l.unit_price).map_err(|e| row_err(n, e))?;
            let category = l.category.clone().unwrap_or_else(|| treatment.category().to_string());
            let rate = if calc::category_has_rate(&category) {
                l.vat_rate.clone().unwrap_or_else(|| "0".into())
            } else {
                "0".into()
            };
            calc::rate_centi(&rate).map_err(|e| row_err(n, e))?;
            tx.execute(
                "INSERT INTO invoice_lines (invoice_id, position, name, quantity, unit, unit_price, vat_category, vat_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![id, pos as i64 + 1, l.name, quantity, l.unit, price, category, rate],
            )?;
        }
        if let Some(p) = &row.paid {
            let cents = money::parse_cents(p)
                .ok_or_else(|| row_err(n, Error::invalid("bad_amount", format!("`{p}` is not an amount."))))?;
            if cents > 0 {
                tx.execute(
                    "INSERT INTO payments (invoice_id, date, amount, reference, note, created_at) VALUES (?1, ?2, ?3, NULL, 'imported', ?4)",
                    params![id, row.paid_date.clone().unwrap_or_else(|| issue_date.clone()), cents, now],
                )?;
            }
        }
        if let Some(pdf) = &row.pdf {
            let bytes = std::fs::read(pdf)
                .map_err(|e| row_err(n, Error::invalid("bad_pdf", format!("Cannot read {pdf}: {e}"))))?;
            let year = &issue_date[..4];
            let safe: String = row
                .number
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
                .collect();
            let target = db_path
                .parent()
                .unwrap_or(Path::new("."))
                .join("pdf")
                .join(year)
                .join(format!("{safe}.pdf"));
            std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
            std::fs::write(&target, bytes)?;
            tx.execute(
                "UPDATE invoices SET pdf = ?1 WHERE id = ?2",
                params![target.display().to_string(), id],
            )?;
        }
        if issuing::bump_counter(&tx, &series, s, row.number.trim())? {
            if !series_touched.iter().any(|x| x.0 == series && x.1 == issue_date[..4]) {
                series_touched.push((series.clone(), issue_date[..4].to_string()));
            }
        } else {
            w.push(Warning::new(
                "number_pattern",
                format!("{} does not follow your `{series}` pattern ({}): the next number does not take it into account.", row.number, s.pattern),
            ).hint("If your old numbers look different, set [series.invoice] start in config.toml."));
        }
        result.invoices.push(row.number.trim().to_string());
    }
    // The next number of each series, in the latest imported year (or the current one, if later).
    let today = crate::today();
    let mut latest: Vec<(String, String)> = vec![];
    for (series, year) in &series_touched {
        match latest.iter_mut().find(|x| &x.0 == series) {
            Some(x) if *year > x.1 => x.1 = year.clone(),
            Some(_) => {}
            None => latest.push((series.clone(), year.clone())),
        }
    }
    for (series, year) in latest {
        let date = std::cmp::max(format!("{year}-01-01"), today.clone());
        let s = &cfg.series[&series];
        result
            .next_numbers
            .push((series.clone(), issuing::peek_number(&tx, &series, s, &date)?));
    }
    audit::record(
        &tx,
        actor,
        "import.invoices",
        "invoice",
        None,
        &format!(
            "{} invoices imported ({} new clients)",
            result.invoices.len(),
            result.new_clients.len()
        ),
        Some(&json!({ "invoices": result.invoices, "new_clients": result.new_clients })),
    )?;
    tx.commit()?;
    Ok((result, w))
}

fn issuer_currency(i: &parties::Issuer) -> String {
    crate::tax::country(&i.country)
        .map(|c| c.0.currency)
        .unwrap_or_else(|_| "EUR".into())
}
