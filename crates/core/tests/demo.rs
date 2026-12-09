//! The demo database gives stable, known figures (today = 2026-11-12).

use factum_core::invoices::{self, ListQuery, Status};
use factum_core::{Actor, Db, demo};

const TODAY: &str = "2026-11-12";

fn demo_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo/factum.db");
    let s = demo::create(&path).unwrap();
    assert_eq!((s.clients, s.invoices), (7, 12));
    let db = Db::open_existing(&path, Actor::Human).unwrap();
    (dir, db)
}

#[test]
fn list_on_the_demo_data() {
    let (_d, db) = demo_db();
    let page = invoices::list(&db.conn, &ListQuery::default(), TODAY).unwrap();
    assert_eq!(page.total, 12);
    assert_eq!(page.items[0].id, "D-52", "drafts come first");
    assert_eq!(page.items[1].id, "2026-047");
    let get = |id: &str| page.items.iter().find(|r| r.id == id).unwrap().clone();
    // Partial payment: 3,600 − 1,200.
    let r = get("2026-047");
    assert_eq!(
        (r.total.as_str(), r.paid.as_str(), r.outstanding.as_str()),
        ("3600.00", "1200.00", "2400.00")
    );
    assert_eq!(r.status, Status::Sent);
    // Domestic with 21 % VAT.
    assert_eq!(get("2026-045").total, "1210.00");
    // 41.2 h × €100.
    assert_eq!(get("2026-043").total, "4120.00");
    assert_eq!(get("2026-031").status, Status::Overdue);
    assert_eq!(get("2026-036").status, Status::Overdue, "partially paid and overdue");
    assert_eq!(get("2026-039").status, Status::Paid);
    assert_eq!(get("2026-042").currency, "GBP");
    assert_eq!(invoices::relative_label(&get("2026-044"), TODAY), "9 days overdue");
    assert_eq!(invoices::relative_label(&get("2026-043"), TODAY), "due in 2 days");
    assert_eq!(invoices::relative_label(&get("2026-039"), TODAY), "paid 8 Nov");
    let r = invoices::relative(&get("2026-039"), TODAY);
    assert_eq!((r.one, r.date.as_deref()), ("paid %1", Some("2026-11-08")));
}

#[test]
fn filters_and_pages() {
    let (_d, db) = demo_db();
    let q = |status, client: Option<&str>, search: Option<&str>| ListQuery {
        status,
        client: client.map(Into::into),
        search: search.map(Into::into),
        ..Default::default()
    };
    let overdue = invoices::list(&db.conn, &q(Some(Status::Overdue), None, None), TODAY).unwrap();
    let ids: Vec<_> = overdue.items.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["2026-044", "2026-036", "2026-031"]);
    assert_eq!(
        invoices::list(&db.conn, &q(None, Some("fjord"), None), TODAY)
            .unwrap()
            .total,
        2
    );
    assert_eq!(
        invoices::list(&db.conn, &q(None, None, Some("Wartung")), TODAY)
            .unwrap()
            .total,
        2
    );
    let page = invoices::list(
        &db.conn,
        &ListQuery {
            limit: 5,
            offset: 10,
            ..Default::default()
        },
        TODAY,
    )
    .unwrap();
    assert_eq!((page.returned, page.next), (2, None));
    let page = invoices::list(
        &db.conn,
        &ListQuery {
            limit: 5,
            ..Default::default()
        },
        TODAY,
    )
    .unwrap();
    assert_eq!(page.next.as_deref(), Some("--offset 5"));
}

#[test]
fn show_and_resolve() {
    let (_d, db) = demo_db();
    let id = invoices::resolve(&db.conn, "2026-040").unwrap();
    let doc = invoices::show(&db.conn, id, TODAY).unwrap();
    assert_eq!(doc.schema, "factum.invoice/1");
    assert_eq!(doc.buyer.name, "Nordlicht GmbH");
    assert_eq!(doc.lines.len(), 2);
    assert_eq!(doc.lines[0].net, "2550.00");
    assert_eq!(doc.totals.gross, "3030.00");
    assert_eq!(doc.tax_breakdown[0].category, "AE");
    assert_eq!(doc.status, Status::Paid);
    assert_eq!(doc.seller.unwrap().name, "Mi Estudio SL");
    assert_eq!(invoices::resolve(&db.conn, "d-52").unwrap(), 52);
    let e = invoices::resolve(&db.conn, "04").unwrap_err();
    assert_eq!(e.code, "invoice_not_found");
    assert_eq!(e.exit_code(), 3);
    assert!(e.candidates.len() >= 5 - 1);
}

#[test]
fn demo_leaves_a_trace_and_refuses_other_paths() {
    let (_d, db) = demo_db();
    let log = factum_core::audit::list(
        &db.conn,
        &factum_core::audit::Filter {
            limit: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(log.iter().any(|e| e.action == "demo.create"), "{log:?}");
    assert!(log.iter().any(|e| e.action == "database.migrate"), "{log:?}");
    let e = demo::create(std::path::Path::new("/tmp/real/factum.db")).unwrap_err();
    assert_eq!(e.code, "not_a_demo_path");
}

#[test]
fn who_owes_me_on_the_sample_data() {
    use factum_core::config::Reminders;
    use factum_core::receivables::{self, AgingQuery, Bucket};
    let (_d, db) = demo_db();
    let levels = Reminders { levels: [1, 15, 45] };
    let a = receivables::aging(&db.conn, &AgingQuery::default(), &levels, TODAY).unwrap();
    let eur = a.totals.iter().find(|t| t.currency == "EUR").unwrap();
    assert_eq!(
        (eur.outstanding.as_str(), eur.overdue.as_str()),
        ("15400.00", "5820.00")
    );
    assert_eq!(
        (
            eur.buckets.d30.as_str(),
            eur.buckets.d60.as_str(),
            eur.buckets.over60.as_str()
        ),
        ("2420.00", "1000.00", "2400.00")
    );
    assert!(
        a.totals.iter().all(|t| t.currency != "GBP"),
        "the pound invoice is paid"
    );
    // The most overdue on top: Bravo, 74 days, with 2 reminders.
    let first = &a.invoices[0];
    assert_eq!(
        (first.id.as_str(), first.days_overdue, first.bucket),
        ("2026-031", 74, Bucket::Over60)
    );
    assert_eq!(
        (first.reminders_sent, first.last_reminder_level, first.suggested_level),
        (2, Some(2), 3)
    );
    // Bravo also has 047, partially paid and not yet due.
    let bravo = a.clients.iter().find(|c| c.slug == "bravo").unwrap();
    assert_eq!((bravo.outstanding.as_str(), bravo.invoices), ("4800.00", 2));
    let overdue = receivables::aging(
        &db.conn,
        &AgingQuery {
            overdue_only: true,
            ..Default::default()
        },
        &levels,
        TODAY,
    )
    .unwrap();
    assert_eq!(overdue.invoices.len(), 3);
}

#[test]
fn payments_full_partial_duplicate_and_removed() {
    use factum_core::payments::{self, PaymentInput};
    let (_d, mut db) = demo_db();
    let status = |db: &Db, id: &str| {
        let i = invoices::resolve(&db.conn, id).unwrap();
        invoices::build(&db.conn, i, TODAY).unwrap().0
    };
    // No amount: the outstanding balance. 2026-044 becomes paid.
    let (_, _, w) = payments::add(
        &mut db.conn,
        "2026-044",
        &PaymentInput {
            reference: Some("FJORD 0444".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    assert!(w.is_empty());
    assert_eq!(status(&db, "2026-044").status, Status::Paid);
    // The same reference again: not recorded twice.
    let e = payments::add(
        &mut db.conn,
        "2026-044",
        &PaymentInput {
            amount: Some("1".into()),
            reference: Some("FJORD 0444".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.exit_code()), ("duplicate_payment", 4));
    let e = payments::add(
        &mut db.conn,
        "2026-044",
        &PaymentInput {
            reference: Some("FJORD 0444".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap_err();
    assert_eq!(
        e.code, "duplicate_payment",
        "repeating the command says it was already recorded"
    );
    // Already paid and no amount: nothing to collect.
    assert_eq!(
        payments::add(&mut db.conn, "2026-044", &PaymentInput::default(), Actor::Agent)
            .unwrap_err()
            .code,
        "already_paid"
    );
    // Partial: still overdue and the outstanding balance goes down.
    payments::add(
        &mut db.conn,
        "2026-031",
        &PaymentInput {
            amount: Some("400".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    let d = status(&db, "2026-031");
    assert_eq!((d.status, d.totals.due.as_str()), (Status::Overdue, "2000.00"));
    // Overpayment: recorded with a warning.
    let (pid, _, w) = payments::add(
        &mut db.conn,
        "2026-043",
        &PaymentInput {
            amount: Some("5000".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    assert_eq!(w[0].code, "overpaid");
    // Removing it leaves a trace.
    payments::remove(&mut db.conn, &format!("P-{pid}"), Actor::Human).unwrap();
    assert_eq!(status(&db, "2026-043").totals.paid, "0.00");
    let list = payments::list(
        &db.conn,
        &payments::Filter {
            invoice: Some("2026-031".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        payments::add(&mut db.conn, "D-52", &PaymentInput::default(), Actor::Agent)
            .unwrap_err()
            .code,
        "not_issued"
    );
}

#[test]
fn reminder_texts_are_filled_in_the_clients_language() {
    use factum_core::config::Reminders;
    use factum_core::receivables;
    let (_d, mut db) = demo_db();
    let levels = Reminders { levels: [1, 15, 45] };
    // Casa Verde, in Spanish: 2026-045 is not due yet → warning, level 1.
    let (t, w) = receivables::template(&db.conn, "2026-045", None, &levels, TODAY).unwrap();
    assert_eq!((t.level, t.language.as_str()), (1, "es"));
    assert!(w.iter().any(|w| w.code == "not_overdue"));
    assert!(t.body.contains("1.210,00\u{a0}€"), "{}", t.body);
    assert!(t.body.contains("ES91 2100 0418 4502 0005 1332"));
    assert_eq!(t.subject, "Recordatorio: factura 2026-045");
    // Bravo, in Portuguese: level 3 for the 74 days, no language warning.
    let (t, w) = receivables::template(&db.conn, "2026-031", None, &levels, TODAY).unwrap();
    assert_eq!((t.level, t.language.as_str(), t.days_overdue), (3, "pt", 74));
    assert!(!w.iter().any(|w| w.code == "reminder_language"));
    assert!(t.subject.contains("74"), "{}", t.subject);
    assert!(
        t.body.contains("2\u{202f}400,00\u{a0}€") || t.body.contains("2 400,00"),
        "{}",
        t.body
    );
    // Logging it counts for next time.
    receivables::log(&mut db.conn, "2026-031", 3, Some("email"), None, None, Actor::Agent).unwrap();
    let (t, _) = receivables::template(&db.conn, "2026-031", Some(1), &levels, TODAY).unwrap();
    assert_eq!((t.level, t.reminders_sent), (1, 3));
    assert_eq!(
        receivables::template(&db.conn, "2026-039", None, &levels, TODAY)
            .unwrap_err()
            .code,
        "already_paid"
    );
}

#[test]
fn quarter_on_the_sample_data() {
    use factum_core::period;
    let (_d, db) = demo_db();
    let r = period::report(&db.conn, "2026-Q4", TODAY).unwrap();
    let t = |k: &str| r.sales.by_treatment.get(k).unwrap().clone();
    assert_eq!(
        (t("domestic").base.as_str(), t("domestic").tax.as_str()),
        ("2000.00", "420.00")
    );
    assert_eq!(t("eu-b2b-services").base, "17000.00");
    assert_eq!(t("outside-scope").base, "1126.41", "980 GBP × 1.1494 from the ECB");
    assert_eq!(
        (r.purchases.domestic.base.as_str(), r.purchases.domestic.tax.as_str()),
        ("972.90", "197.30")
    );
    assert_eq!(
        (
            r.purchases.reverse_charge.base.as_str(),
            r.purchases.reverse_charge.tax.as_str()
        ),
        ("222.98", "46.82")
    );
    assert_eq!(
        (r.purchases.withholding_base.as_str(), r.purchases.withholding.as_str()),
        ("400.00", "60.00")
    );
    assert_eq!(
        (r.vat.output.as_str(), r.vat.input.as_str(), r.vat.result.as_str()),
        ("466.82", "244.12", "222.70")
    );
    assert_eq!(r.purchases.without_attachment, 2);
    assert!(r.ecsl_matches_sales);
    let nordlicht = r.ecsl.iter().find(|e| e.slug == "nordlicht").unwrap();
    assert_eq!(
        (nordlicht.amount.as_str(), nordlicht.kind.as_str()),
        ("3030.00", "services")
    );
    assert_eq!(r.ecsl.len(), 5);
}

#[test]
fn expenses_from_a_receipt() {
    use factum_core::expenses::{self, ExpenseInput};
    let (dir, mut db) = demo_db();
    let receipt = dir.path().join("rechenwerk-nov.pdf");
    std::fs::write(&receipt, b"invented receipt").unwrap();
    // German supplier with a VAT ID: reverse charge suggested; the total is the base.
    let (id, w) = expenses::add(
        &mut db.conn,
        &db.path,
        &ExpenseInput {
            supplier: Some("Rechenwerk Hosting GmbH".into()),
            vat_id: Some("DE999999901".into()),
            total: Some("38.90".into()),
            date: Some("2026-11-20".into()),
            attach: Some(receipt.display().to_string()),
            category: Some("hosting".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    assert!(w.is_empty(), "{w:?}");
    let e = expenses::show(&db.conn, &format!("E-{id}")).unwrap();
    assert!(e.reverse_charge);
    assert_eq!(
        (e.country.as_str(), e.base.as_str(), e.tax.as_str(), e.payable.as_str()),
        ("DE", "38.90", "8.17", "38.90")
    );
    assert!(expenses::attachments_dir(&db.path).join(e.attachment.unwrap()).exists());
    // Domestic receipt of €129.99 including VAT: factum works out base and VAT.
    let (id, _) = expenses::add(
        &mut db.conn,
        &db.path,
        &ExpenseInput {
            supplier: Some("Electrónica Arganzuela SL".into()),
            total: Some("129.99".into()),
            ..Default::default()
        },
        Actor::Human,
    )
    .unwrap();
    let e = expenses::show(&db.conn, &format!("E-{id}")).unwrap();
    assert_eq!(
        (e.base.as_str(), e.tax.as_str(), e.reverse_charge),
        ("107.43", "22.56", false)
    );
    // The same receipt again: possible-duplicate warning.
    let (_, w) = expenses::add(
        &mut db.conn,
        &db.path,
        &ExpenseInput {
            supplier: Some("Other".into()),
            total: Some("1".into()),
            attach: Some(receipt.display().to_string()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    assert!(w.iter().any(|w| w.code == "possible_duplicate"));
    // A professional with IRPF withholding: what you pay goes down.
    let (id, _) = expenses::add(
        &mut db.conn,
        &db.path,
        &ExpenseInput {
            supplier: Some("Laura Ejemplo Ruiz".into()),
            base: Some("400".into()),
            withholding: Some("15".into()),
            ..Default::default()
        },
        Actor::Agent,
    )
    .unwrap();
    assert_eq!(expenses::show(&db.conn, &format!("E-{id}")).unwrap().payable, "424.00");
}
