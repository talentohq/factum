//! Year-end close: it does not really close anything (next year's numbering starts on its own if
//! the pattern contains the year). It reviews what is pending, backs up the database and records it.
//! It warns; it does not block.

use crate::audit::{self, Actor};
use crate::config::Config;
use crate::db::Db;
use crate::error::{Result, Warning};
use crate::issuing;
use crate::period;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Close {
    pub year: i32,
    pub invoices_issued: i64,
    pub sales_base: String,
    pub vat_result: String,
    pub drafts: i64,
    pub unpaid: i64,
    pub expenses_without_receipt: usize,
    /// The first number of each series next year.
    pub next_year_numbers: Vec<(String, String)>,
    pub backup: Option<String>,
    pub warnings: Vec<Warning>,
}

pub fn close(db: &mut Db, year: i32, cfg: &Config, dry_run: bool, actor: Actor) -> Result<Close> {
    let today = crate::today();
    let rep = period::report(&db.conn, &year.to_string(), &today)?;
    let conn = &db.conn;
    let issued: i64 = conn.query_row(
        "SELECT count(*) FROM invoices WHERE status != 'draft' AND kind = 'invoice' AND substr(issue_date, 1, 4) = ?1",
        [year.to_string()],
        |r| r.get(0),
    )?;
    let drafts: i64 = conn.query_row("SELECT count(*) FROM invoices WHERE status = 'draft'", [], |r| r.get(0))?;
    let page = crate::invoices::list(conn, &crate::invoices::ListQuery::default(), &today)?;
    let unpaid = page
        .items
        .iter()
        .filter(|r| {
            r.issue_date
                .as_deref()
                .is_some_and(|d| d.starts_with(&year.to_string()))
                && r.outstanding_cents > 0
        })
        .count() as i64;
    let mut warnings = rep.warnings.clone();
    if unpaid > 0 {
        warnings.push(
            Warning::new("unpaid", format!("{unpaid} invoice(s) of {year} are still unpaid."))
                .hint("factum report aging"),
        );
    }
    let next_year = format!("{}-01-01", year + 1);
    let mut next = vec![];
    for (name, s) in &cfg.series {
        warnings.extend(issuing::series_warnings(name, s));
        next.push((name.clone(), issuing::peek_number(conn, name, s, &next_year)?));
    }
    let backup = if dry_run {
        None
    } else {
        let p = db.backup(&format!("year-close-{year}"))?;
        audit::record(
            &db.conn,
            actor,
            "year.close",
            "database",
            None,
            &format!("Year {year} closed: checks done and backup made"),
            None,
        )?;
        Some(p.display().to_string())
    };
    Ok(Close {
        year,
        invoices_issued: issued,
        sales_base: rep.sales.total_base,
        vat_result: rep.vat.result,
        drafts,
        unpaid,
        expenses_without_receipt: rep.purchases.without_attachment,
        next_year_numbers: next,
        backup,
        warnings,
    })
}
