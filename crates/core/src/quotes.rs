//! Quotes: a variant of invoice (kind `quote`) with its own series (`P-2026-011`), the same
//! calculation and the same PDF (with "Accepted by" instead of payment details). They are issued
//! like an invoice; then they are accepted, rejected or expire, and convert 1:1 into an invoice.
//! They are never paid, chased or corrected.

use crate::audit::{self, Actor};
use crate::error::{Error, Result};
use crate::invoices::{self, InvoiceRecord, ident};
use rusqlite::{Connection, params};
use serde_json::json;

fn issued_quote(conn: &Connection, what: &str) -> Result<InvoiceRecord> {
    let r = invoices::record(conn, invoices::resolve(conn, what)?)?;
    let id = ident(r.id, r.number.as_deref());
    if r.kind != "quote" {
        return Err(Error::invalid("not_a_quote", format!("{id} is not a quote.")).field("quote"));
    }
    if r.status == "draft" {
        return Err(Error::conflict(
            "not_issued",
            format!("{id} is a draft quote; issue it first (it gets its P- number)."),
        )
        .hint(format!("factum quote issue {id}")));
    }
    if r.quote_state.as_deref() == Some("converted") {
        return Err(Error::conflict(
            "already_converted",
            format!("{id} was already converted into an invoice."),
        )
        .hint(
            r.converted_to
                .map(|c| format!("Its invoice: D-{c} (factum invoice show D-{c})"))
                .unwrap_or_default(),
        ));
    }
    Ok(r)
}

/// Accepted or rejected by the client.
pub fn answer(conn: &mut Connection, what: &str, accepted: bool, actor: Actor) -> Result<i64> {
    let r = issued_quote(conn, what)?;
    let state = if accepted { "accepted" } else { "rejected" };
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE invoices SET quote_state = ?1, updated_at = ?2 WHERE id = ?3",
        params![state, crate::db::now_utc(), r.id],
    )?;
    audit::record(
        &tx,
        actor,
        if accepted { "quote.accept" } else { "quote.reject" },
        "invoice",
        Some(r.id),
        &format!("Quote {} {state}", ident(r.id, r.number.as_deref())),
        None,
    )?;
    tx.commit()?;
    Ok(r.id)
}

/// Converts it into a draft invoice with the same lines and terms (1:1). If it wasn't accepted
/// yet, it becomes accepted: converting it means accepting it.
pub fn convert(conn: &mut Connection, what: &str, actor: Actor) -> Result<i64> {
    let r = issued_quote(conn, what)?;
    if r.quote_state.as_deref() == Some("rejected") {
        return Err(Error::conflict(
            "quote_rejected",
            format!("{} was rejected.", ident(r.id, r.number.as_deref())),
        )
        .hint("Make a new quote, or a new invoice, if the client changed their mind."));
    }
    let qid = ident(r.id, r.number.as_deref());
    let doc = invoices::build(conn, r.id, &crate::today())?.0;
    let lines = invoices::line_records(conn, r.id)?;
    let tx = conn.transaction()?;
    let now = crate::db::now_utc();
    tx.execute(
        "INSERT INTO invoices (kind, series, status, client_id, treatment, currency, exchange_rate, rate_date, rate_source,
                               withholding, language, reference, notes, created_at, updated_at)
         VALUES ('invoice', 'invoice', 'draft', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            r.client_id,
            r.treatment,
            r.currency,
            r.exchange_rate,
            r.rate_date,
            r.rate_source,
            r.withholding,
            r.language,
            r.reference.clone().or(Some(qid.clone())),
            r.notes,
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    for l in &lines {
        tx.execute(
            "INSERT INTO invoice_lines (invoice_id, position, name, description, quantity, unit, unit_price, vat_category,
                                        vat_rate, vat_rate_key, item_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![id, l.position, l.name, l.description, l.quantity, l.unit, l.unit_price, l.category, l.rate, l.rate_key, l.item_id],
        )?;
    }
    tx.execute(
        "UPDATE invoices SET quote_state = 'converted', converted_to = ?1, updated_at = ?2 WHERE id = ?3",
        params![id, now, r.id],
    )?;
    audit::record(
        &tx,
        actor,
        "quote.convert",
        "invoice",
        Some(id),
        &format!(
            "Quote {qid} converted into draft D-{id} ({} {})",
            doc.totals.gross, doc.currency
        ),
        Some(&json!({ "quote": qid })),
    )?;
    tx.commit()?;
    Ok(id)
}
