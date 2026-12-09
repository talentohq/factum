//! The real PDF, on invoices issued by the core: it compiles, is stored, is never touched
//! again and carries everything Article 226 (EU VAT Directive) requires.

use factum_core::config::Config;
use factum_core::drafts::{self, DraftInput, LineInput};
use factum_core::parties::{self, ClientPatch, IssuerPatch};
use factum_core::{Actor, Db, invoices, issuing};

const A: Actor = Actor::Agent;

fn setup() -> (tempfile::TempDir, Db, Config) {
    // A fixed "today", so numbers and dates are the same whenever the tests run.
    // SAFETY: every test sets the same value.
    unsafe { std::env::set_var("FACTUM_TODAY", "2026-11-12") };
    let dir = tempfile::tempdir().unwrap();
    let mut db = Db::open(&dir.path().join("data/factum.db"), Actor::System).unwrap();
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
            bic: Some("CAIXESBBXXX".into()),
            registration: Some("Reg. Merc. Madrid, T. 41.203".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    for (name, cc, vat) in [
        ("Nordlicht GmbH", "DE", Some("DE298451773")),
        ("Halden Ltd", "GB", None),
    ] {
        parties::add_client(
            &mut db.conn,
            &ClientPatch {
                name: Some(name.into()),
                country: Some(cc.into()),
                vat_id: vat.map(Into::into),
                address: Some("Street 1".into()),
                city: Some("City".into()),
                ..Default::default()
            },
            "EUR",
            A,
        )
        .unwrap();
    }
    let cfg = Config::from_sources(None, "x").unwrap().config;
    (dir, db, cfg)
}

fn issue(db: &mut Db, cfg: &Config, client: &str, extra: DraftInput) -> i64 {
    let line = LineInput {
        name: Some("Work".into()),
        quantity: Some("30".into()),
        unit_price: Some("85".into()),
        ..Default::default()
    };
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some(client.into()),
            lines: vec![line],
            ..extra
        },
        A,
    )
    .unwrap();
    issuing::issue(&mut db.conn, &format!("D-{id}"), cfg, A).unwrap();
    id
}

const ALWAYS: &[&str] = &[
    "issue_date",
    "number",
    "seller.name",
    "seller.address",
    "seller.vat_id",
    "buyer.name",
    "buyer.address",
    "lines.description",
    "lines.quantity",
    "lines.unit_price",
    "tax_breakdown",
    "totals.due",
];

#[test]
fn reverse_charge_invoice_prints_every_required_field() {
    let (_d, mut db, cfg) = setup();
    let id = issue(
        &mut db,
        &cfg,
        "nordlicht",
        DraftInput {
            period: Some("2026-10".into()),
            ..Default::default()
        },
    );
    let doc = invoices::show(&db.conn, id, "2026-11-12").unwrap();
    let fields = factum_pdf::printed_fields(&doc).unwrap();
    for f in ALWAYS
        .iter()
        .chain(&["buyer.vat_id", "mentions", "supply_date", "payment.iban"])
    {
        assert!(fields.iter().any(|x| x == f), "missing {f} (Art. 226) in {fields:?}");
    }
    let data = factum_pdf::data(&doc).unwrap();
    assert_eq!(data["language"], "de");
    assert_eq!(data["totals"]["due_fmt"], "2.550,00");
    assert!(
        data["payment"]["qr"]["payload"]
            .as_str()
            .unwrap()
            .ends_with("EUR2550.00\n\n\n2026-001")
    );
}

#[test]
fn credit_note_and_foreign_currency() {
    let (_d, mut db, cfg) = setup();
    let id = issue(&mut db, &cfg, "nordlicht", DraftInput::default());
    let (cn, _) = issuing::correct(&mut db.conn, &format!("D-{id}"), Some("Wrong"), A).unwrap();
    issuing::issue(&mut db.conn, &format!("D-{cn}"), &cfg, A).unwrap();
    let doc = invoices::show(&db.conn, cn, "2026-11-12").unwrap();
    assert!(
        factum_pdf::printed_fields(&doc)
            .unwrap()
            .iter()
            .any(|f| f == "preceding"),
        "a credit note says what it corrects"
    );
    let data = factum_pdf::data(&doc).unwrap();
    assert!(data["payment"]["qr"].is_null(), "a credit note has no payment QR");
    assert_eq!(data["preceding"][0]["reason"], "Wrong");

    let usd = issue(
        &mut db,
        &cfg,
        "halden",
        DraftInput {
            currency: Some("USD".into()),
            fx: Some("0.8562".into()),
            fx_source: Some("ECB".into()),
            ..Default::default()
        },
    );
    let doc = invoices::show(&db.conn, usd, "2026-11-12").unwrap();
    let fields = factum_pdf::printed_fields(&doc).unwrap();
    assert!(
        fields.iter().any(|f| f == "tax_in_tax_currency"),
        "Art. 230: VAT amounts also in EUR"
    );
    let data = factum_pdf::data(&doc).unwrap();
    assert_eq!(data["format"]["money"], "${}");
    assert_eq!(data["totals"]["gross_in_tax_currency_fmt"], "€2,183.31");
    assert!(data["payment"]["qr"].is_null(), "no SEPA QR outside the euro");
}

#[test]
fn stored_once_and_never_rewritten() {
    let (_d, mut db, cfg) = setup();
    let id = issue(&mut db, &cfg, "nordlicht", DraftInput::default());
    let (path, created) = factum_pdf::issued_pdf(&db.conn, &db.path, id).unwrap();
    assert!(created);
    assert!(path.ends_with("pdf/2026/2026-001.pdf"), "{}", path.display());
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // The issuer changes: the stored PDF is not touched.
    parties::set_issuer(
        &mut db.conn,
        &IssuerPatch {
            name: Some("Otro Nombre SL".into()),
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let (again, created) = factum_pdf::issued_pdf(&db.conn, &db.path, id).unwrap();
    assert!(!created);
    assert_eq!(std::fs::read(&again).unwrap(), bytes);
    // Reopening (nobody has seen it) removes it; issuing again makes a new one.
    issuing::reopen(&mut db.conn, &format!("D-{id}"), &cfg, A).unwrap();
    assert!(!path.exists());
    assert_eq!(
        factum_pdf::issued_pdf(&db.conn, &db.path, id).unwrap_err().code,
        "not_issued"
    );
}

#[test]
fn drafts_render_without_a_payment_qr() {
    let (_d, mut db, _) = setup();
    let line = LineInput {
        name: Some("Work".into()),
        unit_price: Some("100".into()),
        ..Default::default()
    };
    let (id, _) = drafts::create(
        &mut db.conn,
        &DraftInput {
            client: Some("nordlicht".into()),
            lines: vec![line],
            ..Default::default()
        },
        A,
    )
    .unwrap();
    let doc = invoices::show(&db.conn, id, "2026-11-12").unwrap();
    assert!(factum_pdf::render(&doc).unwrap().starts_with(b"%PDF"));
    let data = factum_pdf::data(&doc).unwrap();
    assert_eq!(data["status"], "draft");
    assert!(data["payment"]["qr"].is_null());
}
