//! The calculations of an invoice, with no database or dates: the lines go in and the
//! breakdown comes out. Follows EN 16931:
//!
//! - Line net = quantity × price, rounded to cents (half away from zero).
//! - VAT per category and rate **on the sum of the bases**, not line by line (BR-CO-17).
//! - Total without VAT = sum of lines (BR-CO-10/13); with VAT = without VAT + VAT (BR-CO-15).
//! - Withholding (IRPF…) is computed on the base and subtracted from the amount payable, not from the total.
//! - If the invoice is in another currency, VAT is also given in the issuer's (art. 230).

use crate::error::{Error, Result, Warning};
use crate::money;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct LineIn {
    /// Quantity as an exact decimal, up to 3 decimals ("41.2", "-1").
    pub quantity: String,
    pub unit_price: i64,
    /// EN 16931 category: S, AE, K, G, O, E, Z…
    pub category: String,
    /// Rate as a decimal ("21", "25.5"); "0" for categories without VAT.
    pub rate: String,
}

#[derive(Debug, Clone, Default)]
pub struct DocIn {
    pub lines: Vec<LineIn>,
    /// Withholding rate ("15"), if any.
    pub withholding_rate: Option<String>,
    /// Units of the issuer's currency per unit of the invoice currency ("0.8562").
    pub exchange_rate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaxGroup {
    pub category: String,
    pub rate: String,
    pub base: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocOut {
    pub line_nets: Vec<i64>,
    pub groups: Vec<TaxGroup>,
    pub net: i64,
    pub tax: i64,
    pub gross: i64,
    pub withheld: i64,
    /// What has to be paid: total − withholding.
    pub payable: i64,
    /// VAT in the issuer's currency, if the invoice is in another one.
    pub tax_in_tax_currency: Option<i64>,
}

/// Categories that carry a VAT rate (S, L, M); in all the others the rate is always 0.
pub fn category_has_rate(category: &str) -> bool {
    matches!(category, "S" | "L" | "M")
}

pub fn quantity_milli(q: &str) -> Result<i64> {
    money::parse_scaled(q, 3).ok_or_else(|| {
        Error::invalid("bad_quantity", format!("`{q}` is not a valid quantity."))
            .field("quantity")
            .hint("Use a decimal number with up to 3 decimals: 1, 2.5, 41.25.")
    })
}

pub fn rate_centi(r: &str) -> Result<i64> {
    money::parse_scaled(r, 2).ok_or_else(|| {
        Error::invalid("bad_rate", format!("`{r}` is not a valid rate."))
            .field("rate")
            .hint("Use a percentage like 21 or 25.5.")
    })
}

pub fn compute(doc: &DocIn) -> Result<DocOut> {
    let mut out = DocOut::default();
    let mut groups: BTreeMap<(String, i64), (String, i64)> = BTreeMap::new();
    for l in &doc.lines {
        let net = money::line_net(quantity_milli(&l.quantity)?, l.unit_price);
        out.line_nets.push(net);
        out.net += net;
        let r = if category_has_rate(&l.category) {
            rate_centi(&l.rate)?
        } else {
            0
        };
        let g = groups
            .entry((l.category.clone(), r))
            .or_insert_with(|| (l.rate.clone(), 0));
        g.1 += net;
    }
    for ((category, r), (rate_text, base)) in groups {
        let amount = money::percent(base, r);
        out.tax += amount;
        out.groups.push(TaxGroup {
            category,
            rate: if r == 0 { "0".into() } else { rate_text },
            base,
            amount,
        });
    }
    out.gross = out.net + out.tax;
    if let Some(w) = &doc.withholding_rate {
        out.withheld = money::percent(out.net, rate_centi(w)?);
    }
    out.payable = out.gross - out.withheld;
    if let Some(fx) = &doc.exchange_rate {
        let micro = parse_exchange_rate(fx)?;
        out.tax_in_tax_currency = Some(money::round_div(out.tax as i128 * micro as i128, 1_000_000));
    }
    Ok(out)
}

/// Positive exchange rate with up to 6 decimals, in millionths.
pub fn parse_exchange_rate(fx: &str) -> Result<i64> {
    money::parse_scaled(fx, 6).filter(|v| *v > 0).ok_or_else(|| {
        Error::invalid("bad_exchange_rate", format!("`{fx}` is not a valid exchange rate."))
            .field("rate")
            .hint("Units of your currency per unit of the invoice currency, up to 6 decimals: 0.8562.")
    })
}

/// EN 16931 warnings that do not prevent issuing but are worth seeing.
pub fn warnings(lines: &[LineIn]) -> Vec<Warning> {
    let mut w = vec![];
    let has_o = lines.iter().any(|l| l.category == "O");
    if has_o && lines.iter().any(|l| l.category != "O") {
        w.push(
            Warning::new(
                "mixed_outside_scope",
                "Lines outside the scope of VAT (O) are mixed with other categories.",
            )
            .hint("EN 16931 (BR-O-11) does not allow it in e-invoices: split them into two invoices."),
        );
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(q: &str, price: i64, cat: &str, rate: &str) -> LineIn {
        LineIn {
            quantity: q.into(),
            unit_price: price,
            category: cat.into(),
            rate: rate.into(),
        }
    }

    #[test]
    fn vat_on_the_sum_not_per_line() {
        // 7 lines of 0.10 € at 21 %: per line it would be 7 × 0.02 = 0.14 €;
        // on the sum, 0.70 × 21 % = 0.147 → 0.15 €.
        let lines: Vec<_> = (0..7).map(|_| line("1", 10, "S", "21")).collect();
        let out = compute(&DocIn {
            lines,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(out.net, 70);
        assert_eq!(out.tax, 15, "BR-CO-17: per group, not per line");
    }

    #[test]
    fn br_co_rules_hold() {
        let doc = DocIn {
            lines: vec![
                line("41.2", 10000, "S", "21"),
                line("1", 48000, "S", "21"),
                line("3", 1999, "S", "10"),
                line("2", 5000, "E", "0"),
            ],
            ..Default::default()
        };
        let out = compute(&doc).unwrap();
        // BR-CO-10: sum of lines = net total.
        assert_eq!(out.line_nets.iter().sum::<i64>(), out.net);
        // BR-CO-14: total VAT = sum of tax amounts.
        assert_eq!(out.groups.iter().map(|g| g.amount).sum::<i64>(), out.tax);
        // BR-CO-15: total = net + VAT.
        assert_eq!(out.gross, out.net + out.tax);
        // BR-CO-17: each tax amount = base × rate, rounded.
        let s21 = out.groups.iter().find(|g| g.rate == "21").unwrap();
        assert_eq!((s21.base, s21.amount), (460000, 96600));
        let s10 = out.groups.iter().find(|g| g.rate == "10").unwrap();
        assert_eq!((s10.base, s10.amount), (5997, 600));
        let e = out.groups.iter().find(|g| g.category == "E").unwrap();
        assert_eq!(e.amount, 0);
    }

    #[test]
    fn withholding_reduces_what_is_paid_not_the_total() {
        let doc = DocIn {
            lines: vec![line("1", 100000, "S", "21")],
            withholding_rate: Some("15".into()),
            ..Default::default()
        };
        let out = compute(&doc).unwrap();
        assert_eq!((out.gross, out.withheld, out.payable), (121000, 15000, 106000));
    }

    #[test]
    fn reverse_charge_has_no_tax() {
        let out = compute(&DocIn {
            lines: vec![line("30", 8500, "AE", "19")],
            ..Default::default()
        })
        .unwrap();
        assert_eq!((out.net, out.tax), (255000, 0));
        assert_eq!(out.groups[0].rate, "0", "categories without tax go at rate 0");
    }

    #[test]
    fn tax_in_the_issuer_currency() {
        let doc = DocIn {
            lines: vec![line("1", 400000, "S", "21")],
            exchange_rate: Some("0.8562".into()),
            ..Default::default()
        };
        let out = compute(&doc).unwrap();
        assert_eq!(out.tax, 84000);
        assert_eq!(out.tax_in_tax_currency, Some(71921)); // 840.00 × 0.8562 = 719.208
        assert!(
            compute(&DocIn {
                exchange_rate: Some("-1".into()),
                ..doc
            })
            .is_err()
        );
    }

    #[test]
    fn credit_notes_are_negative() {
        let out = compute(&DocIn {
            lines: vec![line("-1", 100000, "S", "21")],
            ..Default::default()
        })
        .unwrap();
        assert_eq!((out.net, out.tax, out.gross), (-100000, -21000, -121000));
    }

    #[test]
    fn warns_on_mixed_outside_scope() {
        assert_eq!(
            warnings(&[line("1", 1, "O", "0"), line("1", 1, "S", "21")])[0].code,
            "mixed_outside_scope"
        );
        assert!(warnings(&[line("1", 1, "O", "0")]).is_empty());
    }
}
