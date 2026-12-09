//! The core of factum: data, calculations, configuration and theme. No Qt, so that the
//! CLI (what the agent uses) does not depend on the UI. The window calls the same code.
//!
//! Rules that are never broken:
//! - Amounts in integer cents; no `f64` in calculations (`money`).
//! - Totals and status are computed here, never in the window or in the agent.
//! - Every write leaves a trace in the history, in the same transaction (`audit`).

// Errors carry a hint and candidates: larger than clippy likes, and rare.
#![allow(clippy::result_large_err)]

pub mod audit;
pub mod calc;
pub mod check;
pub mod config;
pub mod db;
pub mod demo;
pub mod drafts;
pub mod error;
pub mod expenses;
pub mod formats;
pub mod import;
pub mod invoices;
pub mod issuing;
pub mod money;
pub mod parties;
pub mod paths;
pub mod payments;
pub mod period;
pub mod policy;
pub mod proposals;
pub mod quotes;
pub mod receivables;
pub mod recurring;
pub mod tax;
pub mod theme;
pub mod time_entries;
pub mod year;
pub mod zip;

pub use audit::Actor;
pub use db::Db;
pub use error::{Error, Kind, Result, Warning};

/// Today's (local) date in ISO. `FACTUM_TODAY=2026-11-12` pins it, for tests and screenshots.
pub fn today() -> String {
    if let Ok(t) = std::env::var("FACTUM_TODAY")
        && invoices::days_between(&t, &t).is_some()
    {
        return t;
    }
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    now.date()
        .format(&time::macros::format_description!("[year]-[month]-[day]"))
        .unwrap_or_default()
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
