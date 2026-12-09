//! Expenses: the invoices you receive. Amounts per VAT rate (no individual lines), with the
//! receipt stored by its hash and reverse charge suggested.
//!
//! - With `total` and `rate`, factum derives base and VAT (the receipt's VAT is computed on the
//!   base, as the supplier does). With `base`, the VAT. With `base` and `tax`, it checks they match.
//! - Reverse charge on purchases: the supplier charges no VAT and you declare it as both output
//!   and input VAT. factum suggests it if the supplier is in another EU country with a VAT
//!   number, or outside the EU.
//! - The withholding you apply (IRPF to a professional) is subtracted from what you pay.

use crate::audit::{self, Actor};
use crate::drafts::check_date;
use crate::error::{Candidate, Error, Result, Warning};
use crate::money;
use crate::parties;
use crate::tax;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const CATEGORIES: &str = include_str!("../../../share/expense-categories.toml");

pub fn expense_ident(id: i64) -> String {
    format!("E-{id}")
}

/// A new expense or its changes. In `edit`, only what is given changes; `""` clears a field.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpenseInput {
    #[serde(default)]
    pub supplier: Option<String>,
    #[serde(default)]
    pub vat_id: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    /// The supplier's invoice number.
    #[serde(default)]
    pub number: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub fx: Option<String>,
    #[serde(default)]
    pub fx_date: Option<String>,
    #[serde(default)]
    pub fx_source: Option<String>,
    /// Receipt total (VAT included): factum derives base and VAT with `rate`.
    #[serde(default)]
    pub total: Option<String>,
    #[serde(default)]
    pub base: Option<String>,
    /// VAT amount, if the receipt shows it: checked against base and rate.
    #[serde(default)]
    pub tax: Option<String>,
    /// VAT rate: "21", or a key from your country ("general", "reduced"…).
    #[serde(default)]
    pub rate: Option<String>,
    /// Several rates on one receipt: [{rate, base}] (each row with its VAT).
    #[serde(default)]
    pub rows: Option<Vec<RowInput>>,
    #[serde(default)]
    pub category: Option<String>,
    /// Deductible VAT % (100, 50, 0).
    #[serde(default)]
    pub deductible: Option<i64>,
    /// Reverse charge. If not given, factum suggests it.
    #[serde(default)]
    pub reverse_charge: Option<bool>,
    /// Withholding % you apply (IRPF to a professional). `""` removes it.
    #[serde(default)]
    pub withholding: Option<String>,
    /// Receipt file: copied into factum's store.
    #[serde(default)]
    pub attach: Option<String>,
    #[serde(default)]
    pub paid_date: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowInput {
    pub rate: String,
    pub base: String,
    #[serde(default)]
    pub tax: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxRow {
    pub rate: String,
    pub base: String,
    pub tax: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Expense {
    /// `E-69`
    pub id: String,
    pub supplier: String,
    pub vat_id: Option<String>,
    pub country: String,
    pub number: Option<String>,
    pub date: String,
    pub currency: String,
    pub exchange_rate: Option<String>,
    pub category: Option<String>,
    pub deductible: i64,
    pub reverse_charge: bool,
    pub taxes: Vec<TaxRow>,
    pub base: String,
    /// The expense's VAT (with reverse charge, the VAT you have to declare yourself).
    pub tax: String,
    pub deductible_tax: String,
    pub withholding_rate: Option<String>,
    pub withheld: String,
    /// What you pay the supplier.
    pub payable: String,
    pub attachment: Option<String>,
    pub attachment_name: Option<String>,
    pub paid_date: Option<String>,
    pub notes: Option<String>,
    #[serde(skip)]
    pub internal_id: i64,
    #[serde(skip)]
    pub cents: ExpenseCents,
}

/// The same figures in cents, in the expense's currency, for reports.
#[derive(Debug, Clone, Default)]
pub struct ExpenseCents {
    pub base: i64,
    pub tax: i64,
    pub deductible_tax: i64,
    pub withheld: i64,
    pub payable: i64,
    /// Per rate: (rate, base, tax).
    pub rows: Vec<(String, i64, i64)>,
}

fn cents_of(s: &str, field: &str) -> Result<i64> {
    money::parse_cents(s).ok_or_else(|| {
        Error::invalid("bad_amount", format!("`{s}` is not a valid amount."))
            .field(field)
            .hint("A decimal: 23.80, 1200.")
    })
}

/// "21" → "21"; "general" → the rate for that key in your country on that date.
fn resolve_rate(conn: &Connection, r: &str, date: &str) -> Result<String> {
    if crate::money::parse_scaled(r, 2).is_some() {
        return Ok(r.trim().to_string());
    }
    let issuer = parties::require_issuer(conn)?;
    tax::country(&issuer.country)?.0.vat_rate(r.trim(), date)
}

/// Copies the receipt into the store: `attachments/<sha256>.<ext>`. Returns (name, original).
pub fn store_attachment(db_path: &Path, src: &str) -> Result<(String, String)> {
    let p = Path::new(src.trim());
    let bytes = std::fs::read(p)
        .map_err(|e| Error::invalid("bad_attachment", format!("Cannot read {src}: {e}")).field("attach"))?;
    let original = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    store_bytes(db_path, &bytes, &original)
}

/// Stores bytes as a receipt: `attachments/<sha256>.<ext>`.
pub fn store_bytes(db_path: &Path, bytes: &[u8], original: &str) -> Result<(String, String)> {
    let hex: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let ext = Path::new(original)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_else(|| "bin".into());
    let name = format!("{hex}.{ext}");
    let dir = attachments_dir(db_path);
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(&name);
    if !target.exists() {
        std::fs::write(&target, bytes)?;
    }
    Ok((name, original.to_string()))
}

pub fn attachments_dir(db_path: &Path) -> std::path::PathBuf {
    db_path.parent().unwrap_or(Path::new(".")).join("attachments")
}

/// Whether reverse charge applies: supplier in another EU country with a VAT number, or outside the EU.
pub fn suggest_reverse_charge(conn: &Connection, supplier_country: &str, vat_id: bool) -> Result<bool> {
    let Some(i) = parties::issuer(conn)? else {
        return Ok(false);
    };
    if supplier_country == i.country {
        return Ok(false);
    }
    let ic = tax::country(&i.country)?.0;
    let sc = parties::foreign_or_known(supplier_country);
    Ok(!sc.eu || (ic.eu && vat_id))
}

/// The categories with their name in a language (English if missing): `(key, name)`.
pub fn category_labels(lang: &str) -> Vec<(String, String)> {
    let mut t: toml::Table = CATEGORIES.parse().expect("expense-categories.toml is valid TOML");
    if let Ok(src) = std::fs::read_to_string(crate::paths::config_dir().join("expense-categories.toml"))
        && let Ok(user) = src.parse::<toml::Table>()
    {
        t = user;
    }
    t.iter()
        .map(|(k, v)| {
            let name = v
                .get(lang)
                .or_else(|| v.get("en"))
                .and_then(|x| x.as_str())
                .unwrap_or(k)
                .to_string();
            (k.clone(), name)
        })
        .collect()
}

fn categories() -> Vec<String> {
    let mut t: toml::Table = CATEGORIES.parse().expect("expense-categories.toml is valid TOML");
    if let Ok(src) = std::fs::read_to_string(crate::paths::config_dir().join("expense-categories.toml"))
        && let Ok(user) = src.parse::<toml::Table>()
    {
        t = user;
    }
    t.keys().cloned().collect()
}

/// The VAT rows from what the receipt says.
fn rows_from(
    conn: &Connection,
    p: &ExpenseInput,
    date: &str,
    reverse: bool,
    w: &mut Vec<Warning>,
) -> Result<Vec<(String, i64, i64)>> {
    if let Some(rows) = &p.rows {
        let mut out = vec![];
        for r in rows {
            let rate = resolve_rate(conn, &r.rate, date)?;
            let base = cents_of(&r.base, "base")?;
            let tax = money::percent(base, money::parse_scaled(&rate, 2).unwrap_or(0));
            if let Some(t) = &r.tax {
                let given = cents_of(t, "tax")?;
                if (given - tax).abs() > 1 {
                    w.push(Warning::new(
                        "tax_mismatch",
                        format!(
                            "VAT {} on {} at {rate}% should be {}.",
                            t,
                            r.base,
                            money::to_decimal(tax)
                        ),
                    ));
                }
                out.push((rate, base, given));
            } else {
                out.push((rate, base, tax));
            }
        }
        return Ok(out);
    }
    // With reverse charge too: you self-assess at your own general rate unless told otherwise.
    let rate = resolve_rate(conn, p.rate.as_deref().unwrap_or("general"), date)?;
    let r = money::parse_scaled(&rate, 2).unwrap_or(0);
    match (&p.total, &p.base, &p.tax) {
        (_, Some(b), t) => {
            let base = cents_of(b, "base")?;
            let tax = money::percent(base, r);
            let tax = match t {
                Some(t) => {
                    let given = cents_of(t, "tax")?;
                    if (given - tax).abs() > 1 {
                        w.push(Warning::new(
                            "tax_mismatch",
                            format!(
                                "VAT {t} on {b} at {rate}% should be {}; kept {t}.",
                                money::to_decimal(tax)
                            ),
                        ));
                    }
                    given
                }
                None => tax,
            };
            if let Some(tot) = &p.total {
                let total = cents_of(tot, "total")?;
                let expected = if reverse { base } else { base + tax };
                if (total - expected).abs() > 1 {
                    w.push(
                        Warning::new(
                            "total_mismatch",
                            format!(
                                "The receipt total {tot} is not base + VAT ({}).",
                                money::to_decimal(expected)
                            ),
                        )
                        .hint("Check the receipt: maybe there are several VAT rates (use rows)."),
                    );
                }
            }
            Ok(vec![(rate, base, tax)])
        }
        (Some(tot), None, t) => {
            let total = cents_of(tot, "total")?;
            if reverse {
                // No VAT on the receipt: the total is the base; the VAT is yours to declare.
                return Ok(vec![(rate.clone(), total, money::percent(total, r))]);
            }
            let (base, tax) = match t {
                Some(t) => {
                    let tax = cents_of(t, "tax")?;
                    (total - tax, tax)
                }
                None => {
                    let base = money::round_div(total as i128 * 10_000, 10_000 + r as i128);
                    (base, total - base)
                }
            };
            Ok(vec![(rate, base, tax)])
        }
        (None, None, _) => Err(Error::invalid("expense_no_amount", "An expense needs an amount.")
            .field("total")
            .hint("--total 23.80 (with VAT) or --base 19.67; --rate if it is not the general rate.")),
    }
}

fn load(conn: &Connection, id: i64) -> Result<Expense> {
    let row = conn.query_row(
        "SELECT supplier, supplier_vat_id, supplier_country, number, date, currency, exchange_rate, category, deductible,
                reverse_charge, withholding_rate, attachment, attachment_name, paid_date, notes FROM expenses WHERE id = ?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, bool>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<String>>(11)?,
                r.get::<_, Option<String>>(12)?,
                r.get::<_, Option<String>>(13)?,
                r.get::<_, Option<String>>(14)?,
            ))
        },
    )?;
    let mut stmt = conn.prepare("SELECT rate, base, tax FROM expense_taxes WHERE expense_id = ?1 ORDER BY rowid")?;
    let rows: Vec<(String, i64, i64)> = stmt
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let (
        supplier,
        vat_id,
        country,
        number,
        date,
        currency,
        fx,
        category,
        deductible,
        reverse,
        wrate,
        att,
        att_name,
        paid,
        notes,
    ) = row;
    let base: i64 = rows.iter().map(|r| r.1).sum();
    let tax: i64 = rows.iter().map(|r| r.2).sum();
    let deductible_tax = money::round_div(tax as i128 * deductible as i128, 100);
    let withheld = wrate
        .as_deref()
        .and_then(|w| money::parse_scaled(w, 2))
        .map(|w| money::percent(base, w))
        .unwrap_or(0);
    let payable = if reverse {
        base - withheld
    } else {
        base + tax - withheld
    };
    Ok(Expense {
        id: expense_ident(id),
        supplier,
        vat_id,
        country,
        number,
        date,
        currency,
        exchange_rate: fx,
        category,
        deductible,
        reverse_charge: reverse,
        taxes: rows
            .iter()
            .map(|(rate, b, t)| TaxRow {
                rate: rate.clone(),
                base: money::to_decimal(*b),
                tax: money::to_decimal(*t),
            })
            .collect(),
        base: money::to_decimal(base),
        tax: money::to_decimal(tax),
        deductible_tax: money::to_decimal(deductible_tax),
        withholding_rate: wrate,
        withheld: money::to_decimal(withheld),
        payable: money::to_decimal(payable),
        attachment: att,
        attachment_name: att_name,
        paid_date: paid,
        notes,
        internal_id: id,
        cents: ExpenseCents {
            base,
            tax,
            deductible_tax,
            withheld,
            payable,
            rows,
        },
    })
}

pub fn resolve(conn: &Connection, what: &str) -> Result<i64> {
    let w = what.trim();
    let n = w.strip_prefix("E-").or_else(|| w.strip_prefix("e-")).unwrap_or(w);
    if let Ok(id) = n.parse::<i64>()
        && conn
            .query_row("SELECT 1 FROM expenses WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .is_some()
    {
        return Ok(id);
    }
    let mut stmt =
        conn.prepare("SELECT id, supplier, date FROM expenses WHERE supplier LIKE ?1 ORDER BY date DESC LIMIT 5")?;
    let candidates: Vec<Candidate> = stmt
        .query_map([format!("%{w}%")], |r| {
            Ok(Candidate {
                id: expense_ident(r.get(0)?),
                name: format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Err(
        Error::not_found("expense_not_found", format!("No expense called `{w}`."))
            .field("expense")
            .hint("Expenses look like E-12: factum expense list")
            .candidates(candidates),
    )
}

pub fn show(conn: &Connection, what: &str) -> Result<Expense> {
    load(conn, resolve(conn, what)?)
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub supplier: Option<String>,
    pub category: Option<String>,
    pub no_attachment: bool,
}

/// Most recent first.
pub fn list(conn: &Connection, f: &Filter) -> Result<Vec<Expense>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM expenses WHERE (?1 IS NULL OR date >= ?1) AND (?2 IS NULL OR date <= ?2)
           AND (?3 IS NULL OR supplier LIKE ?3) AND (?4 IS NULL OR category = ?4) AND (?5 = 0 OR attachment IS NULL)
         ORDER BY date DESC, id DESC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(
            params![
                f.from,
                f.to,
                f.supplier.as_ref().map(|s| format!("%{s}%")),
                f.category,
                f.no_attachment
            ],
            |r| r.get(0),
        )?
        .collect::<std::result::Result<_, _>>()?;
    ids.into_iter().map(|id| load(conn, id)).collect()
}

/// Records an expense. Returns its id and the warnings.
pub fn add(conn: &mut Connection, db_path: &Path, p: &ExpenseInput, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let issuer = parties::require_issuer(conn)?;
    let supplier = p.supplier.clone().filter(|s| !s.trim().is_empty()).ok_or_else(|| {
        Error::invalid("expense_no_supplier", "An expense needs a supplier.")
            .field("supplier")
            .hint("--supplier \"Rechenwerk Hosting GmbH\"")
    })?;
    let vat_id = p
        .vat_id
        .as_deref()
        .map(parties::normalize_vat_id)
        .filter(|v| !v.is_empty());
    let country = match (&p.country, &vat_id) {
        (Some(c), _) => tax::normalize_country(c),
        (None, Some(v)) if v.len() > 2 && v[..2].chars().all(|c| c.is_ascii_alphabetic()) => {
            tax::normalize_country(&v[..2])
        }
        _ => issuer.country.clone(),
    };
    let date = match &p.date {
        Some(d) => check_date(d, "date")?,
        None => crate::today(),
    };
    let mut w = vec![];
    let reverse = match p.reverse_charge {
        Some(r) => r,
        None => suggest_reverse_charge(conn, &country, vat_id.is_some())?,
    };
    let rows = rows_from(conn, p, &date, reverse, &mut w)?;
    let currency = p
        .currency
        .as_deref()
        .map(|c| c.trim().to_uppercase())
        .unwrap_or_else(|| {
            tax::country(&issuer.country)
                .map(|c| c.0.currency)
                .unwrap_or_else(|_| "EUR".into())
        });
    let own = tax::country(&issuer.country)
        .map(|c| c.0.currency)
        .unwrap_or_else(|_| "EUR".into());
    if currency != own && p.fx.is_none() {
        w.push(
            Warning::new(
                "missing_exchange_rate",
                format!("This expense is in {currency} but has no exchange rate."),
            )
            .hint("Your agent can get the ECB rate for its date: --fx 0.8562 --fx-date … --fx-source ECB"),
        );
    }
    if let Some(fx) = &p.fx {
        crate::calc::parse_exchange_rate(fx)?;
    }
    let deductible = p.deductible.unwrap_or(100);
    if !(0..=100).contains(&deductible) {
        return Err(
            Error::invalid("bad_deductible", "The deductible part is a percentage from 0 to 100.").field("deductible"),
        );
    }
    if let Some(c) = &p.category
        && !categories().contains(c)
    {
        w.push(
            Warning::new(
                "unknown_category",
                format!("`{c}` is not in your categories; kept anyway."),
            )
            .hint(format!("Categories: {}.", categories().join(", "))),
        );
    }
    let attachment = match &p.attach {
        Some(a) if !a.trim().is_empty() => Some(store_attachment(db_path, a)?),
        _ => None,
    };
    if attachment.is_none() {
        w.push(
            Warning::new("no_attachment", "No receipt attached: your adviser will ask for it.")
                .hint("factum expense attach E-… file.pdf"),
        );
    }
    // Duplicate? Same receipt, or same supplier, date and base.
    let base: i64 = rows.iter().map(|r| r.1).sum();
    if let Some((name, _)) = &attachment
        && let Some(other) = conn
            .query_row("SELECT id FROM expenses WHERE attachment = ?1", [name], |r| {
                r.get::<_, i64>(0)
            })
            .optional()?
    {
        w.push(
            Warning::new(
                "possible_duplicate",
                format!("The same receipt is already attached to {}.", expense_ident(other)),
            )
            .hint(format!("factum expense show {}", expense_ident(other))),
        );
    }
    let same: Vec<i64> = {
        let mut stmt = conn.prepare("SELECT id FROM expenses WHERE supplier = ?1 AND date = ?2")?;
        stmt.query_map(params![supplier.trim(), date], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?
    };
    for other in same {
        if load(conn, other)?.cents.base == base {
            w.push(
                Warning::new(
                    "possible_duplicate",
                    format!("{} has the same supplier, date and amount.", expense_ident(other)),
                )
                .hint(format!("factum expense show {}", expense_ident(other))),
            );
        }
    }
    if let Some(v) = &vat_id {
        let prefix = if country == "GR" { "EL" } else { country.as_str() };
        if parties::foreign_or_known(&country).eu && !v.starts_with(prefix) {
            w.push(Warning::new(
                "vat_id_prefix",
                format!("The supplier's VAT number `{v}` does not start with `{prefix}`."),
            ));
        }
    }
    let now = crate::db::now_utc();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO expenses (supplier, supplier_vat_id, supplier_country, number, date, currency, exchange_rate, rate_date,
                               rate_source, category, deductible, reverse_charge, withholding_rate, attachment, attachment_name,
                               paid_date, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?18)",
        params![
            supplier.trim(),
            vat_id,
            country,
            parties::optional_text(&p.number).flatten(),
            date,
            currency,
            parties::optional_text(&p.fx).flatten(),
            parties::optional_text(&p.fx_date).flatten(),
            parties::optional_text(&p.fx_source).flatten(),
            parties::optional_text(&p.category).flatten(),
            deductible,
            reverse,
            parties::optional_text(&p.withholding).flatten(),
            attachment.as_ref().map(|a| a.0.clone()),
            attachment.as_ref().map(|a| a.1.clone()),
            parties::optional_text(&p.paid_date).flatten(),
            parties::optional_text(&p.notes).flatten(),
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    for (rate, b, t) in &rows {
        tx.execute(
            "INSERT INTO expense_taxes (expense_id, rate, base, tax) VALUES (?1, ?2, ?3, ?4)",
            params![id, rate, b, t],
        )?;
    }
    let e = load(&tx, id)?;
    audit::record(
        &tx,
        actor,
        "expense.add",
        "expense",
        Some(id),
        &format!(
            "Expense {} recorded: {} {} {}{}",
            e.id,
            e.supplier,
            e.payable,
            e.currency,
            if reverse { " (reverse charge)" } else { "" }
        ),
        None,
    )?;
    tx.commit()?;
    Ok((id, w))
}

/// Changes an expense: what is given replaces what was there (amounts are replaced as a whole).
pub fn edit(
    conn: &mut Connection,
    db_path: &Path,
    what: &str,
    p: &ExpenseInput,
    actor: Actor,
) -> Result<(i64, Vec<Warning>)> {
    let id = resolve(conn, what)?;
    let before = load(conn, id)?;
    let mut w = vec![];
    let tx = conn.transaction()?;
    let set = |col: &str, v: Option<String>| -> Result<()> {
        tx.execute(&format!("UPDATE expenses SET {col} = ?1 WHERE id = ?2"), params![v, id])?;
        Ok(())
    };
    if let Some(s) = p.supplier.as_ref().filter(|s| !s.trim().is_empty()) {
        set("supplier", Some(s.trim().into()))?;
    }
    if let Some(v) = parties::optional_text(&p.vat_id) {
        set("supplier_vat_id", v.map(|v| parties::normalize_vat_id(&v)))?;
    }
    if let Some(Some(c)) = parties::optional_text(&p.country) {
        set("supplier_country", Some(tax::normalize_country(&c)))?;
    }
    for (col, v) in [
        ("number", &p.number),
        ("category", &p.category),
        ("notes", &p.notes),
        ("rate_source", &p.fx_source),
    ] {
        if let Some(v) = parties::optional_text(v) {
            set(col, v)?;
        }
    }
    for (col, v) in [
        ("date", &p.date),
        ("paid_date", &p.paid_date),
        ("rate_date", &p.fx_date),
    ] {
        if let Some(v) = parties::optional_text(v) {
            set(col, v.map(|d| check_date(&d, col)).transpose()?)?;
        }
    }
    if let Some(v) = parties::optional_text(&p.fx) {
        if let Some(fx) = &v {
            crate::calc::parse_exchange_rate(fx)?;
        }
        set("exchange_rate", v)?;
    }
    if let Some(c) = &p.currency {
        set("currency", Some(c.trim().to_uppercase()))?;
    }
    if let Some(v) = parties::optional_text(&p.withholding) {
        set("withholding_rate", v)?;
    }
    if let Some(d) = p.deductible {
        tx.execute(
            "UPDATE expenses SET deductible = ?1 WHERE id = ?2",
            params![d.clamp(0, 100), id],
        )?;
    }
    if let Some(r) = p.reverse_charge {
        tx.execute("UPDATE expenses SET reverse_charge = ?1 WHERE id = ?2", params![r, id])?;
    }
    if p.total.is_some() || p.base.is_some() || p.rows.is_some() || p.rate.is_some() {
        let reverse = p.reverse_charge.unwrap_or(before.reverse_charge);
        let mut q = p.clone();
        if q.total.is_none() && q.base.is_none() && q.rows.is_none() {
            q.base = Some(before.base.clone());
        }
        let date: String = tx.query_row("SELECT date FROM expenses WHERE id = ?1", [id], |r| r.get(0))?;
        let rows = rows_from(&tx, &q, &date, reverse, &mut w)?;
        tx.execute("DELETE FROM expense_taxes WHERE expense_id = ?1", [id])?;
        for (rate, b, t) in &rows {
            tx.execute(
                "INSERT INTO expense_taxes (expense_id, rate, base, tax) VALUES (?1, ?2, ?3, ?4)",
                params![id, rate, b, t],
            )?;
        }
    }
    if let Some(a) = p.attach.as_ref().filter(|a| !a.trim().is_empty()) {
        let (name, original) = store_attachment(db_path, a)?;
        tx.execute(
            "UPDATE expenses SET attachment = ?1, attachment_name = ?2 WHERE id = ?3",
            params![name, original, id],
        )?;
    }
    tx.execute(
        "UPDATE expenses SET updated_at = ?1 WHERE id = ?2",
        params![crate::db::now_utc(), id],
    )?;
    let after = load(&tx, id)?;
    audit::record(
        &tx,
        actor,
        "expense.edit",
        "expense",
        Some(id),
        &format!("Expense {} changed", after.id),
        Some(
            &json!({ "before": { "supplier": before.supplier, "payable": before.payable }, "after": { "supplier": after.supplier, "payable": after.payable } }),
        ),
    )?;
    tx.commit()?;
    Ok((id, w))
}

/// Deletes an expense. The receipt stays in the store (another expense may use it).
pub fn delete(conn: &mut Connection, what: &str, actor: Actor) -> Result<Expense> {
    let id = resolve(conn, what)?;
    let e = load(conn, id)?;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM expense_taxes WHERE expense_id = ?1", [id])?;
    tx.execute("DELETE FROM expenses WHERE id = ?1", [id])?;
    audit::record(
        &tx,
        actor,
        "expense.delete",
        "expense",
        Some(id),
        &format!("Expense {} deleted: {} {} {}", e.id, e.supplier, e.payable, e.currency),
        Some(&serde_json::to_value(&e).unwrap_or_default()),
    )?;
    tx.commit()?;
    Ok(e)
}

#[cfg(test)]
mod tests {
    #[test]
    fn categories_load() {
        assert!(super::categories().contains(&"software".to_string()));
    }
}
