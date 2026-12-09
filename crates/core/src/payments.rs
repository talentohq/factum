//! Payments: record, view and remove. The invoice status (paid, overdue, amount due)
//! is not stored: it is derived from its payments every time (`invoices::build`).
//!
//! - Without an amount, the amount due is paid.
//! - A repeated bank reference is not recorded twice (exit 4): repeating the command is safe.
//! - Overpaying is recorded with a warning: it may be one payment covering two invoices.

use crate::audit::{self, Actor};
use crate::drafts::check_date;
use crate::error::{Error, Result, Warning};
use crate::invoices::{self, Status, ident};
use crate::money;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, Default)]
pub struct PaymentInput {
    /// Decimal in the invoice currency. Without it, the amount due.
    pub amount: Option<String>,
    pub date: Option<String>,
    /// Bank (or statement) reference: avoids recording the same payment twice.
    pub reference: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaymentRow {
    /// `P-12`
    pub id: String,
    pub invoice: String,
    pub client: String,
    pub date: String,
    pub amount: String,
    pub currency: String,
    pub reference: Option<String>,
    pub note: Option<String>,
}

pub fn payment_ident(id: i64) -> String {
    format!("P-{id}")
}

fn parse_payment_id(what: &str) -> Option<i64> {
    let w = what.trim();
    w.strip_prefix("P-")
        .or_else(|| w.strip_prefix("p-"))
        .unwrap_or(w)
        .parse()
        .ok()
}

/// Records a payment. Returns the payment id, the invoice id and the warnings.
pub fn add(conn: &mut Connection, what: &str, p: &PaymentInput, actor: Actor) -> Result<(i64, i64, Vec<Warning>)> {
    let id = invoices::resolve(conn, what)?;
    let today = crate::today();
    let (doc, _) = invoices::build(conn, id, &today)?;
    if doc.kind == "quote" {
        return Err(Error::invalid(
            "payment_on_quote",
            format!("{} is a quote; convert it into an invoice first.", doc.id),
        )
        .field("invoice")
        .hint(format!("factum quote convert {}", doc.id)));
    }
    if doc.kind == "credit_note" {
        return Err(Error::invalid(
            "payment_on_credit_note",
            format!("{} is a credit note; payments go on invoices.", doc.id),
        )
        .field("invoice"));
    }
    match doc.status {
        Status::Draft => {
            return Err(Error::conflict(
                "not_issued",
                format!("{} is a draft; issue it before recording payments.", doc.id),
            )
            .hint(format!("factum invoice issue {}", doc.id)));
        }
        Status::Void => {
            return Err(
                Error::conflict("invoice_void", format!("{} was cancelled with a credit note.", doc.id))
                    .hint("Record the payment on the invoice that replaced it."),
            );
        }
        _ => {}
    }
    // Reference first: repeating an already recorded payment is the most likely case, and it should say so.
    let reference = p
        .reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_owned);
    if let Some(r) = &reference {
        let dup: Option<(i64, i64)> = conn
            .query_row("SELECT id, invoice_id FROM payments WHERE reference = ?1", [r], |x| {
                Ok((x.get(0)?, x.get(1)?))
            })
            .optional()?;
        if let Some((pid, inv)) = dup {
            let other = invoices::record(conn, inv)?;
            return Err(Error::conflict(
                "duplicate_payment",
                format!(
                    "A payment with reference `{r}` is already recorded ({} on {}).",
                    payment_ident(pid),
                    ident(other.id, other.number.as_deref())
                ),
            )
            .field("reference")
            .hint(
                "It was already recorded: nothing to do. If it is really another payment, use a different reference.",
            ));
        }
    }
    let due = money::parse_cents(&doc.totals.due).unwrap_or(0);
    let mut warnings = vec![];
    let amount = match &p.amount {
        Some(a) => money::parse_cents(a).filter(|c| *c > 0).ok_or_else(|| {
            Error::invalid("bad_amount", format!("`{a}` is not a valid amount."))
                .field("amount")
                .hint("A positive decimal in the invoice currency: 1060, 250.50.")
        })?,
        None if due > 0 => due,
        None => {
            return Err(Error::conflict("already_paid", format!("{} is already paid.", doc.id))
                .hint("To record an extra payment anyway, pass --amount."));
        }
    };
    if amount > due {
        warnings.push(
            Warning::new(
                "overpaid",
                format!(
                    "{} {} is more than what was due on {} ({} {}).",
                    money::to_decimal(amount),
                    doc.currency,
                    doc.id,
                    doc.totals.due,
                    doc.currency
                ),
            )
            .hint("If it pays several invoices, remove it (factum payment remove) and record one payment per invoice."),
        );
    }
    let date = match &p.date {
        Some(d) => check_date(d, "date")?,
        None => today.clone(),
    };
    if doc.issue_date.as_deref().is_some_and(|i| date.as_str() < i) {
        warnings.push(Warning::new(
            "paid_before_issue",
            format!("The payment date {date} is before the issue date."),
        ));
    }
    let note = p
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO payments (invoice_id, date, amount, reference, note, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, date, amount, reference, note, crate::db::now_utc()],
    )?;
    let pid = tx.last_insert_rowid();
    audit::record(
        &tx,
        actor,
        "payment.add",
        "invoice",
        Some(id),
        &format!(
            "Payment {} of {} {} recorded on {}",
            payment_ident(pid),
            money::to_decimal(amount),
            doc.currency,
            doc.id
        ),
        Some(
            &json!({ "payment": payment_ident(pid), "amount": money::to_decimal(amount), "date": date, "reference": reference }),
        ),
    )?;
    tx.commit()?;
    Ok((pid, id, warnings))
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub invoice: Option<String>,
    pub client: Option<String>,
    /// From this date (inclusive).
    pub since: Option<String>,
}

/// Payments, most recent first.
pub fn list(conn: &Connection, f: &Filter) -> Result<Vec<PaymentRow>> {
    let invoice_id = f.invoice.as_deref().map(|i| invoices::resolve(conn, i)).transpose()?;
    let client_id = f
        .client
        .as_deref()
        .map(|c| crate::parties::resolve_client(conn, c))
        .transpose()?;
    let since = f.since.as_deref().map(|d| check_date(d, "since")).transpose()?;
    let mut stmt = conn.prepare(
        "SELECT p.id, i.id, i.number, c.name, p.date, p.amount, i.currency, p.reference, p.note
         FROM payments p JOIN invoices i ON i.id = p.invoice_id JOIN clients c ON c.id = i.client_id
         WHERE (?1 IS NULL OR i.id = ?1) AND (?2 IS NULL OR c.id = ?2) AND (?3 IS NULL OR p.date >= ?3)
         ORDER BY p.date DESC, p.id DESC",
    )?;
    let rows = stmt.query_map(params![invoice_id, client_id, since], |r| {
        let number: Option<String> = r.get(2)?;
        Ok(PaymentRow {
            id: payment_ident(r.get(0)?),
            invoice: ident(r.get(1)?, number.as_deref()),
            client: r.get(3)?,
            date: r.get(4)?,
            amount: money::to_decimal(r.get(5)?),
            currency: r.get(6)?,
            reference: r.get(7)?,
            note: r.get(8)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

/// Removes a payment recorded by mistake. It stays in the history with all its data.
pub fn remove(conn: &mut Connection, what: &str, actor: Actor) -> Result<(PaymentRow, i64)> {
    let pid = parse_payment_id(what).ok_or_else(|| {
        Error::invalid("bad_payment_id", format!("`{what}` is not a payment id."))
            .field("payment")
            .hint("Payments look like P-12: factum payment list")
    })?;
    let row = conn
        .query_row("SELECT invoice_id FROM payments WHERE id = ?1", [pid], |r| {
            r.get::<_, i64>(0)
        })
        .optional()?
        .ok_or_else(|| {
            Error::not_found(
                "payment_not_found",
                format!("There is no payment {}.", payment_ident(pid)),
            )
            .field("payment")
            .hint("factum payment list")
        })?;
    let found = list(
        conn,
        &Filter {
            invoice: Some(format!("D-{row}")),
            ..Default::default()
        },
    )?
    .into_iter()
    .find(|p| p.id == payment_ident(pid))
    .expect("the payment exists");
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM payments WHERE id = ?1", [pid])?;
    audit::record(
        &tx,
        actor,
        "payment.remove",
        "invoice",
        Some(row),
        &format!(
            "Payment {} of {} {} removed from {}",
            found.id, found.amount, found.currency, found.invoice
        ),
        Some(&serde_json::to_value(&found).unwrap_or_default()),
    )?;
    tx.commit()?;
    Ok((found, row))
}
