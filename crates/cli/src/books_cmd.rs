//! Expenses, the period and export: `expense`, `report period|ecsl` and `export`. The logic
//! lives in `factum_core::expenses` and `factum_core::period`.

use crate::cli::{Cli, ExpenseArgs, ExpenseCmd, ExportCmd};
use crate::output::{Out, table};
use crate::{actor, db_path, load_config, read_json};
use factum_core::expenses::{self, ExpenseInput};
use factum_core::{Db, Error, Result, Warning, invoices, paths, period};
use serde_json::json;
use std::path::PathBuf;

fn input(a: &ExpenseArgs) -> Result<ExpenseInput> {
    let mut e = match &a.file {
        Some(p) => read_json::<ExpenseInput>(p, "bad_expense_json", "expense", "expenses")?,
        None => ExpenseInput::default(),
    };
    macro_rules! over {
        ($($f:ident),*) => { $( if a.$f.is_some() { e.$f = a.$f.clone(); } )* };
    }
    over!(
        supplier,
        vat_id,
        country,
        number,
        date,
        total,
        base,
        tax,
        rate,
        category,
        withholding,
        currency,
        fx,
        fx_date,
        fx_source,
        paid_date,
        notes
    );
    if a.deductible.is_some() {
        e.deductible = a.deductible;
    }
    if a.reverse_charge.is_some() {
        e.reverse_charge = a.reverse_charge;
    }
    if a.attach.is_some() {
        e.attach = a.attach.clone();
    }
    Ok(e)
}

fn print_expense(e: &expenses::Expense, lang: &str) {
    let m = |s: &str| invoices::people_amount(factum_core::money::parse_cents(s).unwrap_or(0), lang);
    println!(
        "{}  ·  {}  ·  {}  ·  {}",
        e.id,
        e.supplier,
        e.date,
        e.category.clone().unwrap_or_else(|| "—".into())
    );
    if e.reverse_charge {
        println!(
            "Base {} {}  ·  reverse charge: VAT {} self-assessed (neutral)",
            m(&e.base),
            e.currency,
            m(&e.tax)
        );
    } else {
        println!(
            "Base {}  ·  VAT {} (deductible {})  ·  total {} {}",
            m(&e.base),
            m(&e.tax),
            m(&e.deductible_tax),
            m(&e.payable),
            e.currency
        );
    }
    if e.withheld != "0.00" {
        println!(
            "Withholding {}% −{}  ·  you pay {} {}",
            e.withholding_rate.clone().unwrap_or_default(),
            m(&e.withheld),
            m(&e.payable),
            e.currency
        );
    }
    println!(
        "Receipt: {}",
        e.attachment_name
            .clone()
            .or(e.attachment.clone())
            .unwrap_or_else(|| "missing".into())
    );
}

pub fn expense(cli: &Cli, out: &mut Out, cmd: &ExpenseCmd) -> Result<i32> {
    let lang = load_config(out)?.language();
    let who = actor(cli);
    let mut db = Db::open_existing(&db_path(cli), who)?;
    let path = db.path.clone();
    match cmd {
        ExpenseCmd::Add(a) => {
            let (id, w) = expenses::add(&mut db.conn, &path, &input(a)?, who)?;
            out.warnings.extend(w);
            let e = expenses::show(&db.conn, &expenses::expense_ident(id))?;
            crate::custom::fire(out, "expense-added", &e.id, &json!({ "expense": e }), &[], who);
            Ok(out.done(&json!({ "expense": e }), || print_expense(&e, &lang)))
        }
        ExpenseCmd::Import { file } => {
            let list: Vec<ExpenseInput> = read_json(file, "bad_expense_json", "expense", "expenses")?;
            let mut done = vec![];
            for (n, e) in list.iter().enumerate() {
                let (id, w) = expenses::add(&mut db.conn, &path, e, who).map_err(|err| Error {
                    message: format!("Expense {} of the file: {}", n + 1, err.message),
                    ..err
                })?;
                for x in w {
                    out.warnings.push(Warning {
                        message: format!("{}: {}", expenses::expense_ident(id), x.message),
                        ..x
                    });
                }
                done.push(expenses::show(&db.conn, &expenses::expense_ident(id))?);
            }
            for e in &done {
                crate::custom::fire(out, "expense-added", &e.id, &json!({ "expense": e }), &[], who);
            }
            Ok(out.done(&json!({ "expenses": done }), || {
                for e in &done {
                    println!("{}  {}  {}  {} {}", e.id, e.date, e.supplier, e.payable, e.currency);
                }
            }))
        }
        ExpenseCmd::Edit { expense, args } => {
            let (id, w) = expenses::edit(&mut db.conn, &path, expense, &input(args)?, who)?;
            out.warnings.extend(w);
            let e = expenses::show(&db.conn, &expenses::expense_ident(id))?;
            Ok(out.done(&json!({ "expense": e }), || print_expense(&e, &lang)))
        }
        ExpenseCmd::Attach { expense, file } => {
            let p = ExpenseInput {
                attach: Some(file.clone()),
                ..Default::default()
            };
            let (id, _) = expenses::edit(&mut db.conn, &path, expense, &p, who)?;
            let e = expenses::show(&db.conn, &expenses::expense_ident(id))?;
            Ok(out.done(&json!({ "expense": e }), || print_expense(&e, &lang)))
        }
        ExpenseCmd::Categories => {
            let items: Vec<_> = expenses::category_labels(&lang)
                .into_iter()
                .map(|(key, name)| json!({ "key": key, "name": name }))
                .collect();
            Ok(out.done(&json!({ "items": items }), || {
                for i in &items {
                    println!(
                        "{:<14} {}",
                        i["key"].as_str().unwrap_or(""),
                        i["name"].as_str().unwrap_or("")
                    );
                }
            }))
        }
        ExpenseCmd::Show { expense } => {
            let e = expenses::show(&db.conn, expense)?;
            Ok(out.done(&json!({ "expense": e }), || print_expense(&e, &lang)))
        }
        ExpenseCmd::List {
            period: p,
            supplier,
            category,
            no_attachment,
        } => {
            let range = p.as_deref().map(period::parse).transpose()?;
            let f = expenses::Filter {
                from: range.as_ref().map(|r| r.start.clone()),
                to: range.as_ref().map(|r| r.end.clone()),
                supplier: supplier.clone(),
                category: category.clone(),
                no_attachment: *no_attachment,
            };
            let list = expenses::list(&db.conn, &f)?;
            Ok(out.done(&json!({ "items": list }), || {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|e| {
                        vec![
                            e.id.clone(),
                            e.date.clone(),
                            e.supplier.clone(),
                            e.category.clone().unwrap_or_default(),
                            if e.reverse_charge {
                                "reverse charge".into()
                            } else {
                                format!("VAT {}", e.tax)
                            },
                            format!("{} {}", e.payable, e.currency),
                            if e.attachment.is_some() {
                                "✓".into()
                            } else {
                                "missing".into()
                            },
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    table(
                        &["ID", "DATE", "SUPPLIER", "CATEGORY", "VAT", "PAID", "RECEIPT"],
                        &rows,
                        &[]
                    )
                );
            }))
        }
        ExpenseCmd::Delete { expense } => {
            let e = expenses::delete(&mut db.conn, expense, who)?;
            Ok(out.done(&json!({ "deleted": e.id }), || println!("{} deleted", e.id)))
        }
    }
}

pub fn period_report(cli: &Cli, out: &mut Out, p: &str) -> Result<i32> {
    let lang = load_config(out)?.language();
    let db = Db::open_existing(&db_path(cli), actor(cli))?;
    let r = period::report(&db.conn, p, &factum_core::today())?;
    out.warnings.extend(r.warnings.clone());
    let m = |s: &str| invoices::people_amount(factum_core::money::parse_cents(s).unwrap_or(0), &lang);
    Ok(out.done(&r, || {
        println!(
            "{}  ({} – {})  ·  amounts in {}",
            r.period.label, r.period.start, r.period.end, r.currency
        );
        println!("\nSales {}", m(&r.sales.total_base));
        for (k, a) in &r.sales.by_treatment {
            println!(
                "  {k:<16} {:>3} invoices  base {:>12}  VAT {:>10}",
                a.count,
                m(&a.base),
                m(&a.tax)
            );
        }
        println!("\nPurchases");
        let d = &r.purchases.domestic;
        println!(
            "  domestic         {:>3} expenses  base {:>12}  VAT {:>10}  (deductible {})",
            d.count,
            m(&d.base),
            m(&d.tax),
            m(&r.purchases.deductible_tax)
        );
        let rc = &r.purchases.reverse_charge;
        println!(
            "  reverse charge   {:>3} expenses  base {:>12}  VAT {:>10}  (in and out: neutral)",
            rc.count,
            m(&rc.base),
            m(&rc.tax)
        );
        if r.purchases.withholding != "0.00" {
            println!(
                "  withholding you apply: {} on {}",
                m(&r.purchases.withholding),
                m(&r.purchases.withholding_base)
            );
        }
        if r.sales.withheld != "0.00" {
            println!("  withheld from you by clients: {}", m(&r.sales.withheld));
        }
        println!(
            "\nVAT out {}  ·  VAT in {}  ·  result {} (indicative)",
            m(&r.vat.output),
            m(&r.vat.input),
            m(&r.vat.result)
        );
        println!("Collected in the period: {}", m(&r.collected));
        if !r.ecsl.is_empty() {
            println!(
                "EC sales list: {} clients{}",
                r.ecsl.len(),
                if r.ecsl_matches_sales {
                    " · matches EU sales ✓"
                } else {
                    " · does NOT match EU sales"
                }
            );
        }
    }))
}

pub fn ecsl(cli: &Cli, out: &mut Out, p: &str) -> Result<i32> {
    let lang = load_config(out)?.language();
    let db = Db::open_existing(&db_path(cli), actor(cli))?;
    let r = period::report(&db.conn, p, &factum_core::today())?;
    let data =
        json!({ "period": r.period, "currency": r.currency, "rows": r.ecsl, "matches_sales": r.ecsl_matches_sales });
    Ok(out.done(&data, || {
        let rows: Vec<Vec<String>> = r
            .ecsl
            .iter()
            .map(|e| {
                vec![
                    e.vat_id.clone().unwrap_or_else(|| "MISSING".into()),
                    e.client.clone(),
                    e.kind.clone(),
                    invoices::people_amount(factum_core::money::parse_cents(&e.amount).unwrap_or(0), &lang),
                ]
            })
            .collect();
        println!("{}", table(&["VAT ID", "CLIENT", "KIND", "AMOUNT"], &rows, &[3]));
    }))
}

fn exporters_dir() -> PathBuf {
    paths::config_dir().join("exporters")
}

const SAMPLES: &[(&str, &str)] = &[(
    "generic-csv",
    include_str!("../../../share/exporters/generic-csv.sample"),
)];

pub fn export(cli: &Cli, out: &mut Out, cmd: &ExportCmd) -> Result<i32> {
    match cmd {
        ExportCmd::Period { period: p, out: dest } => {
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            let (rep, docs, exps, mut files) = period::package_files(&db.conn, p, &factum_core::today())?;
            out.warnings.extend(rep.warnings.clone());
            for d in &docs {
                let id = invoices::resolve(&db.conn, &d.id)?;
                match factum_pdf::issued_pdf(&db.conn, &db.path, id) {
                    Ok((path, _)) => files.push((format!("pdf/{}.pdf", d.id.replace('/', "-")), std::fs::read(path)?)),
                    Err(e) => out
                        .warnings
                        .push(Warning::new("pdf_missing", format!("{}: {}", d.id, e.message))),
                }
            }
            for e in &exps {
                if let Some(a) = &e.attachment {
                    let p = expenses::attachments_dir(&db.path).join(a);
                    match std::fs::read(&p) {
                        Ok(b) => files.push((format!("attachments/{a}"), b)),
                        Err(_) => out.warnings.push(Warning::new(
                            "attachment_missing",
                            format!("{}: its receipt file is missing.", e.id),
                        )),
                    }
                }
            }
            let target = match dest {
                Some(d) => PathBuf::from(d),
                None => db
                    .path
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .join("exports")
                    .join(format!("factum-{}.zip", rep.period.label)),
            };
            if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&target, factum_core::zip::write(&files)).map_err(|e| {
                Error::invalid("bad_out", format!("Cannot write {}: {e}", target.display())).field("out")
            })?;
            let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
            let data = json!({ "path": target, "files": names, "summary": rep });
            crate::custom::fire(
                out,
                "period-exported",
                &rep.period.label,
                &data,
                &[("FACTUM_FILE", target.display().to_string())],
                actor(cli),
            );
            Ok(out.done(&data, || {
                println!("{}  ({} files)", target.display(), files.len());
                println!(
                    "VAT out {}  ·  in {}  ·  result {} (indicative)",
                    rep.vat.output, rep.vat.input, rep.vat.result
                );
            }))
        }
        ExportCmd::Run {
            name,
            period: p,
            out: dest,
        } => {
            let script = exporters_dir().join(name);
            if !script.is_file() {
                let hint = if SAMPLES.iter().any(|s| s.0 == name) {
                    format!("Copy the sample first: factum export sample {name}")
                } else {
                    "Put an executable script there (`factum help exporters`), or see `factum export list`.".into()
                };
                return Err(Error::not_found(
                    "exporter_not_found",
                    format!("There is no exporter called `{name}` in {}.", exporters_dir().display()),
                )
                .hint(hint));
            }
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            let (rep, docs, exps, _) = period::package_files(&db.conn, p, &factum_core::today())?;
            let pays = factum_core::payments::list(
                &db.conn,
                &factum_core::payments::Filter {
                    since: Some(rep.period.start.clone()),
                    ..Default::default()
                },
            )?
            .into_iter()
            .filter(|x| x.date <= rep.period.end)
            .collect::<Vec<_>>();
            let input =
                json!({ "period": rep.period, "summary": rep, "invoices": docs, "expenses": exps, "payments": pays });
            let target = dest
                .clone()
                .unwrap_or_else(|| format!("factum-{}-{name}.out", rep.period.label));
            let mut child = std::process::Command::new(&script)
                .env("FACTUM_OUT", &target)
                .env("FACTUM_PERIOD", &rep.period.label)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| {
                    Error::invalid("exporter_failed", format!("Cannot run {}: {e}", script.display()))
                        .hint("Is it executable? chmod +x it.")
                })?;
            use std::io::Write;
            child
                .stdin
                .take()
                .expect("stdin")
                .write_all(input.to_string().as_bytes())?;
            let o = child.wait_with_output()?;
            if !o.status.success() {
                return Err(Error::invalid(
                    "exporter_failed",
                    format!(
                        "The exporter `{name}` failed: {}",
                        String::from_utf8_lossy(&o.stderr).trim()
                    ),
                )
                .hint(format!(
                    "Fix {} (your agent can read its error above).",
                    script.display()
                )));
            }
            let data = json!({ "exporter": name, "out": target, "output": String::from_utf8_lossy(&o.stdout).trim() });
            crate::custom::fire(
                out,
                "period-exported",
                &rep.period.label,
                &json!({ "path": target, "exporter": name, "summary": rep }),
                &[("FACTUM_FILE", target.clone())],
                actor(cli),
            );
            Ok(out.done(&data, || println!("{target}")))
        }
        ExportCmd::Sample { name } => {
            let Some((_, text)) = SAMPLES.iter().find(|s| s.0 == name) else {
                return Err(
                    Error::not_found("sample_not_found", format!("There is no sample exporter `{name}`.")).hint(
                        format!(
                            "Samples: {}.",
                            SAMPLES.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")
                        ),
                    ),
                );
            };
            let target = exporters_dir().join(name);
            if target.exists() {
                return Err(Error::conflict(
                    "exporter_exists",
                    format!("{} already exists; it was left as it is.", target.display()),
                )
                .hint("Edit it, or move it away to get the sample again."));
            }
            if !crate::rehearsing() {
                std::fs::create_dir_all(exporters_dir())?;
                std::fs::write(&target, text)?;
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
            }
            Ok(out.done(&json!({ "path": target }), || println!("{}", target.display())))
        }
        ExportCmd::List => {
            let mine: Vec<String> = std::fs::read_dir(exporters_dir())
                .map(|r| {
                    r.filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let samples: Vec<&str> = SAMPLES.iter().map(|s| s.0).collect();
            Ok(out.done(
                &json!({ "exporters": mine, "samples": samples, "folder": exporters_dir() }),
                || {
                    println!(
                        "Yours ({}): {}",
                        exporters_dir().display(),
                        if mine.is_empty() {
                            "none".into()
                        } else {
                            mine.join(", ")
                        }
                    );
                    println!("Samples: {}", samples.join(", "));
                },
            ))
        }
    }
}
