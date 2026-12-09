//! History of who did what. Every write in the core leaves an entry in the same transaction as
//! the change, so there can be no change without a trace. It is the safety net when the agent
//! is working (`factum log --actor agent`).

use crate::error::{Error, Result};
use rusqlite::{Connection, params};
use serde::Serialize;

/// Who makes the change. Not security (the agent runs factum as you): it is memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Human,
    Agent,
    /// factum on its own: migrations, sample data.
    System,
}

impl Actor {
    pub fn as_str(self) -> &'static str {
        match self {
            Actor::Human => "human",
            Actor::Agent => "agent",
            Actor::System => "system",
        }
    }
    pub fn parse(s: &str) -> Option<Actor> {
        match s {
            "human" => Some(Actor::Human),
            "agent" => Some(Actor::Agent),
            "system" => Some(Actor::System),
            _ => None,
        }
    }
}

pub fn record(
    conn: &Connection,
    actor: Actor,
    action: &str,
    entity: &str,
    entity_id: Option<i64>,
    summary: &str,
    detail: Option<&serde_json::Value>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO audit (at, actor, action, entity, entity_id, summary, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            crate::db::now_utc(),
            actor.as_str(),
            action,
            entity,
            entity_id,
            summary,
            detail.map(|d| d.to_string())
        ],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: i64,
    pub at: String,
    pub actor: String,
    pub action: String,
    pub entity: String,
    pub entity_id: Option<i64>,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
    /// The command that undoes it, if there is one and it is still possible: the draft that was
    /// created, the payment, the sent mark, the expense, the time entry. Nothing else is undone
    /// (issued documents are corrected instead).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo: Option<Vec<String>>,
}

/// The opposite command of a history entry, given how things stand now.
fn undo_of(
    conn: &Connection,
    action: &str,
    id: Option<i64>,
    detail: Option<&serde_json::Value>,
) -> Option<Vec<String>> {
    let id = id?;
    let exists = |sql: &str| -> bool { conn.query_row(sql, [id], |_| Ok(())).is_ok() };
    let v = |xs: &[&str]| Some(xs.iter().map(|x| x.to_string()).collect());
    match action {
        "invoice.create" | "invoice.duplicate" | "invoice.correct" | "quote.create" | "time.invoice" => {
            let kind: String = conn
                .query_row(
                    "SELECT kind FROM invoices WHERE id = ?1 AND status = 'draft'",
                    [id],
                    |r| r.get(0),
                )
                .ok()?;
            let draft = format!("D-{id}");
            v(&[if kind == "quote" { "quote" } else { "invoice" }, "delete", &draft])
        }
        "payment.add" => {
            let p = detail?.get("payment")?.as_str()?.to_string();
            let pid: i64 = p.trim_start_matches("P-").parse().ok()?;
            conn.query_row("SELECT 1 FROM payments WHERE id = ?1", [pid], |_| Ok(()))
                .ok()?;
            v(&["payment", "remove", &p])
        }
        "invoice.mark_sent" => {
            let number: String = conn
                .query_row(
                    "SELECT number FROM invoices WHERE id = ?1 AND sent_at IS NOT NULL",
                    [id],
                    |r| r.get(0),
                )
                .ok()?;
            v(&["invoice", "mark-sent", &number, "--undo"])
        }
        "expense.add" if exists("SELECT 1 FROM expenses WHERE id = ?1") => {
            v(&["expense", "delete", &format!("E-{id}")])
        }
        "time.add" if exists("SELECT 1 FROM time_entries WHERE id = ?1 AND invoice_id IS NULL") => {
            v(&["time", "delete", &format!("T-{id}")])
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub actor: Option<Actor>,
    pub entity: Option<String>,
    /// Only entries for this one thing (with `entity`): invoice 52…
    pub entity_id: Option<i64>,
    pub limit: u32,
}

/// Most recent first.
pub fn list(conn: &Connection, f: &Filter) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, actor, action, entity, entity_id, summary, detail FROM audit
         WHERE (?1 IS NULL OR actor = ?1) AND (?2 IS NULL OR entity = ?2) AND (?4 IS NULL OR entity_id = ?4)
         ORDER BY id DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![f.actor.map(Actor::as_str), f.entity, f.limit.max(1), f.entity_id],
        |r| {
            let detail: Option<String> = r.get(7)?;
            Ok(Entry {
                id: r.get(0)?,
                at: r.get(1)?,
                actor: r.get(2)?,
                action: r.get(3)?,
                entity: r.get(4)?,
                entity_id: r.get(5)?,
                summary: r.get(6)?,
                detail: detail.and_then(|d| serde_json::from_str(&d).ok()),
                undo: None,
            })
        },
    )?;
    let mut out = rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)?;
    for e in &mut out {
        e.undo = undo_of(conn, &e.action, e.entity_id, e.detail.as_ref());
    }
    Ok(out)
}
