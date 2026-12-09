//! Invoicing end to end in the core: a Spanish issuer, clients from several countries,
//! drafts and totals.

use factum_core::drafts::{self, DraftInput, LineInput};
use factum_core::invoices::{self, Status};
use factum_core::parties::{self, ClientPatch, IssuerPatch, ItemPatch};
use factum_core::{Actor, Db};

const A: Actor = Actor::Agent;

fn setup() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Db::open(&dir.path().join("f.db"), Actor::System).unwrap();
    parties::set_issuer(
        &mut db.conn,
        &IssuerPatch {
            name: Some("Mi Estudio SL".into()),
            country: Some("ES".into()),
            vat_id: Some("ESB12345678".into()),
            address: Some("Calle del Pez 27".into()),
            postcode: Some("28004".into()),
            city: Some("Madrid".into()),
            iban: Some("ES9121000418450200051332".into()),
            withholding: Some("IRPF:pro".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let client = |name: &str, cc: &str, vat: Option<&str>, lang: Option<&str>| ClientPatch {
        name: Some(name.into()),
        country: Some(cc.into()),
        vat_id: vat.map(Into::into),
        language: lang.map(Into::into),
        address: Some("Street 1".into()),
        city: Some("City".into()),
        ..Default::default()
    };
    parties::add_client(
        &mut db.conn,
        &client("Nordlicht GmbH", "DE", Some("DE298451773"), Some("de")),
        "EUR",
        A,
    )
    .unwrap();
    parties::add_client(
        &mut db.conn,
        &client("Casa Verde SL", "ES", Some("ESB46213587"), None),
        "EUR",
        A,
    )
    .unwrap();
    parties::add_client(
        &mut db.conn,
        &client("Halden & Co Ltd", "GB", None, Some("en")),
        "EUR",
        A,
    )
    .unwrap();
    parties::add_item(
        &mut db.conn,
        &ItemPatch {
            name: Some("Frontend-Entwicklung".into()),
            unit_price: Some("85".into()),
            unit: Some("HUR".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    (dir, db)
}

fn line(name: &str, q: &str, price: &str) -> LineInput {
    LineInput {
        name: Some(name.into()),
        quantity: Some(q.into()),
        unit_price: Some(price.into()),
        ..Default::default()
    }
}

#[test]
fn eu_client_gets_reverse_charge_in_its_language() {
    let (_d, mut db) = setup();
    let (id, w) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("nordlicht".into()),
            period: Some("2026-10".into()),
            lines: vec![
                LineInput {
                    item: Some("frontend-entwicklung".into()),
                    quantity: Some("30".into()),
                    ..Default::default()
                },
                line("Wartung (Pauschale)", "1", "480"),
            ],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(doc.status, Status::Draft);
    assert_eq!(doc.treatment, "eu-b2b-services");
    assert_eq!(doc.language, "de");
    assert_eq!(doc.lines[0].vat.category, "AE");
    assert_eq!(doc.lines[0].unit_price, "85.00", "catalog price");
    assert_eq!(doc.lines[0].unit.as_deref(), Some("HUR"));
    assert_eq!((doc.totals.net.as_str(), doc.totals.tax.as_str()), ("3030.00", "0.00"));
    assert!(doc.withholding.is_none(), "withholding is only for domestic B2B");
    assert_eq!(doc.mentions[0].text, "Steuerschuldnerschaft des Leistungsempfängers");
    assert_eq!(doc.period.as_ref().unwrap().end, "2026-10-31");
    assert!(doc.mentions[0].reviewed, "all 8 languages are reviewed");
    assert!(!w.iter().any(|w| w.code == "mention_unreviewed"));
}

#[test]
fn domestic_business_client_gets_vat_and_irpf() {
    let (_d, mut db) = setup();
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("casa-verde".into()),
            lines: vec![line("Mantenimiento web", "1", "1000")],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(doc.lines[0].vat.rate, "21");
    assert_eq!(doc.lines[0].vat.rate_key.as_deref(), Some("general"));
    let t = &doc.totals;
    assert_eq!(
        (t.net.as_str(), t.tax.as_str(), t.gross.as_str()),
        ("1000.00", "210.00", "1210.00")
    );
    let wh = doc.withholding.unwrap();
    assert_eq!(
        (wh.code.as_str(), wh.rate.as_str(), wh.amount.as_str()),
        ("IRPF:pro", "15", "150.00")
    );
    assert_eq!(
        t.payable, "1060.00",
        "IRPF is subtracted from what is paid, not from the total"
    );
    assert!(doc.mentions.is_empty());

    // Remove the withholding and use a lower rate.
    drafts::edit(
        &mut db.conn,
        &doc.id,
        &DraftInput {
            withholding: Some(String::new()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    drafts::add_line(
        &mut db.conn,
        &doc.id,
        &LineInput {
            rate: Some("reduced".into()),
            ..line("Libro", "2", "20")
        },
        A,
    )
    .unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert!(doc.withholding.is_none());
    assert_eq!(doc.tax_breakdown.len(), 2);
    assert_eq!(doc.totals.tax, "214.00");
    drafts::remove_line(&mut db.conn, &doc.id, 1, A).unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(
        (doc.lines.len(), doc.lines[0].id.as_str(), doc.lines[0].name.as_str()),
        (1, "1", "Libro")
    );
}

#[test]
fn outside_eu_and_foreign_currency() {
    let (_d, mut db) = setup();
    let (id, w) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("halden".into()),
            currency: Some("usd".into()),
            lines: vec![line("Design sprint", "1", "4000")],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    assert!(w.iter().any(|w| w.code == "missing_exchange_rate"));
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(
        (doc.treatment.as_str(), doc.lines[0].vat.category.as_str()),
        ("outside-scope", "O")
    );
    assert_eq!(doc.currency, "USD");
    assert_eq!(doc.tax_currency.as_deref(), Some("EUR"));
    assert_eq!(
        doc.mentions[0].text,
        "Not subject to VAT: place of supply outside the EU"
    );
    let (_, w) = drafts::edit(
        &mut db.conn,
        &doc.id,
        &DraftInput {
            fx: Some("0.8562".into()),
            fx_date: Some("2026-11-11".into()),
            fx_source: Some("ECB".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    assert!(!w.iter().any(|w| w.code == "missing_exchange_rate"));
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(doc.exchange_rate.unwrap().source.as_deref(), Some("ECB"));
    assert_eq!(doc.totals.tax_in_tax_currency.as_deref(), Some("0.00"));
}

#[test]
fn treatment_can_be_forced_and_lines_follow() {
    let (_d, mut db) = setup();
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("nordlicht".into()),
            lines: vec![line("Work", "1", "100")],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    drafts::edit(
        &mut db.conn,
        &format!("D-{id}"),
        &DraftInput {
            treatment: Some("domestic".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(
        (doc.lines[0].vat.category.as_str(), doc.lines[0].vat.rate.as_str()),
        ("S", "21")
    );
    drafts::edit(
        &mut db.conn,
        &doc.id,
        &DraftInput {
            treatment: Some("auto".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let doc = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
    assert_eq!(doc.lines[0].vat.category, "AE");
}

#[test]
fn duplicate_moves_the_period_and_delete_leaves_a_trace() {
    let (_d, mut db) = setup();
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("casa-verde".into()),
            period: Some("2026-10".into()),
            reference: Some("PO-7".into()),
            lines: vec![line("Mantenimiento web · octubre", "1", "1000")],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let (copy, _) = drafts::duplicate(&mut db.conn, &format!("D-{id}"), None, A).unwrap();
    let doc = invoices::build(&db.conn, copy, "2026-11-12").unwrap().0;
    let p = doc.period.unwrap();
    assert_eq!((p.start.as_str(), p.end.as_str()), ("2026-11-01", "2026-11-30"));
    assert_eq!(doc.reference.as_deref(), Some("PO-7"));
    assert_eq!(doc.totals.payable, "1060.00");
    let (copy2, _) = drafts::duplicate(&mut db.conn, &format!("D-{id}"), Some("2027-02"), A).unwrap();
    assert_eq!(
        invoices::build(&db.conn, copy2, "2026-11-12")
            .unwrap()
            .0
            .period
            .unwrap()
            .end,
        "2027-02-28"
    );

    drafts::delete(&mut db.conn, &format!("D-{copy}"), A).unwrap();
    assert!(invoices::resolve(&db.conn, &format!("D-{copy}")).is_err());
    let log = factum_core::audit::list(
        &db.conn,
        &factum_core::audit::Filter {
            limit: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(log[0].action, "invoice.delete");
    assert!(log[0].detail.is_some(), "what was deleted stays in the history");
}

#[test]
fn bad_input_is_explained() {
    let (_d, mut db) = setup();
    let e = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("zz".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap_err();
    assert_eq!(e.code, "client_not_found");
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("casa-verde".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let d = format!("D-{id}");
    for (l, code) in [
        (line("X", "0", "10"), "zero_quantity"),
        (line("X", "1", "ten"), "bad_price"),
        (
            LineInput {
                rate: Some("luxury".into()),
                ..line("X", "1", "1")
            },
            "unknown_rate",
        ),
        (
            LineInput {
                category: Some("Q".into()),
                ..line("X", "1", "1")
            },
            "bad_category",
        ),
        (LineInput::default(), "line_no_name"),
    ] {
        assert_eq!(drafts::add_line(&mut db.conn, &d, &l, A).unwrap_err().code, code);
    }
    let e = drafts::edit(
        &mut db.conn,
        &d,
        &DraftInput {
            issue_date: Some("31/12/2026".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.exit_code()), ("bad_date", 2));
}

mod issue_flow {
    use super::*;
    use factum_core::config::Config;
    use factum_core::issuing;

    fn cfg(extra: &str) -> Config {
        Config::from_sources(Some(&format!("[series.invoice]\nstart = 15\n{extra}")), "test")
            .unwrap()
            .config
    }

    fn new(db: &mut Db, client: &str, lines: Vec<LineInput>, extra: DraftInput) -> String {
        let (id, _) = drafts::create(
            &mut db.conn,
            &DraftInput {
                client: Some(client.into()),
                lines,
                ..extra
            },
            A,
        )
        .unwrap();
        format!("D-{id}")
    }

    fn doc(db: &Db, what: &str) -> invoices::InvoiceDoc {
        invoices::build(&db.conn, invoices::resolve(&db.conn, what).unwrap(), "2026-11-12")
            .unwrap()
            .0
    }

    #[test]
    fn invoicing_end_to_end() {
        let (_d, mut db) = setup();
        let cfg = cfg("");
        // German client: reverse charge, mention in German, number 2026-015.
        let d = new(
            &mut db,
            "nordlicht",
            vec![LineInput {
                item: Some("frontend-entwicklung".into()),
                quantity: Some("30".into()),
                ..Default::default()
            }],
            DraftInput {
                period: Some("2026-10".into()),
                issue_date: Some("2026-11-02".into()),
                ..Default::default()
            },
        );
        let (id, w) = issuing::issue(&mut db.conn, &d, &cfg, A).unwrap();
        assert!(
            !w.iter().any(|w| w.code == "mention_unreviewed"),
            "German is already reviewed"
        );
        let f15 = invoices::build(&db.conn, id, "2026-11-12").unwrap().0;
        assert_eq!(f15.number.as_deref(), Some("2026-015"));
        assert_eq!(
            (f15.status, f15.due_date.as_deref()),
            (Status::Issued, Some("2026-12-02"))
        );
        assert_eq!(f15.mentions[0].text, "Steuerschuldnerschaft des Leistungsempfängers");
        assert_eq!(
            invoices::resolve(&db.conn, &d).unwrap(),
            id,
            "D-n still leads to the same invoice"
        );

        // What was issued does not change even if your details do.
        parties::set_issuer(
            &mut db.conn,
            &IssuerPatch {
                address: Some("Otra calle 1".into()),
                ..Default::default()
            },
            A,
        )
        .unwrap();
        assert_eq!(doc(&db, "2026-015").seller.unwrap().address.lines, ["Calle del Pez 27"]);
        assert!(
            drafts::edit(&mut db.conn, "2026-015", &DraftInput::default(), A)
                .unwrap_err()
                .code
                == "not_a_draft"
        );

        // Same as last month → 2026-016, November period.
        let (copy, _) = drafts::duplicate(&mut db.conn, "2026-015", None, A).unwrap();
        issuing::issue(&mut db.conn, &format!("D-{copy}"), &cfg, A).unwrap();
        let f16 = doc(&db, "2026-016");
        assert_eq!(f16.period.unwrap().start, "2026-11-01");
        assert_eq!(f16.totals.gross, f15.totals.gross);

        // Domestic with 21 % VAT and 15 % IRPF.
        let d = new(
            &mut db,
            "casa-verde",
            vec![line("Mantenimiento web", "1", "1000")],
            DraftInput::default(),
        );
        issuing::issue(&mut db.conn, &d, &cfg, A).unwrap();
        let f17 = doc(&db, "2026-017");
        assert_eq!(
            (f17.totals.gross.as_str(), f17.totals.payable.as_str()),
            ("1210.00", "1060.00")
        );

        // Issuing twice does nothing more.
        let (_, w) = issuing::issue(&mut db.conn, "2026-017", &cfg, A).unwrap();
        assert_eq!(w[0].code, "already_issued");

        // Reopening one nobody has seen: it keeps its number and does not use up another.
        issuing::reopen(&mut db.conn, "2026-017", &cfg, A).unwrap();
        assert_eq!(doc(&db, "2026-017").status, Status::Draft);
        drafts::add_line(&mut db.conn, "2026-017", &line("Hosting", "1", "100"), A).unwrap();
        assert_eq!(
            drafts::delete(&mut db.conn, "2026-017", A).unwrap_err().code,
            "has_number"
        );
        issuing::issue(&mut db.conn, "2026-017", &cfg, A).unwrap();
        assert_eq!(doc(&db, "2026-017").totals.net, "1100.00");
        let d = new(
            &mut db,
            "casa-verde",
            vec![line("Otra", "1", "10")],
            DraftInput::default(),
        );
        issuing::issue(&mut db.conn, &d, &cfg, A).unwrap();
        assert!(
            invoices::resolve(&db.conn, "2026-018").is_ok(),
            "no gaps: the next one is 018"
        );

        // Sent → can no longer be reopened: it is corrected with a credit note in its own series.
        issuing::mark_sent(&mut db.conn, "2026-015", None, false, A).unwrap();
        assert_eq!(
            issuing::reopen(&mut db.conn, "2026-015", &cfg, A).unwrap_err().code,
            "already_sent"
        );
        let (cn, _) = issuing::correct(&mut db.conn, "2026-015", Some("Wrong hours"), A).unwrap();
        let draft_cn = invoices::build(&db.conn, cn, "2026-11-12").unwrap().0;
        assert_eq!(
            (draft_cn.kind.as_str(), draft_cn.type_code.as_str()),
            ("credit_note", "381")
        );
        assert_eq!(draft_cn.totals.gross, "-2550.00");
        assert_eq!(draft_cn.corrects.unwrap().id, "2026-015");
        issuing::issue(&mut db.conn, &format!("D-{cn}"), &cfg, A).unwrap();
        assert_eq!(doc(&db, "R2026-001").correction_reason.as_deref(), Some("Wrong hours"));
        let original = doc(&db, "2026-015");
        assert_eq!((original.status, original.totals.due.as_str()), (Status::Void, "0.00"));
        assert_eq!(original.totals.credited, "-2550.00");

        // In dollars, with the ECB rate frozen on issue.
        let d = new(
            &mut db,
            "halden",
            vec![line("Design sprint", "1", "4000")],
            DraftInput {
                currency: Some("USD".into()),
                fx: Some("0.8562".into()),
                fx_date: Some("2026-11-11".into()),
                fx_source: Some("ECB".into()),
                ..Default::default()
            },
        );
        issuing::issue(&mut db.conn, &d, &cfg, A).unwrap();
        let usd = doc(&db, "2026-019");
        assert_eq!(
            (usd.currency.as_str(), usd.tax_currency.as_deref()),
            ("USD", Some("EUR"))
        );
        assert_eq!(usd.exchange_rate.unwrap().rate, "0.8562");

        // Everything in the history.
        let log = factum_core::audit::list(
            &db.conn,
            &factum_core::audit::Filter {
                limit: 100,
                ..Default::default()
            },
        )
        .unwrap();
        for a in [
            "invoice.issue",
            "invoice.reopen",
            "invoice.correct",
            "invoice.mark_sent",
        ] {
            assert!(log.iter().any(|e| e.action == a), "missing {a}");
        }
    }

    #[test]
    fn what_blocks_and_what_only_warns() {
        let (_d, mut db) = setup();
        let cfg = cfg("");
        parties::add_client(
            &mut db.conn,
            &ClientPatch {
                name: Some("Sin Señas SL".into()),
                country: Some("FR".into()),
                ..Default::default()
            },
            "EUR",
            A,
        )
        .unwrap();
        let d = new(
            &mut db,
            "senas",
            vec![],
            DraftInput {
                treatment: Some("eu-b2b-services".into()),
                ..Default::default()
            },
        );
        let e = issuing::issue(&mut db.conn, &d, &cfg, A).unwrap_err();
        assert_eq!((e.code.as_str(), e.exit_code()), ("cannot_issue", 2));
        for part in ["address", "VAT number", "no lines"] {
            assert!(e.message.contains(part), "{}: missing «{part}»", e.message);
        }
        assert_eq!(doc(&db, &d).status, Status::Draft, "no number was used up");
        // Yearly reset without the year in the number: a warning, not a block.
        let cfg2 = cfg_with("[series.invoice]\npattern = \"F-{n:04}\"\n");
        let d = new(&mut db, "casa-verde", vec![line("X", "1", "10")], DraftInput::default());
        let (_, w) = issuing::issue(&mut db.conn, &d, &cfg2, A).unwrap();
        assert!(w.iter().any(|w| w.code == "yearly_reset_without_year"));
        assert!(invoices::resolve(&db.conn, "F-0001").is_ok());
        // With reopen = false, it cannot be reopened.
        let off = cfg_with("[invoice]\nreopen = false\n");
        assert_eq!(
            issuing::reopen(&mut db.conn, "F-0001", &off, A).unwrap_err().code,
            "reopen_disabled"
        );
    }

    fn cfg_with(user: &str) -> Config {
        Config::from_sources(Some(user), "test").unwrap().config
    }
}

#[test]
fn french_issuer_adds_b2b_terms_to_businesses_only() {
    let (_d, mut db) = setup();
    parties::set_issuer(
        &mut db.conn,
        &IssuerPatch {
            country: Some("FR".into()),
            vat_id: Some("FR53812345670".into()),
            withholding: Some(String::new()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let client = |name: &str, vat: Option<&str>| ClientPatch {
        name: Some(name.into()),
        country: Some("FR".into()),
        vat_id: vat.map(Into::into),
        language: Some("fr".into()),
        ..Default::default()
    };
    parties::add_client(
        &mut db.conn,
        &client("Atelier Brume SARL", Some("FR27512345678")),
        "EUR",
        A,
    )
    .unwrap();
    parties::add_client(&mut db.conn, &client("Claire Dupont", None), "EUR", A).unwrap();
    let doc_for = |db: &mut Db, slug: &str| {
        let (id, _) = drafts::create(
            &mut db.conn,
            &DraftInput {
                client: Some(slug.into()),
                lines: vec![line("Conseil", "1", "500")],
                ..Default::default()
            },
            A,
        )
        .unwrap();
        invoices::build(&db.conn, id, "2026-11-12").unwrap().0
    };
    let b2b = doc_for(&mut db, "atelier-brume");
    assert_eq!(b2b.mentions.len(), 1);
    assert_eq!(b2b.mentions[0].key, "b2b-terms");
    assert!(b2b.mentions[0].text.contains("40 €") && b2b.mentions[0].language == "fr");
    // A consumer gets none (and a Spanish issuer never gets it: see the casa-verde test).
    assert!(doc_for(&mut db, "claire-dupont").mentions.is_empty());
}
