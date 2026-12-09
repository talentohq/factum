//! SEPA payment QR (EPC069-12, "GiroCode"): the client's bank reads it and fills in the
//! transfer. It is generated here rather than in the template, so it can be validated before drawing.
//!
//! Only shown on issued invoices, in euros, with an IBAN and something to pay.

use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};

pub struct Sepa<'a> {
    pub draft: bool,
    pub credit_note: bool,
    pub currency: &'a str,
    pub name: &'a str,
    pub iban: &'a str,
    pub bic: Option<&'a str>,
    pub cents: i64,
    pub remittance: &'a str,
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The EPC payload (version 002, UTF-8): used for checking it and by the template.
pub fn payload(p: &Sepa) -> Option<String> {
    if p.draft || p.credit_note || p.currency != "EUR" || p.cents <= 0 || p.cents > 99_999_999_999 {
        return None;
    }
    Some(
        [
            "BCD".to_string(),
            "002".into(),
            "1".into(),
            "SCT".into(),
            p.bic.unwrap_or("").into(),
            cut(p.name, 70),
            p.iban.into(),
            format!("EUR{}", factum_core::money::to_decimal(p.cents)),
            String::new(),
            String::new(),
            cut(p.remittance, 140),
        ]
        .join("\n"),
    )
}

/// (payload, SVG), or nothing if no QR applies.
pub fn sepa(p: &Sepa) -> Option<(String, String)> {
    let text = payload(p)?;
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).ok()?;
    let svg = code
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .build();
    Some((text, svg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Sepa<'static> {
        Sepa {
            draft: false,
            credit_note: false,
            currency: "EUR",
            name: "Mi Estudio SL",
            iban: "ES9121000418450200051332",
            bic: Some("CAIXESBBXXX"),
            cents: 121000,
            remittance: "2026-045",
        }
    }

    #[test]
    fn epc_payload() {
        assert_eq!(
            payload(&base()).unwrap(),
            "BCD\n002\n1\nSCT\nCAIXESBBXXX\nMi Estudio SL\nES9121000418450200051332\nEUR1210.00\n\n\n2026-045"
        );
        assert!(sepa(&base()).unwrap().1.starts_with("<?xml"));
    }

    #[test]
    fn only_when_it_makes_sense() {
        assert!(payload(&Sepa { draft: true, ..base() }).is_none());
        assert!(
            payload(&Sepa {
                credit_note: true,
                ..base()
            })
            .is_none()
        );
        assert!(
            payload(&Sepa {
                currency: "USD",
                ..base()
            })
            .is_none()
        );
        assert!(payload(&Sepa { cents: 0, ..base() }).is_none());
    }
}
