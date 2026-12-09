//! Reading invoices. Everything comes from a single function, [`build`], which assembles the full
//! document: the list, the detail view, the window and what gets frozen on issue all show exactly the same.
//!
//! - A **draft** is computed live: VAT rates by the date of supply, the client's tax
//!   treatment, mentions in the document's language.
//! - An **issued** invoice is its frozen copy (`snapshot`); only its status, payments and
//!   credited amount change live. Issued invoices without a copy (imported, sample data) are
//!   computed with the rates stored on their lines.

use crate::calc::{self, LineIn};
use crate::error::{Candidate, Error, Result, Warning};
use crate::money::{self, NumberStyle};
use crate::parties;
use crate::tax::{self, Mentions, Treatment};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub const INVOICE_SCHEMA: &str = "factum.invoice/1";

/// How an invoice is named: its number if it has one, `D-<id>` for a draft without a number.
pub fn ident(id: i64, number: Option<&str>) -> String {
    number.map(str::to_owned).unwrap_or_else(|| format!("D-{id}"))
}

/// Status as a person understands it, derived from what is stored, the payments and the date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    /// Issued and not yet sent.
    Issued,
    Sent,
    Paid,
    Overdue,
    /// Void: fully credited.
    Void,
    /// Quote accepted by the client.
    Accepted,
    /// Quote declined.
    Rejected,
    /// Quote that passed its validity date without an answer.
    Expired,
    /// Quote converted into an invoice.
    Converted,
}

impl Status {
    pub const ALL: [Status; 10] = [
        Status::Draft,
        Status::Issued,
        Status::Sent,
        Status::Paid,
        Status::Overdue,
        Status::Void,
        Status::Accepted,
        Status::Rejected,
        Status::Expired,
        Status::Converted,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Issued => "issued",
            Status::Sent => "sent",
            Status::Paid => "paid",
            Status::Overdue => "overdue",
            Status::Void => "void",
            Status::Accepted => "accepted",
            Status::Rejected => "rejected",
            Status::Expired => "expired",
            Status::Converted => "converted",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|x| x.as_str() == s)
    }
}

/// What is needed to work out the status. Amounts in cents.
pub struct StatusInput<'a> {
    pub lifecycle: &'a str,
    pub credit_note: bool,
    /// What the client has to pay (total − withholding).
    pub payable: i64,
    pub paid: i64,
    /// Amount credited by issued credit notes (negative).
    pub credited: i64,
    pub due_date: Option<&'a str>,
    pub sent: bool,
    pub today: &'a str,
    /// Quote: `None` if it is not a quote; `Some("")` if it has no answer yet.
    pub quote_state: Option<&'a str>,
}

impl StatusInput<'_> {
    pub fn status(&self) -> Status {
        let effective = self.payable + self.credited;
        if let (Some(q), "issued") = (self.quote_state, self.lifecycle) {
            return match q {
                "accepted" => Status::Accepted,
                "rejected" => Status::Rejected,
                "converted" => Status::Converted,
                _ if self.due_date.is_some_and(|d| d < self.today) => Status::Expired,
                _ if self.sent => Status::Sent,
                _ => Status::Issued,
            };
        }
        match self.lifecycle {
            "draft" => Status::Draft,
            "void" => Status::Void,
            _ if self.credit_note => {
                if self.sent {
                    Status::Sent
                } else {
                    Status::Issued
                }
            }
            _ if self.payable > 0 && effective <= 0 => Status::Void,
            _ if effective > 0 && self.paid >= effective => Status::Paid,
            _ if self.due_date.is_some_and(|d| d < self.today) => Status::Overdue,
            _ if self.sent => Status::Sent,
            _ => Status::Issued,
        }
    }

    /// What is still to be paid.
    pub fn due(&self) -> i64 {
        match self.status() {
            Status::Draft | Status::Void => 0,
            _ if self.credit_note || self.quote_state.is_some() => 0,
            _ => (self.payable + self.credited - self.paid).max(0),
        }
    }
}

// ---------- the document (the contract of `factum invoice show --json`) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Address {
    pub lines: Vec<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    pub country: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Party {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub name: String,
    pub vat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_id: Option<String>,
    pub address: Address,
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iban: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    /// Issuer: registration details (company register, SIRET…), for the footer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration: Option<String>,
    /// Issuer: logo and brand color, for the PDF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand_color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vat {
    /// EN 16931 category: S, AE, K, G, O, E…
    pub category: String,
    pub rate: String,
    /// Key of the rate in the country file (`general`, `reduced`…), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub quantity: String,
    pub unit: Option<String>,
    pub unit_price: String,
    pub net: String,
    pub vat: Vat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxRow {
    pub category: String,
    pub rate: String,
    pub base: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Withholding {
    /// `IRPF:pro`
    pub code: String,
    pub rate: String,
    pub base: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mention {
    pub key: String,
    pub text: String,
    pub language: String,
    /// `false` if the text in that language has not yet been reviewed by a native speaker.
    #[serde(default = "yes")]
    pub reviewed: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocTotals {
    pub net: String,
    pub tax: String,
    /// Total including VAT.
    pub gross: String,
    pub withheld: String,
    /// What the client pays: total − withholding.
    pub payable: String,
    pub paid: String,
    /// Amount credited by credit notes (negative).
    pub credited: String,
    /// What is still to be paid.
    pub due: String,
    /// VAT in the issuer's currency, if the invoice is in another one (art. 230).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax_in_tax_currency: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment {
    /// "P-12": to remove it (`factum payment remove P-12`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub date: String,
    pub amount: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Period {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExchangeRate {
    /// Units of `tax_currency` per unit of `currency`.
    pub rate: String,
    pub date: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Corrects {
    pub id: String,
    pub issue_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceDoc {
    pub schema: String,
    pub id: String,
    /// `invoice`, `credit_note` (corrective invoice or credit note) or `quote`.
    pub kind: String,
    /// UNTDID 1001: 380 invoice (also for quotes), 381 credit note.
    pub type_code: String,
    pub status: Status,
    pub series: String,
    pub number: Option<String>,
    pub issue_date: Option<String>,
    pub due_date: Option<String>,
    pub period: Option<Period>,
    /// The date that decides the VAT rates: end of the period, issue date or today.
    pub tax_point: String,
    pub currency: String,
    pub tax_currency: Option<String>,
    pub exchange_rate: Option<ExchangeRate>,
    /// Document language.
    pub language: String,
    pub treatment: String,
    pub reference: Option<String>,
    pub notes: Option<String>,
    pub corrects: Option<Corrects>,
    pub correction_reason: Option<String>,
    pub sent_at: Option<String>,
    pub issued_at: Option<String>,
    pub seller: Option<Party>,
    pub buyer: Party,
    pub lines: Vec<Line>,
    pub tax_breakdown: Vec<TaxRow>,
    pub withholding: Option<Withholding>,
    pub mentions: Vec<Mention>,
    pub totals: DocTotals,
    pub payments: Vec<Payment>,
    /// Converted quote: its invoice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_to: Option<String>,
    /// Brought in from another tool (`factum import`), not issued here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
}

// ---------- reading from the database ----------

pub(crate) struct InvoiceRecord {
    pub id: i64,
    pub kind: String,
    pub status: String,
    pub series: String,
    pub number: Option<String>,
    pub client_id: i64,
    pub treatment: Option<String>,
    pub issue_date: Option<String>,
    pub due_date: Option<String>,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub currency: String,
    pub exchange_rate: Option<String>,
    pub rate_date: Option<String>,
    pub rate_source: Option<String>,
    pub withholding: Option<String>,
    pub language: Option<String>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    pub corrects_id: Option<i64>,
    pub correction_reason: Option<String>,
    pub sent_at: Option<String>,
    pub issued_at: Option<String>,
    pub snapshot: Option<String>,
    pub quote_state: Option<String>,
    pub converted_to: Option<i64>,
    pub imported: bool,
}

pub(crate) fn record(conn: &Connection, id: i64) -> Result<InvoiceRecord> {
    conn.query_row(
        "SELECT id, kind, status, series, number, client_id, treatment, issue_date, due_date, period_start, period_end,
                currency, exchange_rate, rate_date, rate_source, withholding, language, reference, notes, corrects_id,
                correction_reason, sent_at, issued_at, snapshot, quote_state, converted_to, imported
         FROM invoices WHERE id = ?1",
        [id],
        |r| {
            Ok(InvoiceRecord {
                id: r.get(0)?,
                kind: r.get(1)?,
                status: r.get(2)?,
                series: r.get(3)?,
                number: r.get(4)?,
                client_id: r.get(5)?,
                treatment: r.get(6)?,
                issue_date: r.get(7)?,
                due_date: r.get(8)?,
                period_start: r.get(9)?,
                period_end: r.get(10)?,
                currency: r.get(11)?,
                exchange_rate: r.get(12)?,
                rate_date: r.get(13)?,
                rate_source: r.get(14)?,
                withholding: r.get(15)?,
                language: r.get(16)?,
                reference: r.get(17)?,
                notes: r.get(18)?,
                corrects_id: r.get(19)?,
                correction_reason: r.get(20)?,
                sent_at: r.get(21)?,
                issued_at: r.get(22)?,
                snapshot: r.get(23)?,
                quote_state: r.get(24)?,
                converted_to: r.get(25)?,
                imported: r.get(26)?,
            })
        },
    )
    .map_err(Error::from)
}

pub(crate) struct LineRecord {
    pub position: i64,
    pub name: String,
    pub description: Option<String>,
    pub quantity: String,
    pub unit: Option<String>,
    pub unit_price: i64,
    pub category: String,
    pub rate: String,
    pub rate_key: Option<String>,
    pub item_id: Option<i64>,
}

pub(crate) fn line_records(conn: &Connection, id: i64) -> Result<Vec<LineRecord>> {
    let mut stmt = conn.prepare(
        "SELECT position, name, description, quantity, unit, unit_price, vat_category, vat_rate, vat_rate_key, item_id
         FROM invoice_lines WHERE invoice_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(LineRecord {
            position: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            quantity: r.get(3)?,
            unit: r.get(4)?,
            unit_price: r.get(5)?,
            category: r.get(6)?,
            rate: r.get(7)?,
            rate_key: r.get(8)?,
            item_id: r.get(9)?,
        })
    })?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

/// A payment as stored: date, amount in cents, reference, id.
type PaymentRow = (String, i64, Option<String>, i64);

fn payments(conn: &Connection, id: i64) -> Result<Vec<PaymentRow>> {
    let mut stmt =
        conn.prepare("SELECT date, amount, reference, id FROM payments WHERE invoice_id = ?1 ORDER BY date, id")?;
    let rows = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Error::from)
}

fn cents(s: &str) -> i64 {
    money::parse_cents(s).unwrap_or(0)
}

/// The date that decides the rates: end of the period, issue date or today.
pub(crate) fn tax_point(r: &InvoiceRecord, today: &str) -> String {
    r.period_end
        .clone()
        .or_else(|| r.issue_date.clone())
        .unwrap_or_else(|| today.to_string())
}

fn issuer_party(i: &parties::Issuer) -> Party {
    Party {
        slug: None,
        name: i.name.clone(),
        vat_id: i.vat_id.clone(),
        tax_id: i.tax_id.clone(),
        address: Address {
            lines: i.address.clone().into_iter().collect(),
            postcode: i.postcode.clone(),
            city: i.city.clone(),
            country: i.country.clone(),
        },
        email: i.email.clone(),
        iban: i.iban.clone(),
        bic: i.bic.clone(),
        bank: i.bank.clone(),
        registration: i.registration.clone(),
        logo: i.logo.clone(),
        brand_color: i.brand_color.clone(),
    }
}

fn client_party(c: &parties::Client) -> Party {
    Party {
        slug: Some(c.slug.clone()),
        name: c.name.clone(),
        vat_id: c.vat_id.clone(),
        tax_id: None,
        address: Address {
            lines: c.address.clone().into_iter().collect(),
            postcode: c.postcode.clone(),
            city: c.city.clone(),
            country: c.country.clone(),
        },
        email: c.email.clone(),
        iban: None,
        bic: None,
        bank: None,
        registration: None,
        logo: None,
        brand_color: None,
    }
}

/// Document language when neither the invoice nor the client says anything: the client's country's,
/// if it is one of the languages factum ships translated. Otherwise, the issuer's, or English.
fn country_language(country: &str) -> Option<String> {
    let l = match country {
        "ES" => "es",
        "DE" | "AT" => "de",
        "FR" => "fr",
        "IT" => "it",
        "PT" => "pt",
        "NL" => "nl",
        "PL" => "pl",
        "GB" | "IE" => "en",
        _ => return None,
    };
    Some(l.into())
}

/// Computes the document from what is in the database now (drafts, or issued without a copy).
pub(crate) fn compute(conn: &Connection, r: &InvoiceRecord, today: &str) -> Result<(InvoiceDoc, Vec<Warning>)> {
    let mut w = vec![];
    let issuer = parties::issuer(conn)?;
    let client = parties::client_by_id(conn, r.client_id)?.0;
    let issuer_country = match &issuer {
        Some(i) => {
            let (c, cw) = tax::country(&i.country)?;
            w.extend(cw);
            Some(c)
        }
        None => None,
    };
    let treatment = r
        .treatment
        .as_deref()
        .and_then(Treatment::parse)
        .unwrap_or_else(|| Treatment::parse(&client.treatment_in_effect).unwrap_or(Treatment::Domestic));
    let language = r
        .language
        .clone()
        .or_else(|| client.language.clone())
        .or_else(|| country_language(&client.country))
        .or_else(|| issuer.as_ref().and_then(|i| i.language.clone()))
        .unwrap_or_else(|| "en".into());
    let point = tax_point(r, today);
    let draft = r.status == "draft";

    let records = line_records(conn, r.id)?;
    let mut ins = vec![];
    let mut keys = vec![];
    for l in &records {
        let live = draft && calc::category_has_rate(&l.category);
        let rate = match (&issuer_country, &l.rate_key) {
            (Some(c), Some(key)) if live => c.vat_rate(key, &point)?,
            _ if !calc::category_has_rate(&l.category) => "0".into(),
            _ => l.rate.clone(),
        };
        ins.push(LineIn {
            quantity: l.quantity.clone(),
            unit_price: l.unit_price,
            category: l.category.clone(),
            rate,
        });
        keys.push(l.rate_key.clone().filter(|_| calc::category_has_rate(&l.category)));
    }
    let withholding_rate = match (&r.withholding, &issuer_country) {
        (Some(spec), Some(c)) => Some(c.withholding_rate(spec, &point)?),
        _ => None,
    };
    let tax_currency = issuer_country
        .as_ref()
        .map(|c| c.currency.clone())
        .filter(|c| *c != r.currency);
    if tax_currency.is_some() && r.exchange_rate.is_none() {
        w.push(
            Warning::new("missing_exchange_rate", format!("The invoice is in {} but has no exchange rate.", r.currency))
                .hint("Your agent can get the ECB rate: factum invoice edit … --fx 0.8562 --fx-date 2026-11-11 --fx-source ECB"),
        );
    }
    let out = calc::compute(&calc::DocIn {
        lines: ins.clone(),
        withholding_rate: withholding_rate.clone(),
        exchange_rate: r.exchange_rate.clone().filter(|_| tax_currency.is_some()),
    })?;
    w.extend(calc::warnings(&ins));
    if treatment.needs_buyer_vat_id() && client.vat_id.is_none() {
        w.push(
            Warning::new(
                "buyer_vat_missing",
                format!(
                    "{} has no VAT number, and {} needs it.",
                    client.name,
                    treatment.as_str()
                ),
            )
            .hint(format!("factum client edit {} --vat-id …", client.slug)),
        );
    }

    let mut mentions = vec![];
    // The treatment's mention, then `b2b-terms` (to a business: a client with a VAT number),
    // which only countries that require it have (France: late payment penalties and the €40 fee).
    let b2b = client.vat_id.is_some() || matches!(treatment, Treatment::EuB2bServices | Treatment::EuB2bGoods);
    let mention_keys: Vec<&str> = treatment
        .mention()
        .into_iter()
        .chain(b2b.then_some("b2b-terms"))
        .collect();
    if !mention_keys.is_empty() {
        let mentions_data = Mentions::load()?;
        let country = issuer_country
            .clone()
            .unwrap_or_else(|| parties::foreign_or_known(&client.country));
        for key in mention_keys {
            if let Some((text, lang, reviewed)) = mentions_data.text(&country, key, &language) {
                mentions.push(Mention {
                    key: key.into(),
                    text,
                    language: lang,
                    reviewed,
                });
            }
        }
    }

    let lines = records
        .iter()
        .zip(&ins)
        .zip(&out.line_nets)
        .zip(keys)
        .map(|(((l, i), net), key)| Line {
            id: l.position.to_string(),
            name: l.name.clone(),
            description: l.description.clone(),
            quantity: l.quantity.clone(),
            unit: l.unit.clone(),
            unit_price: money::to_decimal(l.unit_price),
            net: money::to_decimal(*net),
            vat: Vat {
                category: i.category.clone(),
                rate: i.rate.clone(),
                rate_key: key,
            },
        })
        .collect();
    let corrects = match r.corrects_id {
        Some(cid) => {
            let o = record(conn, cid)?;
            Some(Corrects {
                id: ident(o.id, o.number.as_deref()),
                issue_date: o.issue_date,
            })
        }
        None => None,
    };
    let credit = r.kind == "credit_note";
    let doc = InvoiceDoc {
        schema: INVOICE_SCHEMA.into(),
        id: ident(r.id, r.number.as_deref()),
        kind: r.kind.clone(),
        type_code: if credit { "381" } else { "380" }.into(),
        status: Status::Draft,
        series: r.series.clone(),
        number: r.number.clone(),
        issue_date: r.issue_date.clone(),
        due_date: r.due_date.clone(),
        period: match (&r.period_start, &r.period_end) {
            (Some(s), Some(e)) => Some(Period {
                start: s.clone(),
                end: e.clone(),
            }),
            _ => None,
        },
        tax_point: point,
        currency: r.currency.clone(),
        tax_currency,
        exchange_rate: r.exchange_rate.as_ref().map(|rate| ExchangeRate {
            rate: rate.clone(),
            date: r.rate_date.clone(),
            source: r.rate_source.clone(),
        }),
        language,
        treatment: treatment.as_str().into(),
        reference: r.reference.clone(),
        notes: r.notes.clone(),
        corrects,
        correction_reason: r.correction_reason.clone(),
        sent_at: r.sent_at.clone(),
        issued_at: r.issued_at.clone(),
        seller: issuer.as_ref().map(issuer_party),
        buyer: client_party(&client),
        lines,
        tax_breakdown: out
            .groups
            .iter()
            .map(|g| TaxRow {
                category: g.category.clone(),
                rate: g.rate.clone(),
                base: money::to_decimal(g.base),
                amount: money::to_decimal(g.amount),
            })
            .collect(),
        withholding: match (&r.withholding, withholding_rate) {
            (Some(code), Some(rate)) => Some(Withholding {
                code: code.clone(),
                rate,
                base: money::to_decimal(out.net),
                amount: money::to_decimal(out.withheld),
            }),
            _ => None,
        },
        mentions,
        totals: DocTotals {
            net: money::to_decimal(out.net),
            tax: money::to_decimal(out.tax),
            gross: money::to_decimal(out.gross),
            withheld: money::to_decimal(out.withheld),
            payable: money::to_decimal(out.payable),
            paid: "0.00".into(),
            credited: "0.00".into(),
            due: "0.00".into(),
            tax_in_tax_currency: out.tax_in_tax_currency.map(money::to_decimal),
        },
        payments: vec![],
        converted_to: None,
        imported: r.imported,
    };
    Ok((doc, w))
}

/// What has been credited on an invoice by already issued credit notes (negative).
fn credited(conn: &Connection, id: i64, today: &str) -> Result<i64> {
    let mut stmt = conn.prepare("SELECT id FROM invoices WHERE corrects_id = ?1 AND status = 'issued'")?;
    let ids: Vec<i64> = stmt
        .query_map([id], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    let mut total = 0;
    for cid in ids {
        let r = record(conn, cid)?;
        let doc = frozen_or_computed(conn, &r, today)?.0;
        total += cents(&doc.totals.payable);
    }
    Ok(total)
}

fn frozen_or_computed(conn: &Connection, r: &InvoiceRecord, today: &str) -> Result<(InvoiceDoc, Vec<Warning>)> {
    match (&r.snapshot, r.status.as_str()) {
        (Some(s), "issued" | "void") => {
            let doc: InvoiceDoc = serde_json::from_str(s).map_err(|e| {
                Error::internal(
                    "bad_snapshot",
                    format!("The frozen copy of invoice {} cannot be read: {e}", r.id),
                )
            })?;
            Ok((doc, vec![]))
        }
        _ => compute(conn, r, today),
    }
}

/// The full document of an invoice, with its status and payments up to date.
pub fn build(conn: &Connection, id: i64, today: &str) -> Result<(InvoiceDoc, Vec<Warning>)> {
    let r = record(conn, id)?;
    let (mut doc, w) = frozen_or_computed(conn, &r, today)?;
    let pays = payments(conn, id)?;
    let paid: i64 = pays.iter().map(|p| p.1).sum();
    let credit_note = r.kind == "credit_note";
    let credited = if credit_note { 0 } else { credited(conn, id, today)? };
    let input = StatusInput {
        lifecycle: &r.status,
        credit_note,
        payable: cents(&doc.totals.payable),
        paid,
        credited,
        due_date: r.due_date.as_deref(),
        sent: r.sent_at.is_some(),
        today,
        quote_state: (r.kind == "quote").then(|| r.quote_state.as_deref().unwrap_or("")),
    };
    doc.status = input.status();
    doc.imported = r.imported;
    doc.converted_to = match r.converted_to {
        Some(cid) => Some(record_ident(conn, cid)?),
        None => None,
    };
    doc.totals.paid = money::to_decimal(paid);
    doc.totals.credited = money::to_decimal(credited);
    doc.totals.due = money::to_decimal(input.due());
    doc.sent_at = r.sent_at.clone();
    doc.payments = pays
        .into_iter()
        .map(|(date, amount, reference, pid)| Payment {
            id: Some(format!("P-{pid}")),
            date,
            amount: money::to_decimal(amount),
            reference,
        })
        .collect();
    Ok((doc, w))
}

/// The name of an invoice (`2026-045` or `D-52`) from its internal id.
pub fn record_ident(conn: &Connection, id: i64) -> Result<String> {
    let r = record(conn, id)?;
    Ok(ident(r.id, r.number.as_deref()))
}

/// The document without the warnings.
pub fn show(conn: &Connection, id: i64, today: &str) -> Result<InvoiceDoc> {
    Ok(build(conn, id, today)?.0)
}

// ---------- the list ----------

#[derive(Debug, Clone, Serialize)]
pub struct ClientRef {
    pub slug: String,
    pub name: String,
    pub country: String,
}

/// A row of `factum invoice list`.
#[derive(Debug, Clone, Serialize)]
pub struct InvoiceRow {
    /// `2026-045` or `D-52`: what you type in the other commands.
    pub id: String,
    #[serde(skip)]
    pub internal_id: i64,
    pub kind: String,
    pub status: Status,
    pub number: Option<String>,
    pub client: ClientRef,
    pub issue_date: Option<String>,
    pub due_date: Option<String>,
    pub currency: String,
    pub total: String,
    pub payable: String,
    pub paid: String,
    pub outstanding: String,
    pub sent_at: Option<String>,
    /// Last payment, if any.
    pub paid_at: Option<String>,
    #[serde(skip)]
    pub total_cents: i64,
    #[serde(skip)]
    pub outstanding_cents: i64,
    /// What the client pays (total − withholding), in cents.
    #[serde(skip)]
    pub payable_cents: i64,
    #[serde(skip)]
    pub paid_cents: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ListQuery {
    /// `invoice` (invoices and credit notes: the usual), `quote` (quotes) or `all`.
    pub kind: Option<String>,
    pub status: Option<Status>,
    pub client: Option<String>,
    pub search: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: usize,
    pub returned: usize,
    /// How to ask for the next page, or `null` if there are no more.
    pub next: Option<String>,
}

/// Drafts first; then, most recent on top.
pub fn list(conn: &Connection, q: &ListQuery, today: &str) -> Result<Page<InvoiceRow>> {
    let search = q
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let mut stmt = conn.prepare(
        "SELECT i.id FROM invoices i JOIN clients c ON c.id = i.client_id
         WHERE (?1 IS NULL OR c.slug = ?1)
           AND (CASE ?3 WHEN 'all' THEN 1 WHEN 'quote' THEN i.kind = 'quote' ELSE i.kind != 'quote' END)
           AND (?2 IS NULL OR c.name LIKE ?2 OR c.slug LIKE ?2 OR i.number LIKE ?2 OR i.reference LIKE ?2
                OR EXISTS (SELECT 1 FROM invoice_lines l WHERE l.invoice_id = i.id AND l.name LIKE ?2))
         ORDER BY i.status = 'draft' DESC, i.issue_date DESC, i.number DESC, i.id DESC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(params![q.client, search, q.kind.as_deref().unwrap_or("invoice")], |r| {
            r.get(0)
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut all = vec![];
    for id in ids {
        let doc = build(conn, id, today)?.0;
        if q.status.is_some_and(|s| s != doc.status) {
            continue;
        }
        let total = cents(&doc.totals.gross);
        let outstanding = cents(&doc.totals.due);
        all.push(InvoiceRow {
            id: doc.id.clone(),
            internal_id: id,
            kind: doc.kind.clone(),
            status: doc.status,
            number: doc.number.clone(),
            client: ClientRef {
                slug: doc.buyer.slug.clone().unwrap_or_default(),
                name: doc.buyer.name.clone(),
                country: doc.buyer.address.country.clone(),
            },
            issue_date: doc.issue_date.clone(),
            due_date: doc.due_date.clone(),
            currency: doc.currency.clone(),
            total: doc.totals.gross.clone(),
            payable: doc.totals.payable.clone(),
            paid: doc.totals.paid.clone(),
            outstanding: doc.totals.due.clone(),
            sent_at: doc.sent_at.clone(),
            paid_at: doc.payments.last().map(|p| p.date.clone()),
            total_cents: total,
            outstanding_cents: outstanding,
            payable_cents: cents(&doc.totals.payable),
            paid_cents: cents(&doc.totals.paid),
        });
    }
    let total = all.len();
    let limit = if q.limit == 0 { usize::MAX } else { q.limit };
    let items: Vec<_> = all.into_iter().skip(q.offset).take(limit).collect();
    let returned = items.len();
    let next = (q.offset + returned < total).then(|| format!("--offset {}", q.offset + returned));
    Ok(Page {
        items,
        total,
        returned,
        next,
    })
}

/// Finds an invoice by `2026-045`, `D-52` (or `d52`). Otherwise, suggests similar ones.
pub fn resolve(conn: &Connection, what: &str) -> Result<i64> {
    let w = what.trim();
    let draft_id = w
        .strip_prefix("D-")
        .or_else(|| w.strip_prefix("d-"))
        .or_else(|| w.strip_prefix('D'))
        .or_else(|| w.strip_prefix('d'))
        .and_then(|n| n.parse::<i64>().ok());
    if let Some(id) = draft_id
        && let Some(id) = conn
            .query_row("SELECT id FROM invoices WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
    {
        return Ok(id);
    }
    if let Some(id) = conn
        .query_row("SELECT id FROM invoices WHERE number = ?1", [w], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    let mut stmt = conn.prepare(
        "SELECT i.id, i.number, c.name FROM invoices i JOIN clients c ON c.id = i.client_id
         WHERE i.number LIKE ?1 ORDER BY i.number DESC LIMIT 5",
    )?;
    let candidates = stmt
        .query_map([format!("%{w}%")], |r| {
            let id: i64 = r.get(0)?;
            let number: Option<String> = r.get(1)?;
            Ok(Candidate {
                id: ident(id, number.as_deref()),
                name: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Err(Error::not_found("invoice_not_found", format!("No invoice called `{w}`."))
        .field("invoice")
        .hint("Use the number of an issued invoice (2026-045) or D-<n> for a draft; `factum invoice list` shows them.")
        .candidates(candidates))
}

// ---------- text for people ----------

/// Days from `a` to `b` (ISO). `None` if either date is invalid.
pub fn days_between(a: &str, b: &str) -> Option<i64> {
    let fmt = time::macros::format_description!("[year]-[month]-[day]");
    let a = time::Date::parse(a, &fmt).ok()?;
    let b = time::Date::parse(b, &fmt).ok()?;
    Some((b - a).whole_days())
}

/// The short text next to the status in the list, language-neutral: the English phrase (with its plural) and
/// what goes in `%1`, a number of days or a date. The window translates it with its language
/// files (`share/app/i18n/`); the CLI writes it in English with `relative_label`.
#[derive(Debug, Clone, PartialEq)]
pub struct Relative {
    pub one: &'static str,
    pub many: &'static str,
    pub n: i64,
    /// ISO date for `%1` (the payment's), if any.
    pub date: Option<String>,
}

impl Relative {
    fn word(s: &'static str) -> Relative {
        Relative {
            one: s,
            many: s,
            n: 1,
            date: None,
        }
    }
}

pub fn relative(row: &InvoiceRow, today: &str) -> Relative {
    if row.kind == "credit_note" && !matches!(row.status, Status::Draft) {
        return Relative::word("credit note");
    }
    let days_to_due = row.due_date.as_deref().and_then(|d| days_between(today, d));
    match row.status {
        Status::Draft => Relative::word("draft"),
        Status::Void => Relative::word("void"),
        Status::Accepted => Relative::word("accepted"),
        Status::Rejected => Relative::word("rejected"),
        Status::Expired => Relative::word("expired"),
        Status::Converted => Relative::word("converted"),
        Status::Paid => match &row.paid_at {
            Some(d) => Relative {
                date: Some(d.clone()),
                ..Relative::word("paid %1")
            },
            None => Relative::word("paid"),
        },
        Status::Overdue => Relative {
            one: "%1 day overdue",
            many: "%1 days overdue",
            n: -days_to_due.unwrap_or(0),
            date: None,
        },
        Status::Sent | Status::Issued => match days_to_due {
            Some(0) => Relative::word("due today"),
            Some(1) => Relative::word("due tomorrow"),
            Some(n) => Relative {
                one: "due in %1 day",
                many: "due in %1 days",
                n,
                date: None,
            },
            None => Relative::word("no due date"),
        },
    }
}

/// `relative` in English, for the terminal: "due in 2 days", "paid 8 Nov".
pub fn relative_label(row: &InvoiceRow, today: &str) -> String {
    let r = relative(row, today);
    let text = if r.n == 1 { r.one } else { r.many };
    let fill = match &r.date {
        Some(d) => crate::formats::Format::load("en")
            .map(|f| f.short_date(d))
            .unwrap_or_else(|_| d.clone()),
        None => r.n.to_string(),
    };
    text.replace("%1", &fill)
}

/// Amount for people in the given language: `1.210,00`.
pub fn people_amount(cents: i64, lang: &str) -> String {
    money::format_cents(cents, NumberStyle::for_lang(lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(lifecycle: &str, payable: i64, paid: i64, credited: i64, due: Option<&str>, sent: bool) -> Status {
        StatusInput {
            lifecycle,
            credit_note: false,
            payable,
            paid,
            credited,
            due_date: due,
            sent,
            today: "2026-11-12",
            quote_state: None,
        }
        .status()
    }

    #[test]
    fn status_rules() {
        assert_eq!(st("draft", 100, 0, 0, None, false), Status::Draft);
        assert_eq!(st("void", 100, 0, 0, Some("2026-01-01"), true), Status::Void);
        assert_eq!(st("issued", 100, 100, 0, Some("2026-01-01"), true), Status::Paid);
        assert_eq!(st("issued", 100, 50, 0, Some("2026-11-11"), true), Status::Overdue);
        assert_eq!(st("issued", 100, 0, 0, Some("2026-11-12"), true), Status::Sent);
        assert_eq!(st("issued", 100, 0, 0, Some("2026-11-30"), false), Status::Issued);
        // Fully credited = void; partly, the amount due goes down.
        assert_eq!(st("issued", 100, 0, -100, Some("2026-01-01"), true), Status::Void);
        assert_eq!(st("issued", 100, 60, -40, Some("2026-01-01"), true), Status::Paid);
        let i = StatusInput {
            lifecycle: "issued",
            credit_note: false,
            payable: 100,
            paid: 10,
            credited: -40,
            due_date: None,
            sent: true,
            today: "2026-11-12",
            quote_state: None,
        };
        assert_eq!(i.due(), 50);
        // Quotes: accepted, expired if past validity without an answer, and never "owe" anything.
        let q = |state: &'static str, valid: &'static str| StatusInput {
            quote_state: Some(state),
            due_date: Some(valid),
            credited: 0,
            paid: 0,
            ..StatusInput {
                lifecycle: "issued",
                credit_note: false,
                payable: 100,
                paid: 0,
                credited: 0,
                due_date: None,
                sent: true,
                today: "2026-11-12",
                quote_state: None,
            }
        };
        assert_eq!(q("accepted", "2026-01-01").status(), Status::Accepted);
        assert_eq!(q("", "2026-11-08").status(), Status::Expired);
        assert_eq!(q("", "2026-12-10").status(), Status::Sent);
        assert_eq!(q("", "2026-12-10").due(), 0);
        let cn = StatusInput {
            credit_note: true,
            payable: -100,
            ..i
        };
        assert_eq!((cn.status(), cn.due()), (Status::Sent, 0));
    }

    #[test]
    fn days() {
        assert_eq!(days_between("2026-11-12", "2026-12-03"), Some(21));
        assert_eq!(days_between("2026-11-12", "2026-10-31"), Some(-12));
        assert_eq!(days_between("x", "2026-10-31"), None);
    }
}
