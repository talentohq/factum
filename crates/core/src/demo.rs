//! `factum demo`: a sample database with invented data, in its own folder
//! (`~/.local/share/factum/demo/`). It never touches the real database. Tests, screenshots and
//! demos all share this same invented world (Mi Estudio SL, Atelier Brume…), so they match.

use crate::audit::{self, Actor};
use crate::db::{Db, now_utc};
use crate::error::{Error, Result};
use crate::money;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SEED: &str = include_str!("../demo/demo.json");

#[derive(Deserialize)]
struct Seed {
    today: String,
    issuer: SeedIssuer,
    clients: Vec<SeedClient>,
    invoices: Vec<SeedInvoice>,
    #[serde(default)]
    expenses: Vec<SeedExpense>,
    #[serde(default)]
    quotes: Vec<SeedQuote>,
    #[serde(default)]
    time: Vec<SeedTime>,
}

#[derive(Deserialize)]
struct SeedQuote {
    id: i64,
    number: String,
    client: String,
    issue_date: String,
    valid_until: String,
    currency: String,
    state: String,
    lines: Vec<SeedLine>,
}

#[derive(Deserialize)]
struct SeedTime {
    date: String,
    hours: String,
    client: String,
    project: String,
    note: String,
    rate: String,
    invoice: Option<i64>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct SeedExpense {
    id: i64,
    date: String,
    supplier: String,
    vat_id: Option<String>,
    country: String,
    category: String,
    base: String,
    rate: String,
    reverse_charge: bool,
    withholding: Option<String>,
    attachment: Option<String>,
}

#[derive(Deserialize)]
struct SeedIssuer {
    name: String,
    vat_id: String,
    address: String,
    postcode: String,
    city: String,
    country: String,
    email: String,
    iban: String,
}

#[derive(Deserialize)]
struct SeedClient {
    slug: String,
    name: String,
    vat_id: String,
    country: String,
    address: String,
    postcode: String,
    city: String,
    email: String,
    language: String,
    currency: String,
    payment_days: i64,
}

#[derive(Deserialize)]
struct SeedInvoice {
    id: i64,
    status: String,
    number: Option<String>,
    client: String,
    issue_date: Option<String>,
    due_date: Option<String>,
    currency: String,
    #[serde(default)]
    reference: Option<String>,
    sent_at: Option<String>,
    lines: Vec<SeedLine>,
    payments: Vec<SeedPayment>,
    #[serde(default)]
    reminders: Vec<SeedReminder>,
    #[serde(default)]
    exchange_rate: Option<String>,
    #[serde(default)]
    rate_date: Option<String>,
    #[serde(default)]
    rate_source: Option<String>,
}

#[derive(Deserialize)]
struct SeedReminder {
    level: i64,
    date: String,
}

#[derive(Deserialize)]
struct SeedLine {
    name: String,
    quantity: String,
    unit_price: String,
    vat_category: String,
    vat_rate: String,
}

#[derive(Deserialize)]
struct SeedPayment {
    date: String,
    amount: String,
    reference: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub database: String,
    pub clients: usize,
    pub invoices: usize,
    /// The "today" the data was designed around: with `FACTUM_TODAY` set to this value, it
    /// looks the same as in the screenshots.
    pub reference_today: String,
}

/// `--demo` on a computer that has no sample data yet: it is made first, so a single
/// `factum --demo` is enough to look around. Returns whether it was made.
pub fn ensure(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    create(path).map(|_| true)
}

/// Deletes the sample database (if any) and creates it again.
pub fn create(path: &Path) -> Result<Summary> {
    if !crate::paths::is_demo(path) {
        return Err(Error::invalid(
            "not_a_demo_path",
            format!("{} is not a demo database path.", path.display()),
        )
        .hint("The demo always lives in a folder called `demo`."));
    }
    for suffix in ["", "-wal", "-shm"] {
        let p = format!("{}{suffix}", path.display());
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let seed: Seed = serde_json::from_str(SEED).expect("demo.json is valid");
    let mut db = Db::open(path, Actor::System)?;
    let now = now_utc();
    let tx = db.conn.transaction()?;
    let i = &seed.issuer;
    tx.execute(
        "INSERT INTO issuer (id, name, vat_id, address, postcode, city, country, email, iban) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![i.name, i.vat_id, i.address, i.postcode, i.city, i.country, i.email, i.iban],
    )?;
    for c in &seed.clients {
        tx.execute(
            "INSERT INTO clients (slug, name, vat_id, country, address, postcode, city, email, language, currency, payment_days, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![c.slug, c.name, c.vat_id, c.country, c.address, c.postcode, c.city, c.email, c.language, c.currency, c.payment_days, now],
        )?;
    }
    for inv in &seed.invoices {
        let client_id: i64 = tx.query_row("SELECT id FROM clients WHERE slug = ?1", [&inv.client], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO invoices (id, status, number, client_id, issue_date, due_date, currency, reference, sent_at,
                                   exchange_rate, rate_date, rate_source, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                inv.id,
                inv.status,
                inv.number,
                client_id,
                inv.issue_date,
                inv.due_date,
                inv.currency,
                inv.reference,
                inv.sent_at,
                inv.exchange_rate,
                inv.rate_date,
                inv.rate_source,
                now
            ],
        )?;
        for (n, l) in inv.lines.iter().enumerate() {
            let price = money::parse_cents(&l.unit_price).expect("valid price in demo.json");
            tx.execute(
                "INSERT INTO invoice_lines (invoice_id, position, name, quantity, unit_price, vat_category, vat_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    inv.id,
                    n as i64 + 1,
                    l.name,
                    l.quantity,
                    price,
                    l.vat_category,
                    l.vat_rate
                ],
            )?;
        }
        for p in &inv.payments {
            let amount = money::parse_cents(&p.amount).expect("valid amount in demo.json");
            tx.execute(
                "INSERT INTO payments (invoice_id, date, amount, reference, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![inv.id, p.date, amount, p.reference, now],
            )?;
        }
        for r in &inv.reminders {
            tx.execute(
                "INSERT INTO reminders (invoice_id, level, date, via, created_at) VALUES (?1, ?2, ?3, 'email', ?4)",
                params![inv.id, r.level, r.date, now],
            )?;
        }
    }
    // Numbering continues where the sample data leaves off (2026-047 → 2026-048).
    tx.execute(
        "INSERT INTO series_counters (series, period, last) VALUES ('invoice', '2026', 47)",
        [],
    )?;
    // Sample quotes (P-2026-007 to 011).
    for q in &seed.quotes {
        let client_id: i64 = tx.query_row("SELECT id FROM clients WHERE slug = ?1", [&q.client], |r| r.get(0))?;
        let state = match q.state.as_str() {
            "accepted" | "rejected" | "converted" => Some(q.state.as_str()),
            _ => None,
        };
        tx.execute(
            "INSERT INTO invoices (id, kind, status, series, number, client_id, issue_date, due_date, currency, sent_at,
                                   quote_state, created_at, updated_at)
             VALUES (?1, 'quote', 'issued', 'quote', ?2, ?3, ?4, ?5, ?6, ?4, ?7, ?8, ?8)",
            params![q.id, q.number, client_id, q.issue_date, q.valid_until, q.currency, state, now],
        )?;
        for (n, l) in q.lines.iter().enumerate() {
            let price = money::parse_cents(&l.unit_price).expect("valid price in demo.json");
            tx.execute(
                "INSERT INTO invoice_lines (invoice_id, position, name, quantity, unit_price, vat_category, vat_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    q.id,
                    n as i64 + 1,
                    l.name,
                    l.quantity,
                    price,
                    l.vat_category,
                    l.vat_rate
                ],
            )?;
        }
    }
    if !seed.quotes.is_empty() {
        tx.execute(
            "INSERT INTO series_counters (series, period, last) VALUES ('quote', '2026', 11)",
            [],
        )?;
    }
    // Sample time entries: Fjord's from 18 to 31 October, unbilled.
    for t in &seed.time {
        let client_id: i64 = tx.query_row("SELECT id FROM clients WHERE slug = ?1", [&t.client], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO time_entries (date, hours, client_id, project, note, rate, invoice_id, source, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                t.date,
                t.hours,
                client_id,
                t.project,
                t.note,
                money::parse_cents(&t.rate).expect("valid rate in demo.json"),
                t.invoice,
                t.source,
                now
            ],
        )?;
    }
    // Q4 sample expenses. The receipts are invented files with their names.
    for e in &seed.expenses {
        let attachment = match &e.attachment {
            Some(name) => {
                let text = format!("Invented receipt (factum demo): {name} · {} · {}\n", e.supplier, e.date);
                Some(crate::expenses::store_bytes(path, text.as_bytes(), name)?)
            }
            None => None,
        };
        let base = money::parse_cents(&e.base).expect("valid base in demo.json");
        let rate = money::parse_scaled(&e.rate, 2).expect("valid tax rate in demo.json");
        tx.execute(
            "INSERT INTO expenses (id, supplier, supplier_vat_id, supplier_country, date, currency, category, reverse_charge,
                                   withholding_rate, attachment, attachment_name, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'EUR', ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![
                e.id,
                e.supplier,
                e.vat_id,
                e.country,
                e.date,
                e.category,
                e.reverse_charge,
                e.withholding,
                attachment.as_ref().map(|a| a.0.clone()),
                attachment.as_ref().map(|a| a.1.clone()),
                now
            ],
        )?;
        tx.execute(
            "INSERT INTO expense_taxes (expense_id, rate, base, tax) VALUES (?1, ?2, ?3, ?4)",
            params![e.id, e.rate, base, money::percent(base, rate)],
        )?;
    }
    let summary = Summary {
        database: path.display().to_string(),
        clients: seed.clients.len(),
        invoices: seed.invoices.len(),
        reference_today: seed.today.clone(),
    };
    audit::record(
        &tx,
        Actor::System,
        "demo.create",
        "database",
        None,
        &format!(
            "Sample data created: {} clients and {} invoices (invented)",
            summary.clients, summary.invoices
        ),
        None,
    )?;
    history(&tx)?;
    tx.commit()?;
    Ok(summary)
}

/// An invented history: what you and your agent did over the past weeks, and a proposal waiting
/// for your yes. The proposal code is just an example: on confirming it, factum shows the real
/// preview again.
fn history(tx: &rusqlite::Connection) -> Result<()> {
    let inv = |number: &str| -> Result<i64> {
        Ok(tx.query_row("SELECT id FROM invoices WHERE number = ?1", [number], |r| r.get(0))?)
    };
    let pay = |invoice: i64| -> Result<i64> {
        Ok(
            tx.query_row("SELECT max(id) FROM payments WHERE invoice_id = ?1", [invoice], |r| {
                r.get(0)
            })?,
        )
    };
    let (i31, i39, i47) = (inv("2026-031")?, inv("2026-039")?, inv("2026-047")?);
    /// (when, who, action, entity, which one, summary, detail)
    type Row<'a> = (
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        Option<i64>,
        String,
        Option<serde_json::Value>,
    );
    let rows: Vec<Row> = vec![
        (
            "2026-10-10T08:12:00Z",
            "agent",
            "reminder.log",
            "invoice",
            Some(i31),
            "Level 2 reminder sent for 2026-031 by email".into(),
            None,
        ),
        (
            "2026-11-05T10:02:00Z",
            "human",
            "invoice.issue",
            "invoice",
            Some(i47),
            "2026-047 issued: Bravo Software Lda, 3600.00 EUR".into(),
            None,
        ),
        (
            "2026-11-05T10:04:00Z",
            "agent",
            "invoice.mark_sent",
            "invoice",
            Some(i47),
            "2026-047 marked as sent (email to ap@bravosoftware.example)".into(),
            None,
        ),
        (
            "2026-11-08T09:30:00Z",
            "agent",
            "payment.add",
            "invoice",
            Some(i39),
            format!(
                "Payment P-{} of 1210.00 EUR recorded on 2026-039 (from the bank statement)",
                pay(i39)?
            ),
            Some(serde_json::json!({ "payment": format!("P-{}", pay(i39)?) })),
        ),
        (
            "2026-11-10T09:15:00Z",
            "agent",
            "payment.add",
            "invoice",
            Some(i47),
            format!(
                "Payment P-{} of 1200.00 EUR recorded on 2026-047 (from the bank statement)",
                pay(i47)?
            ),
            Some(serde_json::json!({ "payment": format!("P-{}", pay(i47)?) })),
        ),
        (
            "2026-11-11T18:40:00Z",
            "agent",
            "expense.add",
            "expense",
            Some(69),
            "Expense E-69: Rechenwerk Hosting GmbH, 38.90 EUR (reverse charge), receipt from the email".into(),
            None,
        ),
        (
            "2026-11-12T09:41:00Z",
            "agent",
            "invoice.create",
            "invoice",
            Some(52),
            "Draft D-52 for Nordlicht GmbH: 32 h of October, like 2026-040".into(),
            None,
        ),
    ];
    for (at, actor, action, entity, id, summary, detail) in rows {
        tx.execute(
            "INSERT INTO audit (at, actor, action, entity, entity_id, summary, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![at, actor, action, entity, id, summary, detail.map(|d| d.to_string())],
        )?;
    }
    tx.execute(
        "INSERT INTO proposals (code, command, summary, preview, actor, created_at)
         VALUES ('demo-issue-d52', '[\"invoice\",\"issue\",\"D-52\"]',
                 'factum invoice issue → 2026-048 · Nordlicht GmbH · 3200.00 EUR', '{}', 'agent', '2026-11-12T09:42:00Z')",
        [],
    )?;
    Ok(())
}

/// A sample invoice with your details, to see how your clients will see it before you have any
/// (first run, `factum issuer preview`). It is made in a copy of the database that is deleted
/// afterwards: nothing changes in yours.
pub fn issuer_sample(real: &Path) -> Result<crate::invoices::InvoiceDoc> {
    use crate::drafts::{DraftInput, LineInput};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("factum-sample-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let scratch = dir.join("factum.db");
    let run = || -> Result<crate::invoices::InvoiceDoc> {
        if real.exists() {
            let db = Db::open_existing(real, Actor::System)?;
            db.conn.execute("VACUUM INTO ?1", [scratch.to_string_lossy()])?;
        }
        let mut db = Db::open(&scratch, Actor::System)?;
        let issuer = crate::parties::require_issuer(&db.conn)?;
        // The example in your language: the invoice you are about to make looks like this.
        let lang = issuer
            .language
            .clone()
            .or_else(|| crate::config::Config::load().ok().map(|l| l.config.language()))
            .unwrap_or_else(|| "en".into());
        let [who, street, work, fee] = match lang.as_str() {
            "es" => [
                "Cliente de ejemplo",
                "Calle Ejemplo 1",
                "Consultoría",
                "Mantenimiento (cuota mensual)",
            ],
            "de" => [
                "Beispielkunde GmbH",
                "Beispielstraße 1",
                "Beratung",
                "Wartung (Monatspauschale)",
            ],
            "fr" => [
                "Client exemple",
                "1 rue de l'Exemple",
                "Conseil",
                "Maintenance (forfait mensuel)",
            ],
            "it" => [
                "Cliente di esempio",
                "Via Esempio 1",
                "Consulenza",
                "Manutenzione (canone mensile)",
            ],
            "pt" => [
                "Cliente de exemplo",
                "Rua Exemplo 1",
                "Consultoria",
                "Manutenção (mensalidade)",
            ],
            "nl" => [
                "Voorbeeldklant BV",
                "Voorbeeldstraat 1",
                "Advies",
                "Onderhoud (maandbedrag)",
            ],
            "pl" => [
                "Przykładowy Klient",
                "ul. Przykładowa 1",
                "Doradztwo",
                "Utrzymanie (abonament miesięczny)",
            ],
            _ => [
                "Example Client",
                "1 Example Street",
                "Consulting",
                "Maintenance (monthly fee)",
            ],
        };
        // With a withholding (Spain: IRPF) the example client is a business of your country, so the
        // invoice shows it: it only applies to domestic invoices to businesses.
        let business = issuer.withholding.is_some();
        let (client, _) = crate::parties::add_client(
            &mut db.conn,
            &crate::parties::ClientPatch {
                slug: Some("factum-sample-client".into()),
                name: Some(
                    if business && lang == "es" {
                        "Empresa de ejemplo SL"
                    } else {
                        who
                    }
                    .into(),
                ),
                vat_id: business.then(|| format!("{}B12345678", issuer.country)),
                country: Some(issuer.country.clone()),
                address: Some(street.into()),
                city: issuer.city.clone(),
                postcode: issuer.postcode.clone(),
                language: Some(lang.clone()),
                ..Default::default()
            },
            "EUR",
            Actor::System,
        )?;
        let line = |name: &str, q: &str, unit: &str, p: &str| LineInput {
            name: Some(name.into()),
            quantity: Some(q.into()),
            unit: Some(unit.into()),
            unit_price: Some(p.into()),
            ..Default::default()
        };
        let (id, _) = crate::drafts::create(
            &mut db.conn,
            &DraftInput {
                client: Some(client.slug),
                lines: vec![line(work, "10", "HUR", "85"), line(fee, "1", "MON", "480")],
                ..Default::default()
            },
            Actor::System,
        )?;
        // Issued (in the copy), so it looks as they will see it: numbered and without "draft".
        let id = match crate::config::Config::load() {
            Ok(l) => crate::issuing::issue(&mut db.conn, &format!("D-{id}"), &l.config, Actor::System)
                .map(|(i, _)| i)
                .unwrap_or(id),
            Err(_) => id,
        };
        Ok(crate::invoices::build(&db.conn, id, &crate::today())?.0)
    };
    let r = run();
    let _ = std::fs::remove_dir_all(&dir);
    r
}
