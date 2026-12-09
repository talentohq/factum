//! "Who owes me?": outstanding amounts by age, and reminders.
//!
//! - Buckets: not due, 1–30, 31–60 and over 60 days.
//! - Totals are per currency: euros and pounds are never added together.
//! - Reminders are texts with placeholders (`share/texts/reminder-<level>.<lang>.md`) that factum
//!   fills in with the figures. **factum never sends anything**: the agent does, and records it
//!   with `reminder log`, so the next level is known next time.

use crate::audit::{self, Actor};
use crate::config::Reminders;
use crate::drafts::check_date;
use crate::error::{Error, Result, Warning};
use crate::formats::Format;
use crate::invoices::{self, Status, days_between};
use crate::money;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Bucket {
    #[serde(rename = "not_due")]
    NotDue,
    #[serde(rename = "1-30")]
    Days30,
    #[serde(rename = "31-60")]
    Days60,
    #[serde(rename = "60+")]
    Over60,
}

impl Bucket {
    pub fn of(days_overdue: i64) -> Bucket {
        match days_overdue {
            d if d <= 0 => Bucket::NotDue,
            1..=30 => Bucket::Days30,
            31..=60 => Bucket::Days60,
            _ => Bucket::Over60,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Buckets {
    pub not_due: String,
    #[serde(rename = "1-30")]
    pub d30: String,
    #[serde(rename = "31-60")]
    pub d60: String,
    #[serde(rename = "60+")]
    pub over60: String,
}

#[derive(Debug, Clone, Default)]
struct Sums {
    outstanding: i64,
    overdue: i64,
    buckets: [i64; 4],
    invoices: usize,
}

impl Sums {
    fn add(&mut self, cents: i64, b: Bucket) {
        self.outstanding += cents;
        if b != Bucket::NotDue {
            self.overdue += cents;
        }
        self.buckets[b as usize] += cents;
        self.invoices += 1;
    }
    fn buckets(&self) -> Buckets {
        let d = |i: usize| money::to_decimal(self.buckets[i]);
        Buckets {
            not_due: d(0),
            d30: d(1),
            d60: d(2),
            over60: d(3),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrencyTotal {
    pub currency: String,
    pub outstanding: String,
    pub overdue: String,
    pub buckets: Buckets,
    pub invoices: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientTotal {
    pub slug: String,
    pub name: String,
    pub currency: String,
    pub outstanding: String,
    pub overdue: String,
    pub buckets: Buckets,
    /// Days overdue of their most overdue invoice (0 if nothing is overdue).
    pub oldest_days_overdue: i64,
    pub invoices: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgingInvoice {
    pub id: String,
    pub client: String,
    pub client_name: String,
    pub currency: String,
    pub issue_date: Option<String>,
    pub due_date: Option<String>,
    /// Days since the due date (negative: days still to go).
    pub days_overdue: i64,
    pub bucket: Bucket,
    pub payable: String,
    pub paid: String,
    pub outstanding: String,
    pub reminders_sent: usize,
    pub last_reminder: Option<String>,
    pub last_reminder_level: Option<u8>,
    /// The reminder level that applies now (0 = none yet).
    pub suggested_level: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct Aging {
    pub as_of: String,
    pub totals: Vec<CurrencyTotal>,
    pub clients: Vec<ClientTotal>,
    pub invoices: Vec<AgingInvoice>,
}

#[derive(Debug, Clone, Default)]
pub struct AgingQuery {
    pub overdue_only: bool,
    pub client: Option<String>,
}

fn reminders_of(conn: &Connection, id: i64) -> Result<Vec<(String, u8)>> {
    let mut stmt = conn.prepare("SELECT date, level FROM reminders WHERE invoice_id = ?1 ORDER BY date, id")?;
    let rows = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

pub fn aging(conn: &Connection, q: &AgingQuery, levels: &Reminders, today: &str) -> Result<Aging> {
    let page = invoices::list(
        conn,
        &invoices::ListQuery {
            client: q.client.clone(),
            ..Default::default()
        },
        today,
    )?;
    let mut invoices_out = vec![];
    let mut by_currency: BTreeMap<String, Sums> = BTreeMap::new();
    let mut by_client: BTreeMap<(String, String), (String, Sums, i64)> = BTreeMap::new();
    for r in page.items {
        if r.kind != "invoice" || r.outstanding_cents <= 0 || matches!(r.status, Status::Draft | Status::Void) {
            continue;
        }
        let days = r.due_date.as_deref().and_then(|d| days_between(d, today)).unwrap_or(0);
        if q.overdue_only && days <= 0 {
            continue;
        }
        let bucket = Bucket::of(days);
        let sent = reminders_of(conn, r.internal_id)?;
        by_currency
            .entry(r.currency.clone())
            .or_default()
            .add(r.outstanding_cents, bucket);
        let c = by_client
            .entry((r.client.slug.clone(), r.currency.clone()))
            .or_insert_with(|| (r.client.name.clone(), Sums::default(), 0));
        c.1.add(r.outstanding_cents, bucket);
        c.2 = c.2.max(days.max(0));
        invoices_out.push(AgingInvoice {
            id: r.id.clone(),
            client: r.client.slug.clone(),
            client_name: r.client.name.clone(),
            currency: r.currency.clone(),
            issue_date: r.issue_date.clone(),
            due_date: r.due_date.clone(),
            days_overdue: days,
            bucket,
            payable: r.payable.clone(),
            paid: r.paid.clone(),
            outstanding: r.outstanding.clone(),
            reminders_sent: sent.len(),
            last_reminder: sent.last().map(|s| s.0.clone()),
            last_reminder_level: sent.last().map(|s| s.1),
            suggested_level: levels.level_for(days),
        });
    }
    // Most overdue first.
    invoices_out.sort_by(|a, b| b.days_overdue.cmp(&a.days_overdue).then(a.id.cmp(&b.id)));
    let mut clients: Vec<ClientTotal> = by_client
        .into_iter()
        .map(|((slug, currency), (name, s, oldest))| ClientTotal {
            slug,
            name,
            currency,
            outstanding: money::to_decimal(s.outstanding),
            overdue: money::to_decimal(s.overdue),
            buckets: s.buckets(),
            oldest_days_overdue: oldest,
            invoices: s.invoices,
        })
        .collect();
    clients.sort_by(|a, b| {
        b.oldest_days_overdue
            .cmp(&a.oldest_days_overdue)
            .then(a.name.cmp(&b.name))
    });
    Ok(Aging {
        as_of: today.to_string(),
        totals: by_currency
            .into_iter()
            .map(|(currency, s)| CurrencyTotal {
                currency,
                outstanding: money::to_decimal(s.outstanding),
                overdue: money::to_decimal(s.overdue),
                buckets: s.buckets(),
                invoices: s.invoices,
            })
            .collect(),
        clients,
        invoices: invoices_out,
    })
}

// ---------- reminders ----------

pub const TEXTS: &[(&str, &str)] = &[
    ("send.en", include_str!("../../../share/texts/send.en.md")),
    ("send.es", include_str!("../../../share/texts/send.es.md")),
    ("send.de", include_str!("../../../share/texts/send.de.md")),
    ("send.fr", include_str!("../../../share/texts/send.fr.md")),
    ("send.it", include_str!("../../../share/texts/send.it.md")),
    ("send.pt", include_str!("../../../share/texts/send.pt.md")),
    ("send.nl", include_str!("../../../share/texts/send.nl.md")),
    ("send.pl", include_str!("../../../share/texts/send.pl.md")),
    ("reminder-1.en", include_str!("../../../share/texts/reminder-1.en.md")),
    ("reminder-2.en", include_str!("../../../share/texts/reminder-2.en.md")),
    ("reminder-3.en", include_str!("../../../share/texts/reminder-3.en.md")),
    ("reminder-1.es", include_str!("../../../share/texts/reminder-1.es.md")),
    ("reminder-2.es", include_str!("../../../share/texts/reminder-2.es.md")),
    ("reminder-3.es", include_str!("../../../share/texts/reminder-3.es.md")),
    ("reminder-1.de", include_str!("../../../share/texts/reminder-1.de.md")),
    ("reminder-2.de", include_str!("../../../share/texts/reminder-2.de.md")),
    ("reminder-3.de", include_str!("../../../share/texts/reminder-3.de.md")),
    ("reminder-1.fr", include_str!("../../../share/texts/reminder-1.fr.md")),
    ("reminder-2.fr", include_str!("../../../share/texts/reminder-2.fr.md")),
    ("reminder-3.fr", include_str!("../../../share/texts/reminder-3.fr.md")),
    ("reminder-1.it", include_str!("../../../share/texts/reminder-1.it.md")),
    ("reminder-2.it", include_str!("../../../share/texts/reminder-2.it.md")),
    ("reminder-3.it", include_str!("../../../share/texts/reminder-3.it.md")),
    ("reminder-1.pt", include_str!("../../../share/texts/reminder-1.pt.md")),
    ("reminder-2.pt", include_str!("../../../share/texts/reminder-2.pt.md")),
    ("reminder-3.pt", include_str!("../../../share/texts/reminder-3.pt.md")),
    ("reminder-1.nl", include_str!("../../../share/texts/reminder-1.nl.md")),
    ("reminder-2.nl", include_str!("../../../share/texts/reminder-2.nl.md")),
    ("reminder-3.nl", include_str!("../../../share/texts/reminder-3.nl.md")),
    ("reminder-1.pl", include_str!("../../../share/texts/reminder-1.pl.md")),
    ("reminder-2.pl", include_str!("../../../share/texts/reminder-2.pl.md")),
    ("reminder-3.pl", include_str!("../../../share/texts/reminder-3.pl.md")),
];

/// The base text: the user's (`~/.config/factum/texts/`) or the package's; if there is none in
/// that language, English. Returns (text, language used, is it the user's?).
fn base_text(level: u8, lang: &str) -> (String, String, bool) {
    let user_dir = crate::paths::config_dir().join("texts");
    for l in [lang, "en"] {
        // Level 0 is not a reminder: the email that goes with the invoice when you send it.
        let name = if level == 0 {
            format!("send.{l}")
        } else {
            format!("reminder-{level}.{l}")
        };
        if let Ok(s) = std::fs::read_to_string(user_dir.join(format!("{name}.md"))) {
            return (s, l.to_string(), true);
        }
        if let Some((_, s)) = TEXTS.iter().find(|t| t.0 == name) {
            return (s.to_string(), l.to_string(), false);
        }
    }
    unreachable!("the English texts are always embedded in the binary")
}

#[derive(Debug, Clone, Serialize)]
pub struct ReminderText {
    pub invoice: String,
    pub level: u8,
    pub suggested_level: u8,
    pub language: String,
    pub to: Option<String>,
    pub subject: String,
    pub body: String,
    pub days_overdue: i64,
    pub outstanding: String,
    pub currency: String,
    pub reminders_sent: usize,
}

/// An invoice's reminder, filled in. `level` = the one requested, or the one that applies.
pub fn template(
    conn: &Connection,
    what: &str,
    level: Option<u8>,
    levels: &Reminders,
    today: &str,
) -> Result<(ReminderText, Vec<Warning>)> {
    let id = invoices::resolve(conn, what)?;
    let (doc, _) = invoices::build(conn, id, today)?;
    let mut w = vec![];
    if doc.kind != "invoice" || matches!(doc.status, Status::Draft | Status::Void) {
        return Err(Error::conflict(
            "nothing_to_remind",
            format!("{} is not an issued invoice with something to pay.", doc.id),
        ));
    }
    let due = money::parse_cents(&doc.totals.due).unwrap_or(0);
    let sending = level == Some(0);
    if due <= 0 && !sending {
        return Err(Error::conflict(
            "already_paid",
            format!("{} is already paid: nothing to remind.", doc.id),
        ));
    }
    let days = doc
        .due_date
        .as_deref()
        .and_then(|d| days_between(d, today))
        .unwrap_or(0);
    let suggested = levels.level_for(days);
    let level = level.unwrap_or(suggested.max(1));
    if level > 3 {
        return Err(Error::invalid(
            "bad_level",
            "The reminder level is 1, 2 or 3 (0: the email to send the invoice).",
        )
        .field("level"));
    }
    if days <= 0 && !sending {
        w.push(Warning::new(
            "not_overdue",
            format!(
                "{} is not overdue yet (due {}).",
                doc.id,
                doc.due_date.clone().unwrap_or_default()
            ),
        ));
    }
    let (text, lang, _) = base_text(level, &doc.language);
    if lang != doc.language {
        w.push(
            Warning::new(
                "reminder_language",
                format!(
                    "There is no reminder text in `{}` yet; this one is in English.",
                    doc.language
                ),
            )
            .hint(format!(
                "Write yours in ~/.config/factum/texts/reminder-{level}.{}.md (`factum help reminders`).",
                doc.language
            )),
        );
    }
    let f = Format::load(&lang)?;
    let seller = doc.seller.clone();
    let sent = reminders_of(conn, id)?;
    let fill = |s: &str| {
        s.replace("{client}", &doc.buyer.name)
            .replace("{number}", &doc.id)
            .replace(
                "{issue_date}",
                &doc.issue_date.as_deref().map(|d| f.date(d)).unwrap_or_default(),
            )
            .replace(
                "{due_date}",
                &doc.due_date.as_deref().map(|d| f.date(d)).unwrap_or_default(),
            )
            .replace("{days}", &days.max(0).to_string())
            .replace("{amount}", &f.money(due, &doc.currency))
            .replace(
                "{iban}",
                &seller
                    .as_ref()
                    .and_then(|s| s.iban.clone())
                    .map(|i| {
                        i.chars()
                            .collect::<Vec<_>>()
                            .chunks(4)
                            .map(|c| c.iter().collect::<String>())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default(),
            )
            .replace("{seller}", &seller.as_ref().map(|s| s.name.clone()).unwrap_or_default())
            .replace("{reference}", &doc.reference.clone().unwrap_or_default())
    };
    // Format: first line "Subject: …", a blank line, then the body. "#" lines are comments.
    let clean: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    let clean = clean.join("\n");
    let (subject, body) = match clean.trim_start().split_once('\n') {
        Some((first, rest)) if first.to_lowercase().starts_with("subject:") => {
            (first[8..].trim().to_string(), rest.trim().to_string())
        }
        _ => (String::new(), clean.trim().to_string()),
    };
    Ok((
        ReminderText {
            invoice: doc.id.clone(),
            level,
            suggested_level: suggested,
            language: lang,
            to: doc.buyer.email.clone(),
            subject: fill(&subject),
            body: fill(&body),
            days_overdue: days,
            outstanding: doc.totals.due.clone(),
            currency: doc.currency.clone(),
            reminders_sent: sent.len(),
        },
        w,
    ))
}

/// Records that a reminder was sent (by the agent or by you).
pub fn log(
    conn: &mut Connection,
    what: &str,
    level: u8,
    via: Option<&str>,
    date: Option<&str>,
    note: Option<&str>,
    actor: Actor,
) -> Result<i64> {
    let id = invoices::resolve(conn, what)?;
    let r = invoices::record(conn, id)?;
    if r.status == "draft" {
        return Err(Error::conflict(
            "not_issued",
            "Drafts are not sent, so there is nothing to remind.",
        ));
    }
    if !(1..=3).contains(&level) {
        return Err(Error::invalid("bad_level", "The reminder level is 1, 2 or 3.").field("level"));
    }
    let date = match date {
        Some(d) => check_date(d, "date")?,
        None => crate::today(),
    };
    let ident = invoices::ident(r.id, r.number.as_deref());
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO reminders (invoice_id, level, date, via, note, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, level, date, via, note, crate::db::now_utc()],
    )?;
    audit::record(
        &tx,
        actor,
        "reminder.log",
        "invoice",
        Some(id),
        &format!(
            "Reminder level {level} sent for {ident}{}",
            via.map(|v| format!(" by {v}")).unwrap_or_default()
        ),
        Some(&json!({ "level": level, "date": date, "via": via, "note": note })),
    )?;
    tx.commit()?;
    Ok(id)
}

/// A client in figures (client screen and `factum client show`): what they owe, what was
/// invoiced this year and how long they take to pay. In one currency; others are not mixed in.
#[derive(Debug, Clone, Serialize)]
pub struct ClientSummary {
    pub currency: String,
    pub outstanding: String,
    pub overdue: String,
    pub year: String,
    /// Invoiced (base + VAT − withholding, minus corrections) dated this year.
    pub invoiced_year: String,
    pub invoices_year: usize,
    /// Average days between the invoice and its last payment, for paid ones. `None` if none yet.
    pub average_days_to_pay: Option<i64>,
}

pub fn client_summary(conn: &Connection, client: &str, currency: &str, today: &str) -> Result<ClientSummary> {
    let page = crate::invoices::list(
        conn,
        &crate::invoices::ListQuery {
            client: Some(client.to_string()),
            limit: 100_000,
            ..Default::default()
        },
        today,
    )?;
    let year = &today[..4];
    let (mut outstanding, mut overdue, mut invoiced, mut count) = (0i64, 0i64, 0i64, 0usize);
    for r in page.items.iter().filter(|r| r.currency == currency) {
        if r.status == crate::invoices::Status::Draft || r.status == crate::invoices::Status::Void {
            continue;
        }
        outstanding += r.outstanding_cents.max(0);
        if r.status == crate::invoices::Status::Overdue {
            overdue += r.outstanding_cents.max(0);
        }
        if r.issue_date.as_deref().is_some_and(|d| d.starts_with(year)) {
            invoiced += r.payable_cents;
            if r.kind == "invoice" {
                count += 1;
            }
        }
    }
    // Only fully paid ones: a partial payment doesn't tell when they pay.
    let days: Vec<i64> = page
        .items
        .iter()
        .filter(|r| r.currency == currency && r.kind == "invoice" && r.status == crate::invoices::Status::Paid)
        .filter_map(|r| days_between(r.issue_date.as_deref()?, r.paid_at.as_deref()?))
        .collect();
    let average = (!days.is_empty()).then(|| (days.iter().sum::<i64>() as f64 / days.len() as f64).round() as i64);
    Ok(ClientSummary {
        currency: currency.to_string(),
        outstanding: money::to_decimal(outstanding),
        overdue: money::to_decimal(overdue),
        year: year.to_string(),
        invoiced_year: money::to_decimal(invoiced),
        invoices_year: count,
        average_days_to_pay: average,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminder_texts_in_eight_languages_and_english_otherwise() {
        for l in ["en", "es", "de", "fr", "it", "pt", "nl", "pl"] {
            for n in 1..=3 {
                let (text, used, _) = base_text(n, l);
                assert_eq!(used, l);
                let subject = text.lines().find(|x| !x.starts_with('#')).unwrap_or_default();
                assert!(
                    subject.starts_with("Subject: ") && subject.contains("{number}"),
                    "{l} {n}: {subject}"
                );
                for p in ["{number}", "{amount}", "{iban}", "{seller}"] {
                    assert!(text.contains(p), "reminder-{n}.{l} lacks {p}");
                }
            }
        }
        assert_eq!(base_text(2, "sv").1, "en");
    }

    #[test]
    fn buckets_and_levels() {
        assert_eq!(Bucket::of(-3), Bucket::NotDue);
        assert_eq!(Bucket::of(0), Bucket::NotDue);
        assert_eq!(Bucket::of(1), Bucket::Days30);
        assert_eq!(Bucket::of(31), Bucket::Days60);
        assert_eq!(Bucket::of(74), Bucket::Over60);
        let r = Reminders { levels: [1, 15, 45] };
        assert_eq!(
            (
                r.level_for(0),
                r.level_for(1),
                r.level_for(14),
                r.level_for(15),
                r.level_for(45)
            ),
            (0, 1, 1, 2, 3)
        );
    }

    #[test]
    fn every_text_has_a_subject() {
        for (name, text) in TEXTS {
            assert!(
                text.lines()
                    .find(|l| !l.starts_with('#'))
                    .unwrap()
                    .starts_with("Subject:"),
                "{name}"
            );
        }
    }
}
