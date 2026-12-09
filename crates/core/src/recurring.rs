//! Recurring invoices: "copy this invoice every month (quarter, year)". Nothing runs in the
//! background: `due` says what is due and `run` prepares the drafts. **Drafts only**: issuing
//! them follows `agent.toml`.

use crate::audit::{self, Actor};
use crate::drafts::{self, check_date};
use crate::error::{Error, Result};
use crate::invoices::{self, ident};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Recurring {
    /// `R-3`
    pub id: String,
    pub source: String,
    pub client: String,
    pub every: String,
    pub next_date: String,
    pub active: bool,
    #[serde(skip)]
    pub internal_id: i64,
}

pub fn recurring_ident(id: i64) -> String {
    format!("R-{id}")
}

fn months(every: &str) -> u8 {
    match every {
        "quarter" => 3,
        "year" => 12,
        _ => 1,
    }
}

/// The date `n` months later (the day is clamped to the month: 31 → 30, 28…).
fn add_months(date: &str, n: u8) -> Result<String> {
    let fmt = time::macros::format_description!("[year]-[month]-[day]");
    let d =
        time::Date::parse(date, &fmt).map_err(|_| Error::invalid("bad_date", format!("`{date}` is not a date.")))?;
    let total = (d.year() * 12 + (d.month() as i32 - 1)) + n as i32;
    let (ny, nm) = (total / 12, (total % 12) as u8 + 1);
    let last = time::util::days_in_month(time::Month::try_from(nm).unwrap_or(time::Month::January), ny);
    Ok(format!("{ny:04}-{nm:02}-{:02}", d.day().min(last)))
}

pub fn add(conn: &mut Connection, from: &str, every: &str, start: Option<&str>, actor: Actor) -> Result<i64> {
    if !matches!(every, "month" | "quarter" | "year") {
        return Err(Error::invalid("bad_every", format!("`{every}` is not month, quarter or year.")).field("every"));
    }
    let src = invoices::record(conn, invoices::resolve(conn, from)?)?;
    if src.kind != "invoice" {
        return Err(Error::invalid(
            "bad_source",
            "A recurring invoice copies an invoice (not a quote or a credit note).",
        )
        .field("from"));
    }
    let next = match start {
        Some(d) => check_date(d, "start")?,
        None => {
            let today = crate::today();
            add_months(&format!("{}-01", &today[..7]), 1)?
        }
    };
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO recurring (source_id, every, next_date, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![src.id, every, next, crate::db::now_utc()],
    )?;
    let id = tx.last_insert_rowid();
    audit::record(
        &tx,
        actor,
        "recurring.add",
        "recurring",
        Some(id),
        &format!(
            "{}: copy {} every {every} from {next}",
            recurring_ident(id),
            ident(src.id, src.number.as_deref())
        ),
        None,
    )?;
    tx.commit()?;
    Ok(id)
}

pub fn list(conn: &Connection, only_due: Option<&str>) -> Result<Vec<Recurring>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.source_id, i.number, c.name, r.every, r.next_date, r.active
         FROM recurring r JOIN invoices i ON i.id = r.source_id JOIN clients c ON c.id = i.client_id
         WHERE (?1 IS NULL OR (r.active = 1 AND r.next_date <= ?1)) ORDER BY r.next_date, r.id",
    )?;
    let rows = stmt.query_map([only_due], |r| {
        let number: Option<String> = r.get(2)?;
        let sid: i64 = r.get(1)?;
        Ok(Recurring {
            internal_id: r.get(0)?,
            id: recurring_ident(r.get(0)?),
            source: ident(sid, number.as_deref()),
            client: r.get(3)?,
            every: r.get(4)?,
            next_date: r.get(5)?,
            active: r.get(6)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

pub fn remove(conn: &mut Connection, what: &str, actor: Actor) -> Result<String> {
    let id: i64 = what
        .trim()
        .trim_start_matches("R-")
        .trim_start_matches("r-")
        .parse()
        .map_err(|_| {
            Error::invalid("bad_recurring_id", format!("`{what}` is not a recurring invoice."))
                .hint("They look like R-3: factum recurring list")
        })?;
    let tx = conn.transaction()?;
    if tx.execute("DELETE FROM recurring WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found(
            "recurring_not_found",
            format!("There is no {}.", recurring_ident(id)),
        ));
    }
    audit::record(
        &tx,
        actor,
        "recurring.remove",
        "recurring",
        Some(id),
        &format!("{} removed", recurring_ident(id)),
        None,
    )?;
    tx.commit()?;
    Ok(recurring_ident(id))
}

/// Prepares the drafts due up to today (at most 12 per recurring invoice, in case they piled
/// up). Returns (recurring, draft).
pub fn run(conn: &mut Connection, actor: Actor) -> Result<Vec<(String, String)>> {
    let today = crate::today();
    let mut made = vec![];
    for r in list(conn, Some(&today))? {
        let mut next = r.next_date.clone();
        let mut n = 0;
        while next <= today && n < 12 {
            let (id, _) = drafts::duplicate(conn, &r.source, Some(&next[..7]), actor)?;
            made.push((r.id.clone(), format!("D-{id}")));
            next = add_months(&next, months(&r.every))?;
            n += 1;
        }
        conn.execute(
            "UPDATE recurring SET next_date = ?1 WHERE id = ?2",
            params![next, r.internal_id],
        )?;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    #[test]
    fn months_add_up() {
        assert_eq!(super::add_months("2026-01-31", 1).unwrap(), "2026-02-28");
        assert_eq!(super::add_months("2026-11-01", 3).unwrap(), "2027-02-01");
        assert_eq!(super::add_months("2026-12-01", 12).unwrap(), "2027-12-01");
    }
}
