//! The period (month, quarter or year): what your tax adviser needs. Read-only; factum does not
//! file tax returns.
//!
//! - Sales by issue date (accrual basis), including credit notes, which subtract. By tax
//!   treatment and, for domestic ones, by rate.
//! - Purchases by their invoice date: deductible input VAT, reverse charge (counts as both
//!   output and input VAT) and the withholdings you apply.
//! - Everything in your currency: amounts in another one are converted with their frozen
//!   exchange rate.
//! - The EC sales list (Spain's 349, Germany's ZM…): sales to EU businesses, per client.

use crate::error::{Error, Result, Warning};
use crate::expenses::{self, Expense};
use crate::invoices::{self, InvoiceDoc, Status};
use crate::money;
use crate::parties;
use crate::tax::{self, Treatment};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct Period {
    pub label: String,
    pub start: String,
    pub end: String,
}

/// `2026-Q4`, `2026-11` or `2026`.
pub fn parse(p: &str) -> Result<Period> {
    let bad = || {
        Error::invalid("bad_period", format!("`{p}` is not a period."))
            .field("period")
            .hint("A quarter (2026-Q4), a month (2026-11) or a year (2026).")
    };
    let p = p.trim().to_uppercase();
    let (y, rest) = p
        .split_once('-')
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((p.as_str(), None));
    let year: i32 = y.parse().map_err(|_| bad())?;
    if !(1900..=2999).contains(&year) {
        return Err(bad());
    }
    let (sm, em, label) = match rest {
        None => (1, 12, format!("{year}")),
        Some(q) if q.starts_with('Q') => {
            let n: u8 = q[1..].parse().map_err(|_| bad())?;
            if !(1..=4).contains(&n) {
                return Err(bad());
            }
            (n * 3 - 2, n * 3, format!("{year}-Q{n}"))
        }
        Some(m) => {
            let n: u8 = m.parse().map_err(|_| bad())?;
            if !(1..=12).contains(&n) {
                return Err(bad());
            }
            (n, n, format!("{year}-{n:02}"))
        }
    };
    let last = time::util::days_in_month(time::Month::try_from(em).map_err(|_| bad())?, year);
    Ok(Period {
        label,
        start: format!("{year:04}-{sm:02}-01"),
        end: format!("{year:04}-{em:02}-{last:02}"),
    })
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Amounts {
    pub count: usize,
    pub base: String,
    pub tax: String,
}

#[derive(Debug, Clone, Default)]
struct Sum {
    count: usize,
    base: i64,
    tax: i64,
}

impl Sum {
    fn add(&mut self, base: i64, tax: i64) {
        self.count += 1;
        self.base += base;
        self.tax += tax;
    }
    fn out(&self) -> Amounts {
        Amounts {
            count: self.count,
            base: money::to_decimal(self.base),
            tax: money::to_decimal(self.tax),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RateRow {
    pub rate: String,
    pub base: String,
    pub tax: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sales {
    /// By tax treatment: domestic, eu-b2b-services…
    pub by_treatment: BTreeMap<String, Amounts>,
    /// Domestic ones, by rate.
    pub domestic_by_rate: Vec<RateRow>,
    pub total_base: String,
    /// Withholdings your clients applied to you (IRPF on your invoices).
    pub withheld: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Purchases {
    pub domestic: Amounts,
    pub domestic_by_rate: Vec<RateRow>,
    pub deductible_tax: String,
    pub reverse_charge: Amounts,
    /// Withholding you apply to professionals (in Spain, form 111).
    pub withholding_base: String,
    pub withholding: String,
    pub without_attachment: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Vat {
    /// Output VAT: on your sales plus reverse-charged VAT.
    pub output: String,
    /// Deductible input VAT, plus reverse-charged VAT.
    pub input: String,
    /// Indicative: output − input (in Spain, form 303). Positive = to pay.
    pub result: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EcslRow {
    pub vat_id: Option<String>,
    pub country: String,
    pub client: String,
    pub slug: String,
    /// `services` or `goods`.
    pub kind: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub period: Period,
    pub currency: String,
    pub sales: Sales,
    pub purchases: Purchases,
    pub vat: Vat,
    pub ecsl: Vec<EcslRow>,
    /// Does the EC sales list match EU B2B sales?
    pub ecsl_matches_sales: bool,
    /// Collected in the period (what came in, whatever the invoice date).
    pub collected: String,
    pub warnings: Vec<Warning>,
}

/// Converts cents from the document's currency to yours.
fn to_own(cents: i64, fx: Option<&str>) -> i64 {
    match fx.and_then(|f| crate::calc::parse_exchange_rate(f).ok()) {
        Some(micro) => money::round_div(cents as i128 * micro as i128, 1_000_000),
        None => cents,
    }
}

fn c(s: &str) -> i64 {
    money::parse_cents(s).unwrap_or(0)
}

/// The period's issued invoices (and credit notes), by issue date.
pub fn issued_in(conn: &Connection, p: &Period, today: &str) -> Result<Vec<InvoiceDoc>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM invoices WHERE status != 'draft' AND kind != 'quote' AND issue_date >= ?1 AND issue_date <= ?2 ORDER BY issue_date, number",
    )?;
    let ids: Vec<i64> = stmt
        .query_map([&p.start, &p.end], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    ids.into_iter()
        .map(|id| invoices::build(conn, id, today).map(|d| d.0))
        .collect()
}

pub fn expenses_in(conn: &Connection, p: &Period) -> Result<Vec<Expense>> {
    let mut v = expenses::list(
        conn,
        &expenses::Filter {
            from: Some(p.start.clone()),
            to: Some(p.end.clone()),
            ..Default::default()
        },
    )?;
    v.reverse();
    Ok(v)
}

pub fn report(conn: &Connection, period: &str, today: &str) -> Result<Report> {
    let p = parse(period)?;
    let issuer = parties::require_issuer(conn)?;
    let own = tax::country(&issuer.country)?.0.currency;
    let mut warnings = vec![];

    // Sales.
    let docs = issued_in(conn, &p, today)?;
    let mut by_t: BTreeMap<String, Sum> = BTreeMap::new();
    let mut dom_rates: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut ecsl: BTreeMap<(String, String), (EcslRow, i64)> = BTreeMap::new();
    let (mut total_base, mut withheld) = (0i64, 0i64);
    for d in &docs {
        let fx = d.exchange_rate.as_ref().map(|r| r.rate.clone());
        if d.tax_currency.is_some() && fx.is_none() {
            warnings.push(
                Warning::new(
                    "missing_exchange_rate",
                    format!(
                        "{} is in {} with no exchange rate: counted as if it were {own}.",
                        d.id, d.currency
                    ),
                )
                .hint(format!(
                    "Credit-note and re-issue it with --fx, or tell your adviser the rate used for {}.",
                    d.id
                )),
            );
        }
        let base = to_own(c(&d.totals.net), fx.as_deref());
        let taxv = to_own(c(&d.totals.tax), fx.as_deref());
        by_t.entry(d.treatment.clone()).or_default().add(base, taxv);
        total_base += base;
        withheld += to_own(c(&d.totals.withheld), fx.as_deref());
        if d.treatment == "domestic" {
            for g in &d.tax_breakdown {
                let e = dom_rates.entry(g.rate.clone()).or_default();
                e.0 += to_own(c(&g.base), fx.as_deref());
                e.1 += to_own(c(&g.amount), fx.as_deref());
            }
        }
        if let Some(t) = Treatment::parse(&d.treatment).filter(|t| t.needs_buyer_vat_id()) {
            let kind = if t == Treatment::EuB2bGoods {
                "goods"
            } else {
                "services"
            };
            let key = (d.buyer.slug.clone().unwrap_or_default(), kind.to_string());
            let e = ecsl.entry(key).or_insert_with(|| {
                (
                    EcslRow {
                        vat_id: d.buyer.vat_id.clone(),
                        country: d.buyer.address.country.clone(),
                        client: d.buyer.name.clone(),
                        slug: d.buyer.slug.clone().unwrap_or_default(),
                        kind: kind.into(),
                        amount: String::new(),
                    },
                    0,
                )
            });
            e.1 += base;
        }
    }

    // Purchases.
    let exps = expenses_in(conn, &p)?;
    let (mut dom, mut rc) = (Sum::default(), Sum::default());
    let mut pur_rates: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let (mut deductible, mut wbase, mut wamount, mut no_att) = (0i64, 0i64, 0i64, 0usize);
    for e in &exps {
        if e.currency != own && e.exchange_rate.is_none() {
            warnings.push(Warning::new(
                "missing_exchange_rate",
                format!("{} is in {} with no exchange rate.", e.id, e.currency),
            ));
        }
        let fx = e.exchange_rate.as_deref();
        let base = to_own(e.cents.base, fx);
        let taxv = to_own(e.cents.tax, fx);
        let ded = to_own(e.cents.deductible_tax, fx);
        if e.reverse_charge {
            rc.add(base, taxv);
        } else {
            dom.add(base, taxv);
            for (rate, b, t) in &e.cents.rows {
                let x = pur_rates.entry(rate.clone()).or_default();
                x.0 += to_own(*b, fx);
                x.1 += to_own(*t, fx);
            }
        }
        deductible += ded;
        if e.cents.withheld != 0 {
            wbase += base;
            wamount += to_own(e.cents.withheld, fx);
        }
        if e.attachment.is_none() {
            no_att += 1;
        }
    }
    if no_att > 0 {
        warnings.push(
            Warning::new(
                "no_attachment",
                format!("{no_att} expense(s) in {} have no receipt attached.", p.label),
            )
            .hint(format!("factum expense list --period {} --no-attachment", p.label)),
        );
    }
    let drafts: i64 = conn.query_row("SELECT count(*) FROM invoices WHERE status = 'draft'", [], |r| r.get(0))?;
    if drafts > 0 {
        warnings.push(Warning::new(
            "drafts_pending",
            format!("{drafts} draft(s) are not issued: they do not count until they are."),
        ));
    }

    // Payments received.
    let collected: i64 = {
        let mut stmt = conn.prepare(
            "SELECT p.amount, i.exchange_rate, i.currency FROM payments p JOIN invoices i ON i.id = p.invoice_id
             WHERE p.date >= ?1 AND p.date <= ?2",
        )?;
        let rows: Vec<(i64, Option<String>, String)> = stmt
            .query_map([&p.start, &p.end], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        rows.into_iter()
            .map(|(a, fx, cur)| if cur == own { a } else { to_own(a, fx.as_deref()) })
            .sum()
    };

    let sales_tax: i64 = by_t.values().map(|s| s.tax).sum();
    let output = sales_tax + rc.tax;
    let input = deductible;
    let ecsl_rows: Vec<EcslRow> = ecsl
        .into_values()
        .map(|(mut r, a)| {
            r.amount = money::to_decimal(a);
            r
        })
        .collect();
    let ecsl_total: i64 = ecsl_rows.iter().map(|r| c(&r.amount)).sum();
    let eu_sales: i64 = by_t
        .iter()
        .filter(|(k, _)| k.starts_with("eu-b2b"))
        .map(|(_, s)| s.base)
        .sum();
    let rate_rows = |m: BTreeMap<String, (i64, i64)>| -> Vec<RateRow> {
        m.into_iter()
            .map(|(rate, (b, t))| RateRow {
                rate,
                base: money::to_decimal(b),
                tax: money::to_decimal(t),
            })
            .collect()
    };
    Ok(Report {
        period: p,
        currency: own,
        sales: Sales {
            by_treatment: by_t.iter().map(|(k, s)| (k.clone(), s.out())).collect(),
            domestic_by_rate: rate_rows(dom_rates),
            total_base: money::to_decimal(total_base),
            withheld: money::to_decimal(withheld),
        },
        purchases: Purchases {
            domestic: dom.out(),
            domestic_by_rate: rate_rows(pur_rates),
            deductible_tax: money::to_decimal(deductible),
            reverse_charge: rc.out(),
            withholding_base: money::to_decimal(wbase),
            withholding: money::to_decimal(wamount),
            without_attachment: no_att,
        },
        vat: Vat {
            output: money::to_decimal(output),
            input: money::to_decimal(input),
            result: money::to_decimal(output - input),
        },
        ecsl_matches_sales: ecsl_total == eu_sales,
        ecsl: ecsl_rows,
        collected: money::to_decimal(collected),
        warnings,
    })
}

// ---------- the package for the tax adviser ----------

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', ';']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv(header: &[&str], rows: Vec<Vec<String>>) -> Vec<u8> {
    let mut out = header.join(",");
    out.push('\n');
    for r in rows {
        out.push_str(&r.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out.into_bytes()
}

/// The report, its invoices, its expenses and the data files (name, content).
pub type Package = (Report, Vec<InvoiceDoc>, Vec<Expense>, Vec<(String, Vec<u8>)>);

/// The package's data files (without PDFs or receipts, which the caller adds):
/// `summary.json`, `invoices.json/csv`, `expenses.json/csv` and `payments.csv`.
pub fn package_files(conn: &Connection, period: &str, today: &str) -> Result<Package> {
    let rep = report(conn, period, today)?;
    let docs = issued_in(conn, &rep.period, today)?;
    let exps = expenses_in(conn, &rep.period)?;
    let pays = crate::payments::list(
        conn,
        &crate::payments::Filter {
            since: Some(rep.period.start.clone()),
            ..Default::default()
        },
    )?
    .into_iter()
    .filter(|p| p.date <= rep.period.end)
    .collect::<Vec<_>>();
    let inv_rows = docs
        .iter()
        .map(|d| {
            vec![
                d.id.clone(),
                d.kind.clone(),
                d.issue_date.clone().unwrap_or_default(),
                d.buyer.name.clone(),
                d.buyer.vat_id.clone().unwrap_or_default(),
                d.buyer.address.country.clone(),
                d.treatment.clone(),
                d.currency.clone(),
                d.totals.net.clone(),
                d.totals.tax.clone(),
                d.totals.gross.clone(),
                d.totals.withheld.clone(),
                d.totals.payable.clone(),
                d.exchange_rate.as_ref().map(|r| r.rate.clone()).unwrap_or_default(),
                match d.status {
                    Status::Void => "void".into(),
                    s => s.as_str().into(),
                },
                d.corrects.as_ref().map(|c| c.id.clone()).unwrap_or_default(),
            ]
        })
        .collect();
    let exp_rows = exps
        .iter()
        .map(|e| {
            vec![
                e.id.clone(),
                e.date.clone(),
                e.supplier.clone(),
                e.vat_id.clone().unwrap_or_default(),
                e.country.clone(),
                e.number.clone().unwrap_or_default(),
                e.category.clone().unwrap_or_default(),
                e.currency.clone(),
                e.base.clone(),
                e.tax.clone(),
                e.deductible_tax.clone(),
                if e.reverse_charge { "yes".into() } else { "no".into() },
                e.withheld.clone(),
                e.payable.clone(),
                e.attachment
                    .as_ref()
                    .map(|a| format!("attachments/{a}"))
                    .unwrap_or_default(),
            ]
        })
        .collect();
    let pay_rows = pays
        .iter()
        .map(|p| {
            vec![
                p.id.clone(),
                p.date.clone(),
                p.invoice.clone(),
                p.client.clone(),
                p.amount.clone(),
                p.currency.clone(),
                p.reference.clone().unwrap_or_default(),
            ]
        })
        .collect();
    let mut files = vec![
        (
            "summary.json".to_string(),
            serde_json::to_vec_pretty(&rep).unwrap_or_default(),
        ),
        (
            "invoices.json".into(),
            serde_json::to_vec_pretty(&docs).unwrap_or_default(),
        ),
        (
            "expenses.json".into(),
            serde_json::to_vec_pretty(&exps).unwrap_or_default(),
        ),
    ];
    files.push((
        "invoices.csv".into(),
        csv(
            &[
                "number",
                "kind",
                "issue_date",
                "client",
                "client_vat_id",
                "client_country",
                "treatment",
                "currency",
                "net",
                "vat",
                "total",
                "withheld",
                "payable",
                "exchange_rate",
                "status",
                "corrects",
            ],
            inv_rows,
        ),
    ));
    files.push((
        "expenses.csv".into(),
        csv(
            &[
                "id",
                "date",
                "supplier",
                "supplier_vat_id",
                "supplier_country",
                "supplier_invoice",
                "category",
                "currency",
                "base",
                "vat",
                "deductible_vat",
                "reverse_charge",
                "withheld",
                "payable",
                "receipt",
            ],
            exp_rows,
        ),
    ));
    files.push((
        "payments.csv".into(),
        csv(
            &["id", "date", "invoice", "client", "amount", "currency", "reference"],
            pay_rows,
        ),
    ));
    Ok((rep, docs, exps, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods() {
        let q = parse("2026-q4").unwrap();
        assert_eq!(
            (q.label.as_str(), q.start.as_str(), q.end.as_str()),
            ("2026-Q4", "2026-10-01", "2026-12-31")
        );
        assert_eq!(parse("2026-02").unwrap().end, "2026-02-28");
        assert_eq!(parse("2026").unwrap().start, "2026-01-01");
        assert!(parse("2026-Q5").is_err());
        assert!(parse("Q4").is_err());
    }

    #[test]
    fn csv_quotes_when_needed() {
        assert_eq!(csv_field("Halden & Co, Ltd"), "\"Halden & Co, Ltd\"");
        assert_eq!(csv_field("plain"), "plain");
    }
}
