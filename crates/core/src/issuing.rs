//! Issue, reopen, credit and mark as sent.
//!
//! **No gaps by construction**: the number is assigned on issue, inside
//! the same transaction that freezes the invoice; drafts do not use up a number; what is issued
//! is never deleted (it is voided with a credit note); a reopened invoice keeps its number. This
//! meets the strictest rule in Europe without per-country rules.
//!
//! On issue, a full copy of the document is frozen (`snapshot`): issuer, client, rates,
//! mentions and exchange rate. Changing your address or the VAT rate later does not rewrite what
//! was issued.

use crate::audit::{self, Actor};
use crate::config::{Config, Series};
use crate::drafts::check_date;
use crate::error::{Error, Result, Warning};
use crate::invoices::{self, InvoiceRecord, ident};
use crate::parties;
use crate::tax::{self, Treatment};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

// ---------- numbering ----------

/// Renders a number: `format_number("{year}-{n:03}", 2026, 15) == "2026-015"`.
pub fn format_number(pattern: &str, year: i32, n: u32) -> Result<String> {
    let mut out = String::new();
    let mut rest = pattern;
    let mut has_n = false;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..]
            .find('}')
            .map(|c| open + c)
            .ok_or_else(|| bad_pattern(pattern))?;
        let token = &rest[open + 1..close];
        match token {
            "year" => out.push_str(&format!("{year:04}")),
            "yy" => out.push_str(&format!("{:02}", year % 100)),
            "n" => {
                has_n = true;
                out.push_str(&n.to_string());
            }
            t if t.starts_with("n:0") => {
                let width: usize = t[3..].parse().map_err(|_| bad_pattern(pattern))?;
                has_n = true;
                out.push_str(&format!("{n:0width$}"));
            }
            _ => return Err(bad_pattern(pattern)),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    if !has_n {
        return Err(bad_pattern(pattern));
    }
    Ok(out)
}

/// The reverse of `format_number`: from "2026-014" and "{year}-{n:03}" gets (year, 14). Used to
/// leave the series ready after importing invoices from another tool.
pub fn parse_number(pattern: &str, number: &str) -> Option<(Option<i32>, u32)> {
    let (mut pat, mut num) = (pattern, number);
    let (mut year, mut n) = (None, None);
    loop {
        match pat.find('{') {
            None => return (pat == num).then_some((year, n?)),
            Some(open) => {
                let lit = &pat[..open];
                num = num.strip_prefix(lit)?;
                let close = pat[open..].find('}')? + open;
                let token = &pat[open + 1..close];
                pat = &pat[close + 1..];
                let digits: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
                let take = match token {
                    "year" => 4,
                    "yy" => 2,
                    _ => digits.len(),
                };
                if digits.len() < take || take == 0 {
                    return None;
                }
                let v = &digits[..take];
                match token {
                    "year" => year = v.parse().ok(),
                    "yy" => year = v.parse::<i32>().ok().map(|y| 2000 + y),
                    _ => n = v.parse().ok(),
                }
                num = &num[take..];
            }
        }
    }
}

/// After importing: make the series counter sit after the highest number of each year.
pub fn bump_counter(conn: &Connection, series: &str, s: &Series, number: &str) -> Result<bool> {
    let Some((year, n)) = parse_number(&s.pattern, number) else {
        return Ok(false);
    };
    let period = if s.reset == "yearly" {
        year.map(|y| y.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    conn.execute(
        "INSERT INTO series_counters (series, period, last) VALUES (?1, ?2, ?3)
         ON CONFLICT(series, period) DO UPDATE SET last = max(last, ?3)",
        params![series, period, n],
    )?;
    Ok(true)
}

/// The next number of a series for a date, without using it up (to warn, not to issue).
pub fn peek_number(conn: &Connection, name: &str, s: &Series, date: &str) -> Result<String> {
    let year = year_of(date)?;
    let period = if s.reset == "yearly" {
        year.to_string()
    } else {
        String::new()
    };
    let last: Option<i64> = conn
        .query_row(
            "SELECT last FROM series_counters WHERE series = ?1 AND period = ?2",
            params![name, period],
            |r| r.get(0),
        )
        .optional()?;
    format_number(
        &s.pattern,
        year,
        last.map(|l| l + 1).unwrap_or(0).max(s.start as i64) as u32,
    )
}

/// The first number of a series when there is no database yet.
pub fn first_number(s: &Series, date: &str) -> Result<String> {
    format_number(&s.pattern, year_of(date)?, s.start.max(1))
}

/// "Continue from 15": the next number of a series (for the year of `date` if it resets every
/// year). It cannot go backwards: what was already issued is never repeated.
pub fn set_next(conn: &Connection, name: &str, s: &Series, next: u32, date: &str, actor: Actor) -> Result<String> {
    if next == 0 {
        return Err(Error::invalid("bad_next", "The next number must be 1 or more.").field("next"));
    }
    let year = year_of(date)?;
    let period = if s.reset == "yearly" {
        year.to_string()
    } else {
        String::new()
    };
    let last: Option<i64> = conn
        .query_row(
            "SELECT last FROM series_counters WHERE series = ?1 AND period = ?2",
            params![name, period],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(l) = last
        && (next as i64) <= l
    {
        return Err(Error::conflict(
            "number_used",
            format!(
                "{} is already used: numbers never go back.",
                format_number(&s.pattern, year, l as u32)?
            ),
        )
        .field("next")
        .hint(format!("The next one can be {} or later.", l + 1)));
    }
    conn.execute(
        "INSERT INTO series_counters (series, period, last) VALUES (?1, ?2, ?3)
         ON CONFLICT(series, period) DO UPDATE SET last = ?3",
        params![name, period, next as i64 - 1],
    )?;
    let number = format_number(&s.pattern, year, next)?;
    crate::audit::record(
        conn,
        actor,
        "series.set",
        "series",
        None,
        &format!("Series `{name}` continues at {number}"),
        None,
    )?;
    Ok(number)
}

fn bad_pattern(p: &str) -> Error {
    Error::invalid(
        "bad_series_pattern",
        format!("The numbering pattern `{p}` is not valid."),
    )
    .field("series.pattern")
    .hint("Tokens: {year} {yy} {n} {n:03}, plus literal text; {n} is required. `factum help series`.")
}

/// Warnings about a series: yearly reset without the year in the number (FR and IT do not allow it).
pub fn series_warnings(name: &str, s: &Series) -> Vec<Warning> {
    let mut w = vec![];
    if s.reset == "yearly" && !s.pattern.contains("{year}") && !s.pattern.contains("{yy}") {
        w.push(
            Warning::new(
                "yearly_reset_without_year",
                format!("Series `{name}` starts again every year but its numbers do not include the year."),
            )
            .hint("Numbers would repeat across years. Add {year} to the pattern, or set reset = \"never\"."),
        );
    }
    if s.reset != "yearly" && s.reset != "never" {
        w.push(Warning::new(
            "bad_series_reset",
            format!("Series `{name}`: reset must be \"yearly\" or \"never\"."),
        ));
    }
    w
}

fn series<'a>(cfg: &'a Config, name: &str) -> Result<&'a Series> {
    cfg.series.get(name).ok_or_else(|| {
        Error::invalid(
            "unknown_series",
            format!("There is no numbering series called `{name}`."),
        )
        .field("series")
        .hint(format!(
            "Series: {}. Add one in config.toml (`factum help series`).",
            cfg.series.keys().cloned().collect::<Vec<_>>().join(", ")
        ))
    })
}

/// Next free number of the series, and records it. Runs inside the issuing transaction.
fn take_number(conn: &Connection, name: &str, s: &Series, issue_date: &str) -> Result<String> {
    let year: i32 = issue_date[..4]
        .parse()
        .map_err(|_| Error::invalid("bad_date", "Bad issue date.").field("issue_date"))?;
    let period = if s.reset == "yearly" {
        year.to_string()
    } else {
        String::new()
    };
    let last: Option<i64> = conn
        .query_row(
            "SELECT last FROM series_counters WHERE series = ?1 AND period = ?2",
            params![name, period],
            |r| r.get(0),
        )
        .optional()?;
    let mut n = last.map(|l| l + 1).unwrap_or(0).max(s.start as i64) as u32;
    loop {
        let number = format_number(&s.pattern, year, n)?;
        let taken: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM invoices WHERE series = ?1 AND number = ?2)",
            params![name, number],
            |r| r.get(0),
        )?;
        if !taken {
            conn.execute(
                "INSERT INTO series_counters (series, period, last) VALUES (?1, ?2, ?3)
                 ON CONFLICT(series, period) DO UPDATE SET last = ?3",
                params![name, period, n],
            )?;
            return Ok(number);
        }
        n += 1;
    }
}

/// The year of an ISO date (`2026-11-12` → 2026).
fn year_of(date: &str) -> Result<i32> {
    date.get(..4)
        .and_then(|y| y.parse().ok())
        .ok_or_else(|| Error::invalid("bad_date", format!("`{date}` is not a date.")))
}

fn add_days(date: &str, days: i64) -> Result<String> {
    let fmt = time::macros::format_description!("[year]-[month]-[day]");
    let d =
        time::Date::parse(date, &fmt).map_err(|_| Error::invalid("bad_date", format!("`{date}` is not a date.")))?;
    Ok((d + time::Duration::days(days)).format(&fmt).unwrap_or_default())
}

// ---------- issuing ----------

/// What would make the invoice illegal across the EU (art. 226): this does block. Everything else warns.
fn blockers(doc: &invoices::InvoiceDoc) -> Vec<(String, String)> {
    let mut b = vec![];
    match &doc.seller {
        None => b.push(("issuer".into(), "your details are not set (factum issuer set)".into())),
        Some(s) => {
            if s.vat_id.is_none() && s.tax_id.is_none() {
                b.push((
                    "issuer.vat_id".into(),
                    "your VAT or tax number is missing (factum issuer set --vat-id …)".into(),
                ));
            }
            if s.address.lines.is_empty() || s.address.city.is_none() {
                b.push((
                    "issuer.address".into(),
                    "your address is incomplete (factum issuer set --address … --city …)".into(),
                ));
            }
        }
    }
    let slug = doc.buyer.slug.clone().unwrap_or_default();
    if doc.buyer.address.lines.is_empty() || doc.buyer.address.city.is_none() {
        b.push((
            "client.address".into(),
            format!(
                "{}'s address is incomplete (factum client edit {slug} --address … --city …)",
                doc.buyer.name
            ),
        ));
    }
    if Treatment::parse(&doc.treatment).is_some_and(|t| t.needs_buyer_vat_id()) && doc.buyer.vat_id.is_none() {
        b.push((
            "client.vat_id".into(),
            format!(
                "{} needs a VAT number for {} (factum client edit {slug} --vat-id …)",
                doc.buyer.name, doc.treatment
            ),
        ));
    }
    if doc.lines.is_empty() {
        b.push((
            "lines".into(),
            format!("it has no lines (factum invoice add-line {} …)", doc.id),
        ));
    }
    b
}

/// Issues a draft: gives it a number and dates and freezes it. Issuing something already issued does nothing
/// (and says so with a warning): repeating the command is safe.
pub fn issue(conn: &mut Connection, what: &str, cfg: &Config, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let r = invoices::record(conn, invoices::resolve(conn, what)?)?;
    let id_text = ident(r.id, r.number.as_deref());
    if r.status == "issued" {
        return Ok((
            r.id,
            vec![Warning::new(
                "already_issued",
                format!("{id_text} was already issued; nothing changed."),
            )],
        ));
    }
    if r.status != "draft" {
        return Err(Error::conflict(
            "cannot_issue",
            format!("{id_text} is {} and cannot be issued.", r.status),
        ));
    }
    let today = crate::today();
    let issue_date = match &r.issue_date {
        Some(d) => d.clone(),
        None => today.clone(),
    };
    let (mut doc, mut warnings) = {
        // Compute with the issue date already set (it decides the rates if there is no period).
        let mut probe = invoices::record(conn, r.id)?;
        probe.issue_date = Some(issue_date.clone());
        invoices::compute(conn, &probe, &today)?
    };
    let b = blockers(&doc);
    if !b.is_empty() {
        let list: Vec<String> = b.iter().map(|x| x.1.clone()).collect();
        return Err(Error::invalid(
            "cannot_issue",
            format!("{id_text} cannot be issued yet: {}.", list.join("; ")),
        )
        .field(b[0].0.clone())
        .hint("Fix those and issue again. Everything else is only a warning."));
    }
    for m in doc.mentions.iter().filter(|m| !m.reviewed) {
        warnings.push(
            Warning::new(
                "mention_unreviewed",
                format!(
                    "The `{}` text in `{}` has not been reviewed by a native speaker yet: “{}”.",
                    m.key, m.language, m.text
                ),
            )
            .hint("Check it; to change it put yours in ~/.config/factum/taxes.d/mentions.toml."),
        );
    }
    // To a business in another EU country your VAT number goes with its country prefix (VIES).
    if Treatment::parse(&doc.treatment).is_some_and(|t| t.needs_buyer_vat_id())
        && let Some(v) = doc.seller.as_ref().and_then(|s| s.vat_id.as_deref())
        && !v.chars().take(2).all(|c| c.is_ascii_uppercase())
    {
        warnings.push(
            Warning::new(
                "seller_vat_prefix",
                format!("Your VAT number `{v}` has no country prefix; an invoice to a business in another EU country needs it."),
            )
            .hint("factum issuer set --vat-id ES… (with the two letters of your country)"),
        );
    }
    let issuer = parties::require_issuer(conn)?;
    if let Some(note) = tax::country(&issuer.country)?.0.issuing_note {
        warnings.push(Warning::new("issuing_not_supported", note));
    }
    let series_name = r.series.clone();
    let s = series(cfg, &series_name)?;
    warnings.extend(series_warnings(&series_name, s));
    let client = parties::client_by_id(conn, r.client_id)?.0;
    let due_date = match (&r.due_date, r.kind.as_str()) {
        (Some(d), _) => d.clone(),
        (None, "credit_note") => issue_date.clone(),
        // A quote does not fall due: it is valid until.
        (None, "quote") => add_days(&issue_date, cfg.invoice.quote_days as i64)?,
        (None, _) => add_days(
            &issue_date,
            client.payment_days.unwrap_or(cfg.invoice.payment_days as i64),
        )?,
    };

    let tx = conn.transaction()?;
    // Chronological order: a date before the last issued one in the series is odd (FR forbids it).
    let last_date: Option<String> = tx
        .query_row(
            "SELECT max(issue_date) FROM invoices WHERE series = ?1 AND status != 'draft' AND id != ?2",
            params![series_name, r.id],
            |x| x.get(0),
        )
        .optional()?
        .flatten();
    if last_date.as_deref().is_some_and(|d| d > issue_date.as_str()) {
        warnings.push(
            Warning::new(
                "date_out_of_order",
                format!(
                    "Issue date {issue_date} is earlier than the last issued invoice of the series ({}).",
                    last_date.unwrap()
                ),
            )
            .hint("Numbers should follow the dates; some countries (France) require it."),
        );
    }
    let number = match &r.number {
        Some(n) => n.clone(), // reopened: keeps its number
        None => take_number(&tx, &series_name, s, &issue_date)?,
    };
    let now = crate::db::now_utc();
    // Freeze: rates on the lines, treatment, language and issuer currency.
    for l in &doc.lines {
        tx.execute(
            "UPDATE invoice_lines SET vat_category = ?1, vat_rate = ?2 WHERE invoice_id = ?3 AND position = ?4",
            params![l.vat.category, l.vat.rate, r.id, l.id.parse::<i64>().unwrap_or(0)],
        )?;
    }
    tx.execute(
        "UPDATE invoices SET status = 'issued', number = ?1, issue_date = ?2, due_date = ?3, issued_at = ?4, treatment = ?5,
                language = ?6, tax_currency = ?7, updated_at = ?4 WHERE id = ?8",
        params![number, issue_date, due_date, now, doc.treatment, doc.language, doc.tax_currency, r.id],
    )?;
    doc.id = number.clone();
    doc.number = Some(number.clone());
    doc.issue_date = Some(issue_date.clone());
    doc.due_date = Some(due_date.clone());
    doc.issued_at = Some(now.clone());
    doc.status = invoices::Status::Issued;
    let snapshot = serde_json::to_string(&doc).expect("the document can be serialized");
    tx.execute(
        "UPDATE invoices SET snapshot = ?1 WHERE id = ?2",
        params![snapshot, r.id],
    )?;
    let what = match doc.kind.as_str() {
        "credit_note" => "Credit note",
        "quote" => "Quote",
        _ => "Invoice",
    };
    audit::record(
        &tx,
        actor,
        "invoice.issue",
        "invoice",
        Some(r.id),
        &format!(
            "{what} {number} issued to {}: {} {} (was {id_text})",
            doc.buyer.name, doc.totals.payable, doc.currency
        ),
        Some(
            &json!({ "number": number, "draft": id_text, "issue_date": issue_date, "payable": doc.totals.payable, "currency": doc.currency }),
        ),
    )?;
    tx.commit()?;
    Ok((r.id, warnings))
}

fn issued_record(conn: &Connection, what: &str) -> Result<InvoiceRecord> {
    let r = invoices::record(conn, invoices::resolve(conn, what)?)?;
    if r.status != "issued" {
        return Err(Error::conflict(
            "not_issued",
            format!("{} is not issued.", ident(r.id, r.number.as_deref())),
        )
        .field("invoice")
        .hint("Drafts can be changed directly: factum invoice edit …"));
    }
    Ok(r)
}

/// Turns an issued invoice nobody has seen back into a draft: not sent, no payments or credit notes.
/// Keeps its number (leaves no gap). Can be turned off with `reopen = false`.
pub fn reopen(conn: &mut Connection, what: &str, cfg: &Config, actor: Actor) -> Result<i64> {
    let r = issued_record(conn, what)?;
    let id = ident(r.id, r.number.as_deref());
    let correct_hint = format!("Correct it with a credit note instead: factum invoice correct {id}");
    if !cfg.invoice.reopen {
        return Err(Error::conflict(
            "reopen_disabled",
            "Reopening issued invoices is turned off (invoice.reopen = false).",
        )
        .hint(correct_hint));
    }
    if r.sent_at.is_some() {
        return Err(Error::conflict(
            "already_sent",
            format!("{id} was already sent, so it cannot be reopened."),
        )
        .hint(correct_hint));
    }
    let paid: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM payments WHERE invoice_id = ?1)",
        [r.id],
        |x| x.get(0),
    )?;
    let credited: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM invoices WHERE corrects_id = ?1 AND status != 'draft')",
        [r.id],
        |x| x.get(0),
    )?;
    if paid || credited {
        let why = if paid { "has payments" } else { "has credit notes" };
        return Err(
            Error::conflict("cannot_reopen", format!("{id} {why}, so it cannot be reopened.")).hint(correct_hint),
        );
    }
    let pdf: Option<String> = conn.query_row("SELECT pdf FROM invoices WHERE id = ?1", [r.id], |x| x.get(0))?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE invoices SET status = 'draft', snapshot = NULL, issued_at = NULL, pdf = NULL, updated_at = ?1 WHERE id = ?2",
        params![crate::db::now_utc(), r.id],
    )?;
    audit::record(
        &tx,
        actor,
        "invoice.reopen",
        "invoice",
        Some(r.id),
        &format!("{id} reopened as a draft (keeps its number)"),
        None,
    )?;
    tx.commit()?;
    // Its PDF is no longer valid: another one will be made when it is issued again. Nobody had received it.
    if let Some(p) = pdf {
        let _ = std::fs::remove_file(p);
    }
    Ok(r.id)
}

/// Prepares a credit note (corrective invoice) for an issued invoice: a draft with all its lines
/// negated, in the credit note series. For a partial credit, remove or change lines before issuing.
pub fn correct(conn: &mut Connection, what: &str, reason: Option<&str>, actor: Actor) -> Result<(i64, Vec<Warning>)> {
    let r = issued_record(conn, what)?;
    let id = ident(r.id, r.number.as_deref());
    if r.kind == "quote" {
        return Err(Error::invalid(
            "correct_quote",
            format!("{id} is a quote: reject it or make a new one; quotes are not corrected."),
        )
        .field("invoice"));
    }
    if r.kind == "credit_note" {
        return Err(Error::invalid(
            "correct_credit_note",
            format!("{id} is a credit note; correct the original invoice instead."),
        )
        .field("invoice"));
    }
    // If this invoice already has a draft credit note, reuse it: repeating the command makes no other.
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM invoices WHERE corrects_id = ?1 AND status = 'draft' ORDER BY id LIMIT 1",
            [r.id],
            |x| x.get(0),
        )
        .optional()?;
    if let Some(cid) = existing {
        let w = Warning::new(
            "credit_note_exists",
            format!("There is already a draft credit note for {id}: D-{cid}. No second one was made."),
        )
        .hint(format!(
            "Change it with remove-line/add-line and issue it, or delete it: factum invoice delete D-{cid}"
        ));
        return Ok((cid, vec![w]));
    }
    let doc = invoices::build(conn, r.id, &crate::today())?.0;
    let tx = conn.transaction()?;
    let now = crate::db::now_utc();
    tx.execute(
        "INSERT INTO invoices (kind, status, series, client_id, treatment, period_start, period_end, currency, exchange_rate,
                               rate_date, rate_source, withholding, language, reference, corrects_id, correction_reason,
                               created_at, updated_at)
         VALUES ('credit_note', 'draft', 'credit_note', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
        params![
            r.client_id,
            doc.treatment,
            r.period_start,
            r.period_end,
            r.currency,
            r.exchange_rate,
            r.rate_date,
            r.rate_source,
            r.withholding,
            doc.language,
            r.reference,
            r.id,
            reason.map(str::trim).filter(|s| !s.is_empty()),
            now
        ],
    )?;
    let cid = tx.last_insert_rowid();
    // Same rates as the original (no key: they are not recalculated by date).
    for l in &doc.lines {
        let neg = if let Some(q) = l.quantity.strip_prefix('-') {
            q.to_string()
        } else {
            format!("-{}", l.quantity)
        };
        tx.execute(
            "INSERT INTO invoice_lines (invoice_id, position, name, description, quantity, unit, unit_price, vat_category,
                                        vat_rate, vat_rate_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL)",
            params![
                cid,
                l.id.parse::<i64>().unwrap_or(0),
                l.name,
                l.description,
                neg,
                l.unit,
                crate::money::parse_cents(&l.unit_price).unwrap_or(0),
                l.vat.category,
                l.vat.rate
            ],
        )?;
    }
    let w = invoices::compute(&tx, &invoices::record(&tx, cid)?, &crate::today())?.1;
    audit::record(
        &tx,
        actor,
        "invoice.correct",
        "invoice",
        Some(cid),
        &format!("Draft credit note D-{cid} prepared to correct {id}"),
        Some(&json!({ "corrects": id, "reason": reason })),
    )?;
    tx.commit()?;
    Ok((cid, w))
}

/// Marks an issued invoice as sent (the agent does it after sending it, or you). After that it can no
/// longer be reopened. `undo` removes the mark.
pub fn mark_sent(conn: &mut Connection, what: &str, date: Option<&str>, undo: bool, actor: Actor) -> Result<i64> {
    let r = issued_record(conn, what)?;
    let id = ident(r.id, r.number.as_deref());
    let when = match (undo, date) {
        (true, _) => None,
        (false, Some(d)) => Some(check_date(d, "date")?),
        (false, None) => Some(crate::today()),
    };
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE invoices SET sent_at = ?1, updated_at = ?2 WHERE id = ?3",
        params![when, crate::db::now_utc(), r.id],
    )?;
    let summary = match &when {
        Some(d) => format!("{id} marked as sent on {d}"),
        None => format!("{id} no longer marked as sent"),
    };
    audit::record(&tx, actor, "invoice.mark_sent", "invoice", Some(r.id), &summary, None)?;
    tx.commit()?;
    Ok(r.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_patterns() {
        assert_eq!(format_number("{year}-{n:03}", 2026, 15).unwrap(), "2026-015");
        assert_eq!(format_number("R{yy}/{n}", 2026, 7).unwrap(), "R26/7");
        assert_eq!(format_number("F{n:05}", 2026, 1234).unwrap(), "F01234");
        assert_eq!(
            format_number("{year}-{n:03}", 2026, 1234).unwrap(),
            "2026-1234",
            "more digits if needed"
        );
        assert_eq!(format_number("{year}", 2026, 1).unwrap_err().code, "bad_series_pattern");
        assert_eq!(
            format_number("{month}-{n}", 2026, 1).unwrap_err().code,
            "bad_series_pattern"
        );
        assert_eq!(format_number("{n", 2026, 1).unwrap_err().code, "bad_series_pattern");
    }

    #[test]
    fn numbers_read_back() {
        assert_eq!(parse_number("{year}-{n:03}", "2026-014"), Some((Some(2026), 14)));
        assert_eq!(parse_number("R{yy}/{n}", "R26/7"), Some((Some(2026), 7)));
        assert_eq!(parse_number("F-{n:04}", "F-0123"), Some((None, 123)));
        assert_eq!(parse_number("{year}-{n:03}", "FAC-14"), None);
        assert_eq!(parse_number("{year}-{n:03}", "2026-014b"), None);
    }

    #[test]
    fn yearly_reset_needs_the_year() {
        let s = Series {
            pattern: "F-{n:04}".into(),
            reset: "yearly".into(),
            start: 1,
        };
        assert_eq!(series_warnings("invoice", &s)[0].code, "yearly_reset_without_year");
        let s = Series {
            pattern: "F-{n:04}".into(),
            reset: "never".into(),
            start: 1,
        };
        assert!(series_warnings("invoice", &s).is_empty());
    }

    #[test]
    fn days() {
        assert_eq!(add_days("2026-11-12", 30).unwrap(), "2026-12-12");
        assert_eq!(add_days("2026-12-31", 1).unwrap(), "2027-01-01");
    }
}
