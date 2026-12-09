//! Getting paid: `payment`, `report aging` and `reminder`. The logic lives in
//! `factum_core::payments` and `factum_core::receivables`.

use crate::cli::{Cli, PaymentCmd, ReminderCmd, ReportCmd};
use crate::output::{Out, table};
use crate::{actor, db_path, load_config};
use factum_core::payments::{self, PaymentInput};
use factum_core::receivables::{self, AgingQuery};
use factum_core::{Db, Result, invoices};
use serde_json::json;

fn amount(s: &str, cur: &str, lang: &str) -> String {
    format!(
        "{} {cur}",
        invoices::people_amount(factum_core::money::parse_cents(s).unwrap_or(0), lang)
    )
}

pub fn payment(cli: &Cli, out: &mut Out, cmd: &PaymentCmd) -> Result<i32> {
    let lang = load_config(out)?.language();
    let mut db = Db::open_existing(&db_path(cli), actor(cli))?;
    match cmd {
        PaymentCmd::Add {
            invoice,
            amount: a,
            date,
            reference,
            note,
        } => {
            let input = PaymentInput {
                amount: a.clone(),
                date: date.clone(),
                reference: reference.clone(),
                note: note.clone(),
            };
            let (pid, id, w) = payments::add(&mut db.conn, invoice, &input, actor(cli))?;
            out.warnings.extend(w);
            let (doc, _) = invoices::build(&db.conn, id, &factum_core::today())?;
            let p = payments::list(
                &db.conn,
                &payments::Filter {
                    invoice: Some(doc.id.clone()),
                    ..Default::default()
                },
            )?
            .into_iter()
            .find(|p| p.id == payments::payment_ident(pid));
            let data = json!({ "payment": p, "invoice": { "id": doc.id, "status": doc.status, "totals": doc.totals } });
            crate::custom::fire(
                out,
                "payment-recorded",
                &payments::payment_ident(pid),
                &data,
                &[],
                actor(cli),
            );
            Ok(out.done(&data, || {
                if let Some(p) = &p {
                    println!(
                        "{}: {} received on {} for {}",
                        p.id,
                        amount(&p.amount, &p.currency, &lang),
                        p.date,
                        doc.id
                    );
                }
                println!(
                    "{} is now {} · due {}",
                    doc.id,
                    doc.status.as_str(),
                    amount(&doc.totals.due, &doc.currency, &lang)
                );
            }))
        }
        PaymentCmd::List { invoice, client, since } => {
            let f = payments::Filter {
                invoice: invoice.clone(),
                client: client.clone(),
                since: since.clone(),
            };
            let list = payments::list(&db.conn, &f)?;
            Ok(out.done(&json!({ "items": list }), || {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|p| {
                        vec![
                            p.id.clone(),
                            p.date.clone(),
                            p.invoice.clone(),
                            p.client.clone(),
                            amount(&p.amount, &p.currency, &lang),
                            p.reference.clone().unwrap_or_default(),
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    table(&["ID", "DATE", "INVOICE", "CLIENT", "AMOUNT", "REF"], &rows, &[4])
                );
            }))
        }
        PaymentCmd::Remove { payment } => {
            let (p, _) = payments::remove(&mut db.conn, payment, actor(cli))?;
            Ok(out.done(&json!({ "removed": p }), || {
                println!("{} removed ({} on {})", p.id, p.amount, p.invoice)
            }))
        }
    }
}

pub fn report(cli: &Cli, out: &mut Out, cmd: &ReportCmd) -> Result<i32> {
    let cfg = load_config(out)?;
    let lang = cfg.language();
    let db = Db::open_existing(&db_path(cli), actor(cli))?;
    match cmd {
        ReportCmd::Period { .. } | ReportCmd::Ecsl { .. } => unreachable!("handled by books_cmd"),
        ReportCmd::Aging { overdue, client } => {
            let q = AgingQuery {
                overdue_only: *overdue,
                client: client.clone(),
            };
            let a = receivables::aging(&db.conn, &q, &cfg.reminders, &factum_core::today())?;
            Ok(out.done(&a, || {
                if a.invoices.is_empty() {
                    println!("Nobody owes you anything.");
                    return;
                }
                for t in &a.totals {
                    println!(
                        "Owed {}  ·  overdue {}  ·  {} invoices",
                        amount(&t.outstanding, &t.currency, &lang),
                        amount(&t.overdue, &t.currency, &lang),
                        t.invoices
                    );
                    println!(
                        "  not due {}  ·  1–30 {}  ·  31–60 {}  ·  60+ {}",
                        amount(&t.buckets.not_due, &t.currency, &lang),
                        amount(&t.buckets.d30, &t.currency, &lang),
                        amount(&t.buckets.d60, &t.currency, &lang),
                        amount(&t.buckets.over60, &t.currency, &lang)
                    );
                }
                println!();
                let rows: Vec<Vec<String>> = a
                    .invoices
                    .iter()
                    .map(|i| {
                        vec![
                            i.id.clone(),
                            i.client_name.clone(),
                            i.due_date.clone().unwrap_or_default(),
                            if i.days_overdue > 0 {
                                format!("{} days late", i.days_overdue)
                            } else {
                                "not due".into()
                            },
                            amount(&i.outstanding, &i.currency, &lang),
                            if i.reminders_sent > 0 {
                                format!(
                                    "{} sent, last {}",
                                    i.reminders_sent,
                                    i.last_reminder.clone().unwrap_or_default()
                                )
                            } else {
                                "—".into()
                            },
                            if i.suggested_level > 0 {
                                format!("level {}", i.suggested_level)
                            } else {
                                String::new()
                            },
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    table(
                        &["INVOICE", "CLIENT", "DUE", "", "OWED", "REMINDERS", "NEXT"],
                        &rows,
                        &[4]
                    )
                );
            }))
        }
    }
}

pub fn reminder(cli: &Cli, out: &mut Out, cmd: &ReminderCmd) -> Result<i32> {
    let cfg = load_config(out)?;
    let mut db = Db::open_existing(&db_path(cli), actor(cli))?;
    match cmd {
        ReminderCmd::Template { invoice, level } => {
            let (t, w) = receivables::template(&db.conn, invoice, *level, &cfg.reminders, &factum_core::today())?;
            out.warnings.extend(w);
            // The PDF to attach: the one saved at issue time.
            let id = invoices::resolve(&db.conn, &t.invoice)?;
            let attachment = factum_pdf::issued_pdf(&db.conn, &db.path, id).ok().map(|p| p.0);
            let data = json!({ "reminder": t, "attachment": attachment });
            Ok(out.done(&data, || {
                println!("To: {}", t.to.clone().unwrap_or_else(|| "(no email on file)".into()));
                println!("Subject: {}", t.subject);
                if let Some(a) = &attachment {
                    println!("Attach: {}", a.display());
                }
                println!("\n{}", t.body);
                println!(
                    "\n(level {} · suggested {} · {} sent before)",
                    t.level, t.suggested_level, t.reminders_sent
                );
            }))
        }
        ReminderCmd::Log {
            invoice,
            level,
            via,
            date,
            note,
        } => {
            let id = receivables::log(
                &mut db.conn,
                invoice,
                *level,
                via.as_deref(),
                date.as_deref(),
                note.as_deref(),
                actor(cli),
            )?;
            let r = invoices::record_ident(&db.conn, id)?;
            Ok(out.done(&json!({ "invoice": r, "level": level }), || {
                println!("Reminder level {level} noted for {r}")
            }))
        }
    }
}
