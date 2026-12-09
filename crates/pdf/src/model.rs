//! From the invoice document (`invoice show --json`) to what the template reads
//! (`factum.render/1`): the same data, plus every amount and date already written in the
//! document language (`*_fmt`) and the payment QR. Nothing new is calculated here: the figures
//! come from the core; only those required by Article 230 (EU VAT Directive) are converted to
//! the issuer's currency.

use factum_core::formats::Format;
use factum_core::invoices::{InvoiceDoc, Party};
use factum_core::{Result, calc, money};
use serde_json::{Value, json};

pub const RENDER_SCHEMA: &str = "factum.render/1";

fn cents(s: &str) -> i64 {
    money::parse_cents(s).unwrap_or(0)
}

/// "ESB12345678" → "ES B12345678": the country prefix set apart. A national number without a
/// prefix ("12345678Z", "B12345674") stays as it is.
fn vat_fmt(v: &str) -> String {
    let prefixed = v.len() > 2 && v.chars().take(2).all(|c| c.is_ascii_uppercase());
    if prefixed {
        format!("{} {}", &v[..2], &v[2..])
    } else {
        v.to_string()
    }
}

/// IBAN in groups of 4.
pub fn iban_fmt(iban: &str) -> String {
    iban.chars()
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

fn country_name(code: &str) -> Option<String> {
    factum_core::tax::country(code).ok().map(|(c, _)| c.name)
}

fn party(p: &Party, logo: Option<&str>) -> Value {
    let mut v = json!({
        "name": p.name,
        "address": {
            "lines": p.address.lines,
            "postcode": p.address.postcode.clone().unwrap_or_default(),
            "city": p.address.city.clone().unwrap_or_default(),
            "country": p.address.country,
            "country_name": country_name(&p.address.country).unwrap_or_else(|| p.address.country.clone()),
        },
    });
    let o = v.as_object_mut().unwrap();
    if let Some(x) = &p.vat_id {
        o.insert("vat_id".into(), json!(x));
        o.insert("vat_id_fmt".into(), json!(vat_fmt(x)));
    }
    if let Some(x) = &p.tax_id {
        o.insert("tax_id".into(), json!({ "value": x }));
    }
    if let Some(x) = &p.email {
        o.insert("email".into(), json!(x));
    }
    if let Some(x) = &p.registration {
        o.insert("legal_ids".into(), json!([{ "label": "", "value": x }]));
    }
    if let Some(x) = &p.brand_color {
        o.insert("brand_color".into(), json!(x));
    }
    if let Some(x) = logo {
        o.insert("logo".into(), json!(x));
    }
    v
}

/// Units of `currency` → issuer's currency, at the frozen rate.
fn convert(amount: i64, fx_micro: i64) -> i64 {
    money::round_div(amount as i128 * fx_micro as i128, 1_000_000)
}

/// `logo` is the virtual path under which the template sees the logo, if any.
pub fn render_data(doc: &InvoiceDoc, today: &str, logo: Option<&str>) -> Result<Value> {
    let f = Format::load(&doc.language)?;
    let draft = doc.status == factum_core::invoices::Status::Draft;
    let t = &doc.totals;
    let (net, tax, gross, withheld, paid, payable) = (
        cents(&t.net),
        cents(&t.tax),
        cents(&t.gross),
        cents(&t.withheld),
        cents(&t.paid),
        cents(&t.payable),
    );
    let credit = doc.kind == "credit_note";
    // What is left to pay on paper: in the issue-time PDF, everything the client pays.
    let due = if credit { payable } else { payable - paid };
    let a = |c: i64| f.amount(c);

    let fx = match (&doc.tax_currency, &doc.exchange_rate) {
        (Some(tc), Some(rate)) => Some((tc.clone(), rate.clone(), calc::parse_exchange_rate(&rate.rate)?)),
        _ => None,
    };
    let tc_money = |c: i64| -> String {
        match &fx {
            Some((tc, _, micro)) => f.money(convert(c, *micro), tc),
            None => String::new(),
        }
    };

    let lines: Vec<Value> = doc
        .lines
        .iter()
        .map(|l| {
            json!({
                "id": l.id,
                "name": l.name,
                "description": l.description,
                "quantity": l.quantity,
                "quantity_fmt": f.decimal(&l.quantity),
                "unit": l.unit.clone().unwrap_or_else(|| "C62".into()),
                "unit_price": l.unit_price,
                "unit_price_fmt": a(cents(&l.unit_price)),
                "net": cents(&l.net),
                "net_fmt": a(cents(&l.net)),
                "vat": { "category": l.vat.category, "rate": l.vat.rate, "rate_fmt": f.percent(&l.vat.rate) },
            })
        })
        .collect();
    let breakdown: Vec<Value> = doc
        .tax_breakdown
        .iter()
        .map(|b| {
            let (base, amount) = (cents(&b.base), cents(&b.amount));
            json!({
                "category": b.category,
                "rate": b.rate,
                "rate_fmt": f.percent(&b.rate),
                "base": base,
                "base_fmt": a(base),
                "amount": amount,
                "amount_fmt": a(amount),
                "base_tax_currency_fmt": tc_money(base),
                "amount_tax_currency_fmt": tc_money(amount),
            })
        })
        .collect();
    let withholdings: Vec<Value> = doc
        .withholding
        .iter()
        .map(|w| {
            json!({
                "code": w.code,
                "label": w.code.split(':').next().unwrap_or(&w.code),
                "rate": w.rate,
                "rate_fmt": f.percent(&w.rate),
                "base": cents(&w.base),
                "base_fmt": a(cents(&w.base)),
                "amount": cents(&w.amount),
                "amount_fmt": a(cents(&w.amount)),
            })
        })
        .collect();

    let seller = doc.seller.as_ref();
    let number = doc.number.clone();
    let payment = seller
        .and_then(|s| s.iban.clone().map(|iban| (s, iban)))
        .map(|(s, iban)| {
            let remittance = number.clone().unwrap_or_else(|| doc.id.clone());
            let qr = crate::qr::sepa(&crate::qr::Sepa {
                draft,
                credit_note: credit,
                currency: &doc.currency,
                name: &s.name,
                iban: &iban,
                bic: s.bic.as_deref(),
                cents: due,
                remittance: &remittance,
            });
            json!({
                "means_code": "58",
                "holder": s.name,
                "iban": iban,
                "iban_fmt": iban_fmt(&iban),
                "bic": s.bic,
                "bank": s.bank,
                "remittance": remittance,
                "qr": qr.map(|(payload, svg)| json!({ "format": "epc069-12", "payload": payload, "svg": svg })),
            })
        });

    let mut data = json!({
        "schema": RENDER_SCHEMA,
        "id": doc.id,
        "kind": doc.kind,
        "type_code": doc.type_code,
        "status": if draft { "draft" } else { "issued" },
        "number": number,
        "language": doc.language,
        "languages": [doc.language],
        "format": { "money": f.money_pattern(&doc.currency), "symbol": money::currency_symbol(&doc.currency) },
        "currency": doc.currency,
        "treatment": doc.treatment,
        "issue_date": doc.issue_date,
        "issue_date_fmt": f.date(doc.issue_date.as_deref().unwrap_or(today)),
        "due_date": doc.due_date,
        "due_date_fmt": doc.due_date.as_deref().map(|d| f.date(d)),
        "seller": seller.map(|s| party(s, logo)).unwrap_or_else(|| json!({ "name": "", "address": { "lines": [], "postcode": "", "city": "", "country": "" } })),
        "buyer": party(&doc.buyer, None),
        "references": doc.reference.as_ref().map(|r| json!({ "buyer_reference": r })).unwrap_or_else(|| json!({})),
        "lines": lines,
        "tax_breakdown": breakdown,
        "withholdings": withholdings,
        "totals": {
            "net": net, "tax": tax, "gross": gross, "withheld": withheld, "paid": paid, "due": due,
            "net_fmt": a(net), "tax_fmt": a(tax), "gross_fmt": a(gross), "withheld_fmt": a(withheld),
            "paid_fmt": a(paid), "due_fmt": a(due),
            "tax_in_tax_currency_fmt": tc_money(tax),
            "gross_in_tax_currency_fmt": tc_money(gross),
        },
        "mentions": doc.mentions.iter().map(|m| json!({ "key": m.key, "text": m.text })).collect::<Vec<_>>(),
        "notes": doc.notes.iter().collect::<Vec<_>>(),
        "payment": payment,
    });
    let o = data.as_object_mut().unwrap();
    if doc.kind == "quote" {
        o.insert("valid_until".into(), json!(doc.due_date));
        o.insert(
            "valid_until_fmt".into(),
            json!(doc.due_date.as_deref().map(|d| f.date(d))),
        );
    }
    if let Some(p) = &doc.period {
        o.insert(
            "period".into(),
            json!({ "start": p.start, "end": p.end, "start_fmt": f.date(&p.start), "end_fmt": f.date(&p.end) }),
        );
    }
    if let Some((tc, rate, _)) = &fx {
        o.insert("tax_currency".into(), json!(tc));
        o.insert(
            "exchange_rate".into(),
            json!({
                "base": doc.currency,
                "quote": tc,
                "rate": rate.rate,
                "rate_fmt": f.decimal(&rate.rate),
                "date": rate.date,
                "date_fmt": rate.date.as_deref().map(|d| f.date(d)).unwrap_or_default(),
                "source": rate.source.clone().unwrap_or_default(),
            }),
        );
    }
    if let Some(c) = &doc.corrects {
        o.insert(
            "preceding".into(),
            json!([{
                "number": c.id,
                "issue_date": c.issue_date,
                "issue_date_fmt": c.issue_date.as_deref().map(|d| f.date(d)).unwrap_or_default(),
                "reason": doc.correction_reason,
            }]),
        );
    } else {
        o.insert("preceding".into(), json!([]));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_formats() {
        assert_eq!(iban_fmt("ES9121000418450200051332"), "ES91 2100 0418 4502 0005 1332");
        assert_eq!(vat_fmt("ESB12345678"), "ES B12345678");
        assert_eq!(vat_fmt("12345678Z"), "12345678Z");
        assert_eq!(vat_fmt("B12345674"), "B12345674");
        assert_eq!(convert(84000, 856_200), 71921);
    }
}
