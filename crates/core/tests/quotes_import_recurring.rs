//! Quotes, import, recurring invoices, hours and year closing, on the demo data.

use factum_core::config::Config;
use factum_core::drafts::{self, DraftInput, LineInput};
use factum_core::invoices::{self, ListQuery, Status};
use factum_core::{Actor, Db, demo, import, issuing, quotes, recurring, time_entries, year};

const A: Actor = Actor::Agent;
const TODAY: &str = "2026-11-12";

fn demo_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo/factum.db");
    demo::create(&path).unwrap();
    let db = Db::open_existing(&path, Actor::Human).unwrap();
    (dir, db)
}

fn cfg() -> Config {
    Config::from_sources(None, "x").unwrap().config
}

fn doc(db: &Db, what: &str) -> invoices::InvoiceDoc {
    invoices::build(&db.conn, invoices::resolve(&db.conn, what).unwrap(), TODAY)
        .unwrap()
        .0
}

#[test]
fn quotes_on_the_sample_data() {
    let (_d, mut db) = demo_db();
    let q = invoices::list(
        &db.conn,
        &ListQuery {
            kind: Some("quote".into()),
            ..Default::default()
        },
        TODAY,
    )
    .unwrap();
    let st: Vec<(String, Status)> = q.items.iter().map(|r| (r.id.clone(), r.status)).collect();
    for (n, s) in [
        ("P-2026-011", Status::Sent),
        ("P-2026-010", Status::Accepted),
        ("P-2026-009", Status::Expired),
        ("P-2026-008", Status::Converted),
        ("P-2026-007", Status::Rejected),
    ] {
        assert!(st.contains(&(n.to_string(), s)), "{n} should be {s:?}: {st:?}");
    }
    // Invoices are not mixed with quotes.
    let all = invoices::list(&db.conn, &ListQuery::default(), TODAY).unwrap();
    assert!(all.items.iter().all(|r| r.kind != "quote"));
    // A new one: its series, its validity.
    let line = LineInput {
        name: Some("Migration plan".into()),
        quantity: Some("60".into()),
        unit_price: Some("110".into()),
        ..Default::default()
    };
    let (id, _) = drafts::create_kind(
        &mut db.conn,
        &DraftInput {
            client: Some("fjord".into()),
            lines: vec![line],
            ..Default::default()
        },
        "quote",
        A,
    )
    .unwrap();
    issuing::issue(&mut db.conn, &format!("D-{id}"), &cfg(), A).unwrap();
    let p = invoices::build(&db.conn, id, "2026-11-24").unwrap().0;
    assert_eq!(p.number.as_deref(), Some("P-2026-012"));
    assert_eq!(p.kind, "quote");
    // Convert: a 1:1 invoice draft, and the quote is marked converted.
    let inv = quotes::convert(&mut db.conn, "P-2026-012", A).unwrap();
    let draft = invoices::build(&db.conn, inv, TODAY).unwrap().0;
    assert_eq!(
        (draft.kind.as_str(), draft.status, draft.totals.gross.as_str()),
        ("invoice", Status::Draft, "6600.00")
    );
    assert_eq!(doc(&db, "P-2026-012").status, Status::Converted);
    assert_eq!(
        doc(&db, "P-2026-012").converted_to.as_deref(),
        Some(format!("D-{inv}").as_str())
    );
    assert_eq!(
        quotes::convert(&mut db.conn, "P-2026-012", A).unwrap_err().code,
        "already_converted"
    );
    assert_eq!(
        quotes::convert(&mut db.conn, "P-2026-007", A).unwrap_err().code,
        "quote_rejected"
    );
    quotes::answer(&mut db.conn, "P-2026-011", true, A).unwrap();
    assert_eq!(doc(&db, "P-2026-011").status, Status::Accepted);
    // A quote cannot be paid or corrected.
    let e = factum_core::payments::add(&mut db.conn, "P-2026-011", &Default::default(), A).unwrap_err();
    assert_eq!(e.code, "payment_on_quote");
    assert_eq!(
        issuing::correct(&mut db.conn, "P-2026-011", None, A).unwrap_err().code,
        "correct_quote"
    );
    // Nor does it count in the quarter.
    let r = factum_core::period::report(&db.conn, "2026-Q4", TODAY).unwrap();
    assert_eq!(r.sales.total_base, "20126.41");
}

#[test]
fn hours_on_the_sample_data() {
    let (_d, mut db) = demo_db();
    let unbilled = time_entries::list(
        &db.conn,
        &time_entries::Filter {
            client: Some("fjord".into()),
            unbilled: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(unbilled.len(), 6);
    let (id, _) = time_entries::invoice(&mut db.conn, "fjord", "2026-10", "project", A).unwrap();
    let d = invoices::build(&db.conn, id, TODAY).unwrap().0;
    assert_eq!(d.lines.len(), 1);
    assert_eq!(
        (
            d.lines[0].quantity.as_str(),
            d.lines[0].unit_price.as_str(),
            d.totals.net.as_str()
        ),
        ("14.5", "110.00", "1595.00")
    );
    assert_eq!(d.lines[0].name, "Payments API · 2026-10");
    // They are not billed twice.
    assert_eq!(
        time_entries::invoice(&mut db.conn, "fjord", "2026-10", "project", A)
            .unwrap_err()
            .code,
        "no_unbilled_time"
    );
    // Deleting the draft puts them back to "unbilled".
    drafts::delete(&mut db.conn, &format!("D-{id}"), A).unwrap();
    let again = time_entries::list(
        &db.conn,
        &time_entries::Filter {
            client: Some("fjord".into()),
            unbilled: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(again.len(), 6);
    // By week.
    let (id, _) = time_entries::invoice(&mut db.conn, "fjord", "2026-10", "week", A).unwrap();
    assert_eq!(
        invoices::build(&db.conn, id, TODAY).unwrap().0.lines.len(),
        2,
        "weeks 43 and 44"
    );
}

#[test]
fn recurring_makes_drafts_only() {
    let (_d, mut db) = demo_db();
    let r = recurring::add(&mut db.conn, "2026-045", "month", Some("2026-10-01"), A).unwrap();
    let before = invoices::list(&db.conn, &ListQuery::default(), TODAY).unwrap().total;
    let made = recurring::run(&mut db.conn, A).unwrap();
    assert!(!made.is_empty());
    let after = invoices::list(&db.conn, &ListQuery::default(), TODAY).unwrap();
    assert_eq!(after.total, before + made.len());
    for (_, d) in &made {
        assert_eq!(doc(&db, d).status, Status::Draft, "recurring only prepares drafts");
    }
    let first = doc(&db, &made[0].1);
    assert_eq!(first.period.unwrap().start, "2026-10-01");
    assert_eq!(first.buyer.slug.as_deref(), Some("casaverde"));
    let list = recurring::list(&db.conn, None).unwrap();
    assert!(list[0].next_date > factum_core::today());
    assert!(
        recurring::run(&mut db.conn, A).unwrap().is_empty(),
        "what was already made is not repeated"
    );
    recurring::remove(&mut db.conn, &format!("R-{r}"), A).unwrap();
}

#[test]
fn import_continues_the_numbering() {
    let (_d, mut db) = demo_db();
    let rows: Vec<import::ImportInvoice> = serde_json::from_str(
        r#"[
        {"number": "2027-012", "issue_date": "2027-01-31", "client": {"name": "Acme Labs SL", "vat_id": "ESB99999990", "country": "ES",
         "address": "C/ Falsa 1", "city": "Bilbao"}, "lines": [{"name": "Consultoría", "unit_price": "1000", "vat_rate": "21"}],
         "paid": "1210", "paid_date": "2027-02-15"},
        {"number": "2027-013", "issue_date": "2027-02-28", "client": {"name": "Acme Labs SL", "country": "ES"},
         "lines": [{"name": "Consultoría", "unit_price": "1000", "vat_rate": "21"}]},
        {"number": "2027-014", "issue_date": "2027-03-31", "client": "nordlicht", "lines": [{"name": "Dev", "quantity": "10", "unit_price": "85"}]}
    ]"#,
    )
    .unwrap();
    let (r, _) = import::invoices(&mut db.conn, &db.path.clone(), &rows, &cfg(), A).unwrap();
    assert_eq!(r.invoices.len(), 3);
    assert_eq!(
        r.new_clients,
        vec!["acme-labs".to_string()],
        "the second Acme is the same client"
    );
    let d = doc(&db, "2027-012");
    assert!(d.imported);
    assert_eq!((d.status, d.totals.gross.as_str()), (Status::Paid, "1210.00"));
    assert_eq!(doc(&db, "2027-014").treatment, "eu-b2b-services");
    // The next one of the year: 015.
    let s = &cfg().series["invoice"];
    assert_eq!(
        issuing::peek_number(&db.conn, "invoice", s, "2027-04-01").unwrap(),
        "2027-015"
    );
    // Repeating: a clear error, and nothing half-done.
    let e = import::invoices(&mut db.conn, &db.path.clone(), &rows[..1], &cfg(), A).unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.starts_with("Row 1")),
        ("number_taken", true)
    );
}

#[test]
fn closing_the_year_checks_and_backs_up() {
    let (_d, mut db) = demo_db();
    let dry = year::close(&mut db, 2026, &cfg(), true, A).unwrap();
    assert!(dry.backup.is_none());
    assert_eq!(dry.drafts, 1);
    assert!(
        dry.next_year_numbers
            .iter()
            .any(|(s, n)| s == "invoice" && n == "2027-001")
    );
    let real = year::close(&mut db, 2026, &cfg(), false, A).unwrap();
    assert!(std::path::Path::new(&real.backup.unwrap()).exists());
}
