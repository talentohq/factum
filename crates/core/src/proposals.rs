//! Pending proposals: what the agent wanted to do and is waiting for the person's "yes". The CLI
//! stores them when it answers `needs_confirmation` and marks them done on confirmation. The
//! window shows them under "Activity": confirm by repeating the command, or dismiss.

use crate::audit::Actor;
use crate::error::{Error, Result};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    pub code: String,
    pub command: Vec<String>,
    pub summary: String,
    pub preview: Value,
    pub actor: String,
    pub status: String,
    pub created_at: String,
}

/// Stores the proposal with this code (or leaves it as is if it already exists).
pub fn record(
    conn: &Connection,
    code: &str,
    command: &[String],
    summary: &str,
    preview: &Value,
    actor: Actor,
) -> Result<()> {
    conn.execute(
        "INSERT INTO proposals (code, command, summary, preview, actor, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(code) DO NOTHING",
        params![
            code,
            serde_json::to_string(command).unwrap_or_default(),
            summary,
            preview.to_string(),
            actor.as_str(),
            crate::db::now_utc()
        ],
    )?;
    Ok(())
}

/// Marks the proposal as confirmed, and earlier ones for the same command as stale.
pub fn confirmed(conn: &Connection, code: &str, command: &[String]) -> Result<()> {
    let cmd = serde_json::to_string(command).unwrap_or_default();
    let now = crate::db::now_utc();
    conn.execute(
        "UPDATE proposals SET status = 'stale', decided_at = ?1 WHERE status = 'pending' AND command = ?2 AND code != ?3",
        params![now, cmd, code],
    )?;
    conn.execute(
        "UPDATE proposals SET status = 'confirmed', decided_at = ?1 WHERE code = ?2",
        params![now, code],
    )?;
    Ok(())
}

pub fn pending(conn: &Connection) -> Result<Vec<Proposal>> {
    let mut stmt = conn.prepare(
        "SELECT code, command, summary, preview, actor, status, created_at FROM proposals
         WHERE status = 'pending' ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let cmd: String = r.get(1)?;
        let preview: String = r.get(3)?;
        Ok(Proposal {
            code: r.get(0)?,
            command: serde_json::from_str(&cmd).unwrap_or_default(),
            summary: r.get(2)?,
            preview: serde_json::from_str(&preview).unwrap_or(Value::Null),
            actor: r.get(4)?,
            status: r.get(5)?,
            created_at: r.get(6)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

/// Dismisses a pending proposal ("no"). It stays in the table as `dismissed`.
pub fn dismiss(conn: &Connection, code: &str, actor: Actor) -> Result<Proposal> {
    let p = pending(conn)?.into_iter().find(|p| p.code == code).ok_or_else(|| {
        Error::not_found("proposal_not_found", format!("There is no pending proposal {code}."))
            .hint("factum proposal list")
    })?;
    conn.execute(
        "UPDATE proposals SET status = 'dismissed', decided_at = ?1 WHERE code = ?2",
        params![crate::db::now_utc(), code],
    )?;
    crate::audit::record(
        conn,
        actor,
        "proposal.dismiss",
        "proposal",
        None,
        &format!("Proposal dismissed: {}", p.summary),
        None,
    )?;
    Ok(p)
}
