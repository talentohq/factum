//! Drafts: create, change, add and remove lines, duplicate and delete. A draft has no
//! number (it is assigned on issue), so it can be changed and deleted without leaving gaps.
//!
//! On create, factum fills in what it knows: the client's currency, language and tax
//! treatment, the issuer's withholding when it applies (domestic B2B), and price, unit and rate from the
//! catalogue. Everything can be changed afterwards.

use crate::audit::{self, Actor};
use crate::calc;
use crate::error::{Error, Result, Warning};
use crate::invoices::{self, InvoiceRecord, ident};
use crate::parties;
use crate::tax::{self, Treatment};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::json;

/// A new line. With `item`, anything not given comes from the catalogue.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineInput {
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Decimal, up to 3 decimals. Defaults to 1.
    #[serde(default)]
    pub quantity: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    /// Unit price, before taxes: "85", "1200.50".
    #[serde(default)]
    pub unit_price: Option<String>,
    /// Key of the VAT rate in the issuer's country: `general`, `reduced`…
    #[serde(default)]
    pub rate: Option<String>,
    /// EN 16931 category if this line does not follow the invoice's tax treatment (`E`…).
    #[serde(default)]
    pub category: Option<String>,
}

/// Invoice fields. In `edit`, only what is given changes; `""` clears a field.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftInput {
    #[serde(default)]
    pub client: Option<String>,
    /// Numbering series (`invoice` by default; others in config.toml).
    #[serde(default)]
    pub series: Option<String>,
    #[serde(default)]
    pub issue_date: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    /// Month of service, `2026-10`: fills the period with the whole month.
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub period_start: Option<String>,
    #[serde(default)]
    pub period_end: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    /// Tax treatment; `auto` = the client's.
    #[serde(default)]
    pub treatment: Option<String>,
    /// `IRPF:pro`, or `""` to remove it.
    #[serde(default)]
    pub withholding: Option<String>,
    /// Exchange rate to the issuer's currency, with its date and source.
    #[serde(default)]
    pub fx: Option<String>,
    #[serde(default)]
    pub fx_date: Option<String>,
    #[serde(default)]
    pub fx_source: Option<String>,
    #[serde(default)]
    pub lines: Vec<LineInput>,
}

pub(crate) fn check_date(d: &str, field: &str) -> Result<String> {
    let d = d.trim();
    if invoices::days_between(d, d).is_some() {
        Ok(d.to_string())
    } else {
        Err(Error::invalid("bad_date", format!("`{d}` is not a date."))
            .field(field)
            .hint("Use YYYY-MM-DD: 2026-11-30."))
    }
}

/// `2026-10` → (`2026-10-01`, `2026-10-31`).
pub fn month_period(m: &str) -> Result<(String, String)> {
    let bad = || {
        Error::invalid("bad_period", format!("`{m}` is not a month."))
            .field("period")
            .hint("Use YYYY-MM: 2026-10. For other periods, --period-start and --period-end.")
    };
    let (y, mo) = m.trim().split_once('-').ok_or_else(bad)?;
    let (y, mo): (i32, u8) = (y.parse().map_err(|_| bad())?, mo.parse().map_err(|_| bad())?);
    let month = time::Month::try_from(mo).map_err(|_| bad())?;
    let last = time::util::days_in_month(month, y);
    Ok((format!("{y:04}-{mo:02}-01"), format!("{y:04}-{mo:02}-{last:02}")))
}

/// The same period one month later (if it was a whole month, the whole next month).
fn next_period(start: &str, end: &str) -> Option<(String, String)> {
    let shift = |d: &str| -> Option<(i32, u8, u8)> {
        let mut it = d.split('-');
        let (y, m, day): (i32, u8, u8) = (
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
        );
        let (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        Some((y, m, day))
    };
    let (sy, sm, sd) = shift(start)?;
    let (ey, em, ed) = shift(end)?;
    let full_month = sd == 1 && month_period(&start[..7]).ok()?.1 == end;
    if full_month {
        return month_period(&format!("{sy:04}-{sm:02}")).ok();
    }
    let clamp = |y: i32, m: u8, d: u8| {
        let last = time::util::days_in_month(time::Month::try_from(m).ok()?, y);
        Some(format!("{y:04}-{m:02}-{:02}", d.min(last)))
    };
    Some((clamp(sy, sm, sd)?, clamp(ey, em, ed)?))
}

fn currency(s: &str) -> Result<String> {
    let c = s.trim().to_uppercase();
    if c.len() == 3 && c.chars().all(|x| x.is_ascii_uppercase()) {
        Ok(c)
    } else {
        Err(Error::invalid("bad_currency", format!("`{s}` is not a currency code."))
            .field("currency")
            .hint("EUR, GBP, USD…"))
    }
}

fn treatment_of(s: &str) -> Result<Treatment> {
    Treatment::parse(s).ok_or_else(|| {
        Error::invalid("bad_treatment", format!("`{s}` is not a tax treatment."))
            .field("treatment")
            .hint(format!(
                "One of: auto, {}.",
                Treatment::ALL.map(|t| t.as_str()).join(", ")
            ))
    })
}

const CATEGORIES: [&str; 10] = ["S", "Z", "E", "AE", "K", "G", "O", "L", "M", "B"];

fn draft_record(conn: &Connection, what: &str) -> Result<InvoiceRecord> {
    let r = invoices::record(conn, invoices::resolve(conn, what)?)?;
    if r.status != "draft" {
        let id = ident(r.id, r.number.as_deref());
        return Err(
            Error::conflict("not_a_draft", format!("{id} is issued and cannot be changed."))
                .field("invoice")
                .hint(format!(
                    "If nobody has seen it: factum invoice reopen {id}. Otherwise: factum invoice correct {id}."
                )),
        );
    }
    Ok(r)
}

fn touch(conn: &Connection, id: i64) -> Result<()> {
    conn.execute(
        "UPDATE invoices SET updated_at = ?1 WHERE id = ?2",
        params![crate::db::now_utc(), id],
    )?;
    Ok(())
}

/// Resolves a line to what is stored: (name, description, quantity, unit, price, category,
/// today's rate, rate key, item).
#[allow(clippy::type_complexity)]
fn resolve_line(
    conn: &Connection,
    l: &LineInput,
    treatment: Treatment,
    date: &str,
) -> Result<(
    String,
    Option<String>,
    String,
    Option<String>,
    i64,
    String,
    String,
    Option<String>,
    Option<i64>,
)> {
    let item = l.item.as_deref().map(|i| parties::resolve_item(conn, i)).transpose()?;
    let name = l
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .or_else(|| item.as_ref().map(|i| i.name.clone()))
        .ok_or_else(|| Error::invalid("line_no_name", "A line needs a name (or --item).").field("name"))?;
    let price = match (&l.unit_price, &item) {
        (Some(p), _) => parties::price(p)?,
        (None, Some(i)) => i.price_cents,
        (None, None) => {
            return Err(Error::invalid("line_no_price", "A line needs a price (or --item).")
                .field("unit_price")
                .hint("--price 85"));
        }
    };
    let quantity = l.quantity.clone().unwrap_or_else(|| "1".into());
    if calc::quantity_milli(&quantity)? == 0 {
        return Err(Error::invalid("zero_quantity", "The quantity cannot be 0.").field("quantity"));
    }
    let category = match &l.category {
        Some(c) => {
            let c = c.trim().to_uppercase();
            if !CATEGORIES.contains(&c.as_str()) {
                return Err(Error::invalid("bad_category", format!("`{c}` is not a VAT category."))
                    .field("category")
                    .hint("EN 16931 categories: S (standard), E (exempt), Z (zero), AE, K, G, O, L, M, B."));
            }
            c
        }
        None => treatment.category().to_string(),
    };
    let key = if calc::category_has_rate(&category) {
        Some(
            l.rate
                .clone()
                .or_else(|| item.as_ref().map(|i| i.rate.clone()))
                .unwrap_or_else(|| "general".into()),
        )
    } else {
        None
    };
    let rate = match &key {
        Some(k) => {
            let i = parties::require_issuer(conn)?;
            tax::country(&i.country)?.0.vat_rate(k, date)?
        }
        None => "0".into(),
    };
    let description = parties::optional_text(&l.description)
        .flatten()
        .or_else(|| item.as_ref().and_then(|i| i.description.clone()));
    let unit = parties::optional_text(&l.unit)
        .flatten()
        .or_else(|| item.as_ref().and_then(|i| i.unit.clone()));
    Ok((
        name.trim().into(),
        description,
        quantity,
        unit,
        price,
        category,
        rate,
        key,
        item.map(|i| i.id),
    ))
}

fn insert_line(conn: &Connection, id: i64, l: &LineInput, treatment: Treatment, date: &str) -> Result<i64> {
    let (name, description, quantity, unit, price, category, rate, key, item) = resolve_line(conn, l, treatment, date)?;
    let position: i64 = conn.query_row(
        "SELECT COALESCE(max(position), 0) + 1 FROM invoice_lines WHERE invoice_id = ?1",
        [id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO invoice_lines (invoice_id, position, name, description, quantity, unit, unit_price, vat_category,
                                    vat_rate, vat_rate_key, item_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            position,
            name,
            description,
            quantity,
            unit,
            price,
            category,
            rate,
            key,
            item
        ],
    )?;
    Ok(position)
}

/// The default withholding: the issuer's, only on domestic invoices to businesses.
fn default_withholding(issuer: &parties::Issuer, t: Treatment, client: &parties::Client) -> Option<String> {
    (t == Treatment::Domestic && client.vat_id.is_some())
        .then(|| issuer.withholding.clone())
        .flatten()
}

/// Applies the header fields given in `p` to invoice `id`.
fn apply_header(conn: &Connection, id: i64, p: &DraftInput, creating: bool) -> Result<()> {
    let r = invoices::record(conn, id)?;
    let issuer = parties::require_issuer(conn)?;
    let mut client_id = r.client_id;
    if let Some(c) = &p.client {
        client_id = parties::resolve_client(conn, c)?;
    }
    let client = parties::client_by_id(conn, client_id)?.0;
    let set = |col: &str, v: Option<String>| -> Result<()> {
        conn.execute(&format!("UPDATE invoices SET {col} = ?1 WHERE id = ?2"), params![v, id])?;
        Ok(())
    };
    set("client_id", Some(client_id.to_string()))?;
    for (col, v, is_date) in [
        ("issue_date", &p.issue_date, true),
        ("due_date", &p.due_date, true),
        ("period_start", &p.period_start, true),
        ("period_end", &p.period_end, true),
        ("rate_date", &p.fx_date, true),
        ("reference", &p.reference, false),
        ("notes", &p.notes, false),
        ("rate_source", &p.fx_source, false),
    ] {
        if let Some(v) = parties::optional_text(v) {
            let v = match v {
                Some(d) if is_date => Some(check_date(&d, col)?),
                other => other,
            };
            set(col, v)?;
        }
    }
    if let Some(m) = &p.period {
        let (s, e) = month_period(m)?;
        set("period_start", Some(s))?;
        set("period_end", Some(e))?;
    }
    if let Some(Some(v)) = parties::optional_text(&p.series) {
        set("series", Some(v))?;
    }
    if let Some(v) = parties::optional_text(&p.language) {
        set("language", v.map(|l| l.to_lowercase()))?;
    }
    if let Some(v) = parties::optional_text(&p.fx) {
        if let Some(fx) = &v {
            calc::parse_exchange_rate(fx)?;
        }
        set("exchange_rate", v)?;
    }
    // Currency: the one requested, or the client's when creating or changing client.
    if let Some(c) = &p.currency {
        set("currency", Some(currency(c)?))?;
    } else if creating || p.client.is_some() {
        set("currency", Some(client.currency.clone()))?;
    }
    // Tax treatment: the one requested, or the client's. Changing it changes the category of the lines.
    let new_treatment = match p.treatment.as_deref() {
        Some("auto") | None if creating || p.client.is_some() || p.treatment.is_some() => {
            Some(Treatment::parse(&client.treatment_in_effect).unwrap_or(Treatment::Domestic))
        }
        Some(t) => Some(treatment_of(t)?),
        None => None,
    };
    if let Some(t) = new_treatment {
        let stored = if p.treatment.as_deref().is_some_and(|x| x != "auto") {
            Some(t.as_str().to_string())
        } else {
            None
        };
        set("treatment", stored)?;
        conn.execute(
            "UPDATE invoice_lines SET vat_category = ?1,
                    vat_rate_key = CASE WHEN ?1 IN ('S', 'L', 'M') THEN COALESCE(vat_rate_key, 'general') ELSE vat_rate_key END
             WHERE invoice_id = ?2",
            params![t.category(), id],
        )?;
        if p.withholding.is_none() {
            set("withholding", default_withholding(&issuer, t, &client))?;
        }
    }
    if let Some(v) = parties::optional_text(&p.withholding) {
        if let Some(spec) = &v {
            tax::country(&issuer.country)?
                .0
                .withholding_rate(spec, &crate::today())?;
        }
        set("withholding", v)?;
    }
    Ok(())
}

/// Creates a draft. Returns its id and the warnings.
pub fn create(conn: &mut Connection, p: &DraftInput, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    create_kind(conn, p, "invoice", actor)
}

/// Creates an invoice draft (`invoice`) or a quote draft (`quote`, in its series).
pub fn create_kind(conn: &mut Connection, p: &DraftInput, kind: &str, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    parties::require_issuer(conn)?;
    let client = p.client.as_deref().ok_or_else(|| {
        Error::invalid("draft_no_client", "A new invoice needs a client.")
            .field("client")
            .hint("--client nordlicht")
    })?;
    let client_id = parties::resolve_client(conn, client)?;
    let tx = conn.transaction()?;
    let now = crate::db::now_utc();
    tx.execute(
        "INSERT INTO invoices (kind, series, status, client_id, currency, created_at, updated_at)
         VALUES (?3, ?4, 'draft', ?1, 'EUR', ?2, ?2)",
        params![client_id, now, kind, if kind == "quote" { "quote" } else { "invoice" }],
    )?;
    let id = tx.last_insert_rowid();
    apply_header(&tx, id, p, true)?;
    let r = invoices::record(&tx, id)?;
    let t = invoices::compute(&tx, &r, &crate::today())?.0.treatment;
    let treatment = Treatment::parse(&t).unwrap_or(Treatment::Domestic);
    let date = invoices::tax_point(&r, &crate::today());
    for l in &p.lines {
        insert_line(&tx, id, l, treatment, &date)?;
    }
    let (doc, w) = invoices::compute(&tx, &invoices::record(&tx, id)?, &crate::today())?;
    audit::record(
        &tx,
        actor,
        if kind == "quote" {
            "quote.create"
        } else {
            "invoice.create"
        },
        "invoice",
        Some(id),
        &format!(
            "{} {} created for {}",
            if kind == "quote" { "Draft quote" } else { "Draft" },
            doc.id,
            doc.buyer.name
        ),
        None,
    )?;
    tx.commit()?;
    Ok((id, w))
}

/// Changes the header of a draft.
pub fn edit(conn: &mut Connection, what: &str, p: &DraftInput, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let r = draft_record(conn, what)?;
    if !p.lines.is_empty() {
        return Err(
            Error::invalid("edit_lines", "`edit` changes the invoice details, not its lines.")
                .field("lines")
                .hint("Use add-line and remove-line."),
        );
    }
    let tx = conn.transaction()?;
    let before = invoices::compute(&tx, &r, &crate::today())?.0;
    apply_header(&tx, r.id, p, false)?;
    touch(&tx, r.id)?;
    let (after, w) = invoices::compute(&tx, &invoices::record(&tx, r.id)?, &crate::today())?;
    audit::record(
        &tx,
        actor,
        "invoice.edit",
        "invoice",
        Some(r.id),
        &format!("Draft {} changed", after.id),
        Some(
            &json!({ "before": { "client": before.buyer.name, "total": before.totals.gross, "treatment": before.treatment },
                      "after": { "client": after.buyer.name, "total": after.totals.gross, "treatment": after.treatment } }),
        ),
    )?;
    tx.commit()?;
    Ok((r.id, w))
}

pub fn add_line(conn: &mut Connection, what: &str, l: &LineInput, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let r = draft_record(conn, what)?;
    let tx = conn.transaction()?;
    let doc = invoices::compute(&tx, &r, &crate::today())?.0;
    let treatment = Treatment::parse(&doc.treatment).unwrap_or(Treatment::Domestic);
    let pos = insert_line(&tx, r.id, l, treatment, &doc.tax_point)?;
    touch(&tx, r.id)?;
    let (after, w) = invoices::compute(&tx, &invoices::record(&tx, r.id)?, &crate::today())?;
    let line = &after.lines[after.lines.len() - 1];
    audit::record(
        &tx,
        actor,
        "invoice.add_line",
        "invoice",
        Some(r.id),
        &format!(
            "Line {pos} added to {}: {} × {} {}",
            after.id, line.quantity, line.unit_price, line.name
        ),
        None,
    )?;
    tx.commit()?;
    Ok((r.id, w))
}

/// Changes a line: anything not given stays as it was.
pub fn edit_line(
    conn: &mut Connection,
    what: &str,
    position: i64,
    l: &LineInput,
    actor: Actor,
) -> Result<(i64, Vec<Warning>)> {
    let r = draft_record(conn, what)?;
    let tx = conn.transaction()?;
    #[allow(clippy::type_complexity)]
    let old: Option<(
        String,
        Option<String>,
        String,
        Option<String>,
        i64,
        String,
        Option<String>,
    )> = tx
        .query_row(
            "SELECT name, description, quantity, unit, unit_price, vat_category, vat_rate_key
             FROM invoice_lines WHERE invoice_id = ?1 AND position = ?2",
            params![r.id, position],
            |x| {
                Ok((
                    x.get(0)?,
                    x.get(1)?,
                    x.get(2)?,
                    x.get(3)?,
                    x.get(4)?,
                    x.get(5)?,
                    x.get(6)?,
                ))
            },
        )
        .ok();
    let Some((name, description, quantity, unit, price, category, key)) = old else {
        return Err(Error::not_found(
            "line_not_found",
            format!("{} has no line {position}.", ident(r.id, r.number.as_deref())),
        )
        .field("line")
        .hint("`factum invoice show` lists the lines with their numbers."));
    };
    let doc = invoices::compute(&tx, &r, &crate::today())?.0;
    let treatment = Treatment::parse(&doc.treatment).unwrap_or(Treatment::Domestic);
    // A new rate without a category, or `auto`, goes back to the invoice's; otherwise it keeps the one it had.
    let category = match (&l.category, &l.rate) {
        (Some(c), _) if c.eq_ignore_ascii_case("auto") => None,
        (Some(c), _) => Some(c.clone()),
        (None, Some(_)) => None,
        (None, None) => Some(category),
    };
    let merged = LineInput {
        item: None,
        name: l.name.clone().or(Some(name)),
        description: l.description.clone().or(description),
        quantity: l.quantity.clone().or(Some(quantity)),
        unit: l.unit.clone().or(unit),
        unit_price: l.unit_price.clone().or_else(|| Some(crate::money::to_decimal(price))),
        rate: l.rate.clone().or(key),
        category,
    };
    let (name, description, quantity, unit, price, category, rate, key, _) =
        resolve_line(&tx, &merged, treatment, &doc.tax_point)?;
    tx.execute(
        "UPDATE invoice_lines SET name = ?3, description = ?4, quantity = ?5, unit = ?6, unit_price = ?7,
                vat_category = ?8, vat_rate = ?9, vat_rate_key = ?10
         WHERE invoice_id = ?1 AND position = ?2",
        params![
            r.id,
            position,
            name,
            description,
            quantity,
            unit,
            price,
            category,
            rate,
            key
        ],
    )?;
    touch(&tx, r.id)?;
    let (after, w) = invoices::compute(&tx, &invoices::record(&tx, r.id)?, &crate::today())?;
    audit::record(
        &tx,
        actor,
        "invoice.edit_line",
        "invoice",
        Some(r.id),
        &format!(
            "Line {position} of {} changed: {quantity} × {} {name}",
            after.id,
            crate::money::to_decimal(price)
        ),
        None,
    )?;
    tx.commit()?;
    Ok((r.id, w))
}

pub fn remove_line(conn: &mut Connection, what: &str, position: i64, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let r = draft_record(conn, what)?;
    let tx = conn.transaction()?;
    let name: Option<String> = tx
        .query_row(
            "SELECT name FROM invoice_lines WHERE invoice_id = ?1 AND position = ?2",
            params![r.id, position],
            |x| x.get(0),
        )
        .ok();
    let Some(name) = name else {
        return Err(Error::not_found(
            "line_not_found",
            format!("{} has no line {position}.", ident(r.id, r.number.as_deref())),
        )
        .field("line")
        .hint("`factum invoice show` lists the lines with their numbers."));
    };
    tx.execute(
        "DELETE FROM invoice_lines WHERE invoice_id = ?1 AND position = ?2",
        params![r.id, position],
    )?;
    // Renumber so the lines stay 1, 2, 3…
    tx.execute(
        "UPDATE invoice_lines SET position = position - 1 WHERE invoice_id = ?1 AND position > ?2",
        params![r.id, position],
    )?;
    touch(&tx, r.id)?;
    let w = invoices::compute(&tx, &invoices::record(&tx, r.id)?, &crate::today())?.1;
    audit::record(
        &tx,
        actor,
        "invoice.remove_line",
        "invoice",
        Some(r.id),
        &format!(
            "Line {position} removed from {}: {name}",
            ident(r.id, r.number.as_deref())
        ),
        None,
    )?;
    tx.commit()?;
    Ok((r.id, w))
}

/// "Same as last month": copies client, terms and lines into a new draft.
/// If the original had a period, the new one gets the next (or the month requested).
pub fn duplicate(conn: &mut Connection, what: &str, period: Option<&str>, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let src = invoices::record(conn, invoices::resolve(conn, what)?)?;
    if src.kind == "credit_note" {
        return Err(Error::invalid("duplicate_credit_note", "Credit notes cannot be duplicated.").field("invoice"));
    }
    let src_id = ident(src.id, src.number.as_deref());
    let (start, end) = match (period, &src.period_start, &src.period_end) {
        (Some(m), ..) => {
            let (s, e) = month_period(m)?;
            (Some(s), Some(e))
        }
        (None, Some(s), Some(e)) => next_period(s, e)
            .map(|(a, b)| (Some(a), Some(b)))
            .unwrap_or((None, None)),
        _ => (None, None),
    };
    let lines = invoices::line_records(conn, src.id)?;
    let issuer = parties::require_issuer(conn)?;
    let country = tax::country(&issuer.country)?.0;
    let tx = conn.transaction()?;
    let now = crate::db::now_utc();
    tx.execute(
        "INSERT INTO invoices (status, client_id, treatment, period_start, period_end, currency, withholding, language,
                               reference, notes, created_at, updated_at)
         VALUES ('draft', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            src.client_id,
            src.treatment,
            start,
            end,
            src.currency,
            src.withholding,
            src.language,
            src.reference,
            src.notes,
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    let point = end.clone().unwrap_or_else(crate::today);
    for l in &lines {
        // Older issued invoices do not store the rate key: look for the one that gives the same rate today.
        let key = if calc::category_has_rate(&l.category) {
            l.rate_key.clone().or_else(|| {
                country
                    .vat
                    .keys()
                    .find(|k| country.vat_rate(k, &point).ok().as_deref() == Some(l.rate.as_str()))
                    .cloned()
                    .or(Some("general".into()))
            })
        } else {
            None
        };
        let rate = match &key {
            Some(k) => country.vat_rate(k, &point)?,
            None => "0".into(),
        };
        tx.execute(
            "INSERT INTO invoice_lines (invoice_id, position, name, description, quantity, unit, unit_price, vat_category,
                                        vat_rate, vat_rate_key, item_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![id, l.position, l.name, l.description, l.quantity, l.unit, l.unit_price, l.category, rate, key, l.item_id],
        )?;
    }
    let (doc, w) = invoices::compute(&tx, &invoices::record(&tx, id)?, &crate::today())?;
    audit::record(
        &tx,
        actor,
        "invoice.duplicate",
        "invoice",
        Some(id),
        &format!("Draft {} created as a copy of {src_id}", doc.id),
        Some(&json!({ "source": src_id })),
    )?;
    tx.commit()?;
    Ok((id, w))
}

/// Deletes a draft that never had a number. What is issued is never deleted.
pub fn delete(conn: &mut Connection, what: &str, actor: Actor) -> Result<String> {
    let r = draft_record(conn, what)?;
    let id = ident(r.id, r.number.as_deref());
    if r.number.is_some() {
        return Err(Error::conflict(
            "has_number",
            format!("{id} was issued once and keeps its number; it cannot be deleted."),
        )
        .field("invoice")
        .hint(format!(
            "Issue it again, or cancel it with a credit note: factum invoice issue {id}, then correct."
        )));
    }
    let tx = conn.transaction()?;
    let doc = invoices::compute(&tx, &r, &crate::today())?.0;
    tx.execute("DELETE FROM invoice_lines WHERE invoice_id = ?1", [r.id])?;
    // The hours it billed become unbilled again.
    tx.execute(
        "UPDATE time_entries SET invoice_id = NULL WHERE invoice_id = ?1",
        [r.id],
    )?;
    tx.execute("DELETE FROM invoices WHERE id = ?1", [r.id])?;
    audit::record(
        &tx,
        actor,
        "invoice.delete",
        "invoice",
        Some(r.id),
        &format!(
            "Draft {id} deleted ({}, {} {})",
            doc.buyer.name, doc.totals.gross, doc.currency
        ),
        Some(&serde_json::to_value(&doc).unwrap_or_default()),
    )?;
    tx.commit()?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods() {
        assert_eq!(
            month_period("2026-02").unwrap(),
            ("2026-02-01".into(), "2026-02-28".into())
        );
        assert!(month_period("2026-13").is_err());
        assert_eq!(
            next_period("2026-10-01", "2026-10-31"),
            Some(("2026-11-01".into(), "2026-11-30".into()))
        );
        assert_eq!(
            next_period("2026-12-01", "2026-12-31"),
            Some(("2027-01-01".into(), "2027-01-31".into()))
        );
        assert_eq!(
            next_period("2026-01-15", "2026-01-31"),
            Some(("2026-02-15".into(), "2026-02-28".into()))
        );
    }
}
