//! Time: entries are recorded (or brought in by the agent from Toggl, Harvest…) and invoiced.
//! An invoiced entry stays linked to its invoice and is never billed twice; if the draft is
//! deleted, it goes back to unbilled.

use crate::audit::{self, Actor};
use crate::calc;
use crate::drafts::{self, DraftInput, LineInput, check_date};
use crate::error::{Error, Result, Warning};
use crate::invoices::{self, ident};
use crate::money;
use crate::parties;
use crate::period;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn time_ident(id: i64) -> String {
    format!("T-{id}")
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeInput {
    #[serde(default)]
    pub date: Option<String>,
    pub hours: String,
    pub client: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// Hourly rate, if not the item's.
    #[serde(default)]
    pub rate: Option<String>,
    /// Catalogue item with the hourly price.
    #[serde(default)]
    pub item: Option<String>,
    /// Where they come from: "toggl", "harvest"…
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeRow {
    pub id: String,
    pub date: String,
    pub hours: String,
    pub client: String,
    pub client_name: String,
    pub project: Option<String>,
    pub note: Option<String>,
    /// Hourly rate (its own or the item's), if known.
    pub rate: Option<String>,
    pub item: Option<String>,
    /// The invoice (or draft) that bills them.
    pub invoice: Option<String>,
    pub source: Option<String>,
    #[serde(skip)]
    pub internal_id: i64,
    #[serde(skip)]
    milli: i64,
    #[serde(skip)]
    rate_cents: Option<i64>,
    #[serde(skip)]
    item_rate_key: Option<String>,
}

fn add_one(conn: &Connection, t: &TimeInput) -> Result<i64> {
    let client = parties::resolve_client(conn, &t.client)?;
    let date = match &t.date {
        Some(d) => check_date(d, "date")?,
        None => crate::today(),
    };
    let milli = calc::quantity_milli(&t.hours)?;
    if milli <= 0 {
        return Err(Error::invalid("bad_hours", "Hours must be more than 0.").field("hours"));
    }
    let rate = t.rate.as_deref().map(parties::price).transpose()?;
    let item = t.item.as_deref().map(|i| parties::resolve_item(conn, i)).transpose()?;
    conn.execute(
        "INSERT INTO time_entries (date, hours, client_id, project, note, rate, item_id, source, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            date,
            money::scaled_to_string(milli, 3, true),
            client,
            t.project.as_deref().map(str::trim).filter(|p| !p.is_empty()),
            t.note.as_deref().map(str::trim).filter(|p| !p.is_empty()),
            rate,
            item.map(|i| i.id),
            t.source,
            crate::db::now_utc()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Records one or more entries (all or none).
pub fn add(conn: &mut Connection, entries: &[TimeInput], actor: Actor) -> Result<Vec<i64>> {
    let tx = conn.transaction()?;
    let mut ids = vec![];
    for (n, t) in entries.iter().enumerate() {
        let id = add_one(&tx, t).map_err(|e| {
            if entries.len() > 1 {
                Error {
                    message: format!("Entry {} of the file: {}", n + 1, e.message),
                    ..e
                }
            } else {
                e
            }
        })?;
        ids.push(id);
    }
    let hours: i64 = entries.iter().filter_map(|t| calc::quantity_milli(&t.hours).ok()).sum();
    audit::record(
        &tx,
        actor,
        "time.add",
        "time",
        ids.first().copied(),
        &format!(
            "Time recorded: {} h in {} entries",
            money::scaled_to_string(hours, 3, true),
            ids.len()
        ),
        None,
    )?;
    tx.commit()?;
    Ok(ids)
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub client: Option<String>,
    pub period: Option<String>,
    pub unbilled: bool,
}

pub fn list(conn: &Connection, f: &Filter) -> Result<Vec<TimeRow>> {
    let client = f
        .client
        .as_deref()
        .map(|c| parties::resolve_client(conn, c))
        .transpose()?;
    let p = f.period.as_deref().map(period::parse).transpose()?;
    let mut stmt = conn.prepare(
        "SELECT t.id, t.date, t.hours, c.slug, c.name, t.project, t.note, t.rate, it.slug, it.unit_price, it.vat_rate_key,
                t.invoice_id, i.number, t.source
         FROM time_entries t JOIN clients c ON c.id = t.client_id
         LEFT JOIN items it ON it.id = t.item_id LEFT JOIN invoices i ON i.id = t.invoice_id
         WHERE (?1 IS NULL OR t.client_id = ?1) AND (?2 IS NULL OR t.date >= ?2) AND (?3 IS NULL OR t.date <= ?3)
           AND (?4 = 0 OR t.invoice_id IS NULL)
         ORDER BY t.date, t.id",
    )?;
    let rows = stmt.query_map(
        params![
            client,
            p.as_ref().map(|x| x.start.clone()),
            p.as_ref().map(|x| x.end.clone()),
            f.unbilled
        ],
        |r| {
            let own: Option<i64> = r.get(7)?;
            let item_price: Option<i64> = r.get(9)?;
            let inv: Option<i64> = r.get(11)?;
            let number: Option<String> = r.get(12)?;
            let hours: String = r.get(2)?;
            let rate = own.or(item_price);
            Ok(TimeRow {
                internal_id: r.get(0)?,
                id: time_ident(r.get(0)?),
                date: r.get(1)?,
                milli: calc::quantity_milli(&hours).unwrap_or(0),
                hours,
                client: r.get(3)?,
                client_name: r.get(4)?,
                project: r.get(5)?,
                note: r.get(6)?,
                rate: rate.map(money::to_decimal),
                rate_cents: rate,
                item: r.get(8)?,
                item_rate_key: r.get(10)?,
                invoice: inv.map(|i| ident(i, number.as_deref())),
                source: r.get(13)?,
            })
        },
    )?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

/// Deletes an entry that is not on any invoice yet.
pub fn delete(conn: &mut Connection, what: &str, actor: Actor) -> Result<String> {
    let id: i64 = what
        .trim()
        .trim_start_matches("T-")
        .trim_start_matches("t-")
        .parse()
        .map_err(|_| {
            Error::invalid("bad_time_id", format!("`{what}` is not a time entry."))
                .field("entry")
                .hint("Entries look like T-12: factum time list")
        })?;
    let inv: Option<Option<i64>> = rusqlite::OptionalExtension::optional(conn.query_row(
        "SELECT invoice_id FROM time_entries WHERE id = ?1",
        [id],
        |r| r.get(0),
    ))?;
    match inv {
        None => {
            return Err(Error::not_found(
                "time_not_found",
                format!("There is no entry {}.", time_ident(id)),
            ));
        }
        Some(Some(i)) => {
            return Err(Error::conflict(
                "time_billed",
                format!(
                    "{} is on {}; remove it from there first.",
                    time_ident(id),
                    invoices::record_ident(conn, i)?
                ),
            )
            .hint("If it is a draft, delete the draft: its hours go back to unbilled."));
        }
        Some(None) => {}
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM time_entries WHERE id = ?1", [id])?;
    audit::record(
        &tx,
        actor,
        "time.delete",
        "time",
        Some(id),
        &format!("Time entry {} deleted", time_ident(id)),
        None,
    )?;
    tx.commit()?;
    Ok(time_ident(id))
}

/// Invoices a client's unbilled hours in a period. `group_by`: `project` or `week`.
pub fn invoice(
    conn: &mut Connection,
    client: &str,
    period_text: &str,
    group_by: &str,
    actor: Actor,
) -> Result<(i64, Vec<Warning>)> {
    let p = period::parse(period_text)?;
    let rows = list(
        conn,
        &Filter {
            client: Some(client.into()),
            period: Some(period_text.into()),
            unbilled: true,
        },
    )?;
    if rows.is_empty() {
        return Err(Error::not_found(
            "no_unbilled_time",
            format!("No unbilled hours for `{client}` in {}.", p.label),
        )
        .hint("factum time list --unbilled"));
    }
    if let Some(r) = rows.iter().find(|r| r.rate_cents.is_none()) {
        return Err(Error::invalid(
            "time_no_rate",
            format!("{} has no hourly rate (neither its own nor from an item).", r.id),
        )
        .field("rate")
        .hint("Give the entries --rate or --item, or add an item with the hourly price."));
    }
    // Groups: (line name, price, rate key) → thousandths of an hour.
    let mut groups: BTreeMap<(String, i64, Option<String>), i64> = BTreeMap::new();
    for r in &rows {
        let project = r.project.clone().unwrap_or_else(|| "Hours".into());
        let name = match group_by {
            "week" => {
                let fmt = time::macros::format_description!("[year]-[month]-[day]");
                let w = time::Date::parse(&r.date, &fmt).map(|d| d.iso_week()).unwrap_or(0);
                format!("{project} · W{w:02}")
            }
            _ => format!("{project} · {}", p.label),
        };
        *groups
            .entry((name, r.rate_cents.unwrap_or(0), r.item_rate_key.clone()))
            .or_default() += r.milli;
    }
    let lines: Vec<LineInput> = groups
        .into_iter()
        .map(|((name, price, key), milli)| LineInput {
            name: Some(name),
            quantity: Some(money::scaled_to_string(milli, 3, true)),
            unit: Some("HUR".into()),
            unit_price: Some(money::to_decimal(price)),
            rate: key,
            ..Default::default()
        })
        .collect();
    let input = DraftInput {
        client: Some(client.into()),
        period_start: Some(p.start.clone()),
        period_end: Some(p.end.clone()),
        lines,
        ..Default::default()
    };
    let (id, w) = drafts::create(conn, &input, actor)?;
    let tx = conn.transaction()?;
    for r in &rows {
        tx.execute(
            "UPDATE time_entries SET invoice_id = ?1 WHERE id = ?2",
            params![id, r.internal_id],
        )?;
    }
    let total: i64 = rows.iter().map(|r| r.milli).sum();
    audit::record(
        &tx,
        actor,
        "time.invoice",
        "invoice",
        Some(id),
        &format!(
            "{} h ({} entries) put on D-{id}",
            money::scaled_to_string(total, 3, true),
            rows.len()
        ),
        None,
    )?;
    tx.commit()?;
    Ok((id, w))
}
