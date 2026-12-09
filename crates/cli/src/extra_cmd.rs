//! The `import`, `recurring`, `time` and `year` commands.

use crate::cli::{Cli, ImportCmd, RecurringCmd, TimeCmd, YearCmd};
use crate::output::{Out, table};
use crate::{actor, db_path, load_config, read_json};
use factum_core::time_entries::{self, TimeInput};
use factum_core::{Db, Result, import, recurring, year};
use serde_json::json;

pub fn import(cli: &Cli, out: &mut Out, cmd: &ImportCmd) -> Result<i32> {
    let cfg = load_config(out)?;
    let mut db = Db::open(&db_path(cli), actor(cli))?;
    match cmd {
        ImportCmd::Invoices { file } => {
            let rows: Vec<import::ImportInvoice> = read_json(file, "bad_json", "import", "import")?;
            let path = db.path.clone();
            let (r, w) = import::invoices(&mut db.conn, &path, &rows, &cfg, actor(cli))?;
            out.warnings.extend(w);
            Ok(out.done(&r, || {
                println!("{} invoices imported: {}", r.invoices.len(), r.invoices.join(", "));
                if !r.new_clients.is_empty() {
                    println!("New clients: {}", r.new_clients.join(", "));
                }
                for (s, n) in &r.next_numbers {
                    println!("Next in `{s}`: {n}");
                }
            }))
        }
    }
}

pub fn recurring(cli: &Cli, out: &mut Out, cmd: &RecurringCmd) -> Result<i32> {
    let who = actor(cli);
    let mut db = Db::open_existing(&db_path(cli), who)?;
    let print = |list: &Vec<recurring::Recurring>| {
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|r| {
                vec![
                    r.id.clone(),
                    r.source.clone(),
                    r.client.clone(),
                    r.every.clone(),
                    r.next_date.clone(),
                ]
            })
            .collect();
        println!("{}", table(&["ID", "COPIES", "CLIENT", "EVERY", "NEXT"], &rows, &[]));
    };
    match cmd {
        RecurringCmd::Add { from, every, start } => {
            let id = recurring::add(&mut db.conn, from, every, start.as_deref(), who)?;
            let list: Vec<_> = recurring::list(&db.conn, None)?
                .into_iter()
                .filter(|r| r.internal_id == id)
                .collect();
            Ok(out.done(&json!({ "recurring": list.first() }), || print(&list)))
        }
        RecurringCmd::List => {
            let list = recurring::list(&db.conn, None)?;
            Ok(out.done(&json!({ "items": list }), || print(&list)))
        }
        RecurringCmd::Due => {
            let list = recurring::list(&db.conn, Some(&factum_core::today()))?;
            Ok(out.done(&json!({ "items": list }), || {
                if list.is_empty() {
                    println!("Nothing due.");
                } else {
                    print(&list);
                }
            }))
        }
        RecurringCmd::Run => {
            let made = recurring::run(&mut db.conn, who)?;
            let data: Vec<_> = made
                .iter()
                .map(|(r, d)| json!({ "recurring": r, "draft": d }))
                .collect();
            Ok(out.done(&json!({ "drafts": data }), || {
                if made.is_empty() {
                    println!("Nothing due.");
                }
                for (r, d) in &made {
                    println!("{r} → draft {d}");
                }
                if !made.is_empty() {
                    println!("Check them and issue them (factum invoice issue …).");
                }
            }))
        }
        RecurringCmd::Remove { recurring: r } => {
            let id = recurring::remove(&mut db.conn, r, who)?;
            Ok(out.done(&json!({ "removed": id }), || println!("{id} removed")))
        }
    }
}

pub fn time(cli: &Cli, out: &mut Out, cmd: &TimeCmd) -> Result<i32> {
    let who = actor(cli);
    let mut db = Db::open_existing(&db_path(cli), who)?;
    match cmd {
        TimeCmd::Add {
            client,
            hours,
            date,
            project,
            note,
            rate,
            item,
        } => {
            let t = TimeInput {
                date: date.clone(),
                hours: hours.clone(),
                client: client.clone(),
                project: project.clone(),
                note: note.clone(),
                rate: rate.clone(),
                item: item.clone(),
                source: None,
            };
            let ids = time_entries::add(&mut db.conn, &[t], who)?;
            Ok(out.done(
                &json!({ "entries": ids.iter().map(|i| time_entries::time_ident(*i)).collect::<Vec<_>>() }),
                || println!("{} recorded", time_entries::time_ident(ids[0])),
            ))
        }
        TimeCmd::Import { file } => {
            let list: Vec<TimeInput> = read_json(file, "bad_json", "time", "time")?;
            let ids = time_entries::add(&mut db.conn, &list, who)?;
            Ok(out.done(
                &json!({ "entries": ids.iter().map(|i| time_entries::time_ident(*i)).collect::<Vec<_>>() }),
                || println!("{} entries recorded", ids.len()),
            ))
        }
        TimeCmd::List {
            client,
            period,
            unbilled,
        } => {
            let f = time_entries::Filter {
                client: client.clone(),
                period: period.clone(),
                unbilled: *unbilled,
            };
            let list = time_entries::list(&db.conn, &f)?;
            Ok(out.done(&json!({ "items": list }), || {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|t| {
                        vec![
                            t.id.clone(),
                            t.date.clone(),
                            t.client.clone(),
                            t.project.clone().unwrap_or_default(),
                            t.hours.clone(),
                            t.rate.clone().unwrap_or_else(|| "—".into()),
                            t.invoice.clone().unwrap_or_else(|| "unbilled".into()),
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    table(
                        &["ID", "DATE", "CLIENT", "PROJECT", "HOURS", "RATE", "INVOICE"],
                        &rows,
                        &[4]
                    )
                );
            }))
        }
        TimeCmd::Delete { entry } => {
            let id = time_entries::delete(&mut db.conn, entry, who)?;
            Ok(out.done(&json!({ "deleted": id }), || println!("{id} deleted")))
        }
    }
}

pub fn year(cli: &Cli, out: &mut Out, cmd: &YearCmd) -> Result<i32> {
    let cfg = load_config(out)?;
    let mut db = Db::open_existing(&db_path(cli), actor(cli))?;
    match cmd {
        YearCmd::Close { year: y } => {
            let r = year::close(&mut db, *y, &cfg, cli.dry_run, actor(cli))?;
            out.warnings.extend(r.warnings.clone());
            Ok(out.done(&r, || {
                println!(
                    "{}: {} invoices issued · sales {} · VAT result {} (indicative)",
                    r.year, r.invoices_issued, r.sales_base, r.vat_result
                );
                println!(
                    "Drafts {} · unpaid {} · expenses without receipt {}",
                    r.drafts, r.unpaid, r.expenses_without_receipt
                );
                for (s, n) in &r.next_year_numbers {
                    println!("{} starts at {n}", s);
                }
                match &r.backup {
                    Some(b) => println!("Backup: {b}"),
                    None => println!("(dry run: no backup made)"),
                }
            }))
        }
    }
}
