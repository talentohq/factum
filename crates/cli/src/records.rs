//! Master data commands: `issuer`, `client` and `item`. All the logic lives in
//! `factum_core::parties`; here we only translate the command and render the answer.

use crate::cli::{Cli, ClientArgs, ClientCmd, IssuerArgs, IssuerCmd, ItemArgs, ItemCmd};
use crate::output::{Out, table};
use crate::{actor, db_path, load_config};
use factum_core::parties::{self, ClientPatch, IssuerPatch, ItemPatch};
use factum_core::{Db, Result};
use serde_json::json;

/// For writing: the database is created if it does not exist yet (the first step is usually `issuer set`).
fn open_rw(cli: &Cli) -> Result<Db> {
    Db::open(&db_path(cli), actor(cli))
}

fn open_ro(cli: &Cli) -> Result<Db> {
    Db::open_existing(&db_path(cli), actor(cli))
}

fn dash(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "—".into())
}

pub fn issuer(cli: &Cli, out: &mut Out, cmd: &IssuerCmd) -> Result<i32> {
    match cmd {
        IssuerCmd::Show => {
            let db = open_ro(cli)?;
            let i = parties::require_issuer(&db.conn)?;
            out.warnings.extend(parties::issuer_gaps(&i));
            Ok(out.done(&json!({ "issuer": i }), || print_issuer(&i)))
        }
        IssuerCmd::Preview => {
            let path = crate::db_path(cli);
            let doc = factum_core::demo::issuer_sample(&path)?;
            let png = path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join("pdf/previews/issuer.png");
            std::fs::create_dir_all(png.parent().unwrap_or(std::path::Path::new(".")))?;
            std::fs::write(&png, factum_pdf::render_png(&doc, 2.0)?)?;
            Ok(out.done(&json!({ "path": png }), || println!("{}", png.display())))
        }
        IssuerCmd::Set(a) => {
            let mut db = open_rw(cli)?;
            let (i, w) = parties::set_issuer(&mut db.conn, &issuer_patch(a), actor(cli))?;
            out.warnings.extend(w);
            Ok(out.done(&json!({ "issuer": i }), || print_issuer(&i)))
        }
    }
}

fn issuer_patch(a: &IssuerArgs) -> IssuerPatch {
    IssuerPatch {
        name: a.name.clone(),
        vat_id: a.vat_id.clone(),
        tax_id: a.tax_id.clone(),
        address: a.address.clone(),
        postcode: a.postcode.clone(),
        city: a.city.clone(),
        country: a.country.clone(),
        email: a.email.clone(),
        web: a.web.clone(),
        iban: a.iban.clone(),
        bic: a.bic.clone(),
        language: a.language.clone(),
        small_business: a.small_business,
        withholding: a.withholding.clone(),
        logo: a.logo.clone(),
        brand_color: a.brand_color.clone(),
        registration: a.registration.clone(),
        bank: a.bank.clone(),
    }
}

fn print_issuer(i: &parties::Issuer) {
    println!("{}", i.name);
    println!("VAT {}  ·  tax id {}", dash(&i.vat_id), dash(&i.tax_id));
    println!(
        "{}, {} {}, {}",
        dash(&i.address),
        dash(&i.postcode),
        dash(&i.city),
        i.country
    );
    println!("IBAN {}  ·  BIC {}", dash(&i.iban), dash(&i.bic));
    if i.small_business {
        println!("Small business: VAT exempt");
    }
    if let Some(w) = &i.withholding {
        // "IRPF 15 %", with the code to change it in brackets.
        let rate = factum_core::tax::country(&i.country)
            .and_then(|c| c.0.withholding_rate(w, &factum_core::today()))
            .ok();
        let tax = w.split_once(':').map_or(w.as_str(), |(t, _)| t);
        match rate {
            Some(r) => println!("Withholding on domestic business clients: {tax} {r} % ({w})"),
            None => println!("Withholding on domestic business clients: {w}"),
        }
    }
    if let Some(r) = &i.registration {
        println!("Registration: {r}");
    }
    if i.logo.is_some() || i.brand_color.is_some() {
        println!("Logo {}  ·  brand colour {}", dash(&i.logo), dash(&i.brand_color));
    }
}

fn client_patch(a: &ClientArgs) -> ClientPatch {
    ClientPatch {
        slug: a.slug.clone(),
        name: a.name.clone(),
        vat_id: a.vat_id.clone(),
        country: a.country.clone(),
        address: a.address.clone(),
        postcode: a.postcode.clone(),
        city: a.city.clone(),
        email: a.email.clone(),
        language: a.language.clone(),
        currency: a.currency.clone(),
        payment_days: a.payment_days,
        treatment: a.treatment.clone(),
    }
}

fn print_client(c: &parties::Client) {
    println!("{}  ({})", c.name, c.slug);
    println!("VAT {}  ·  {}", dash(&c.vat_id), c.country);
    println!("{}, {} {}", dash(&c.address), dash(&c.postcode), dash(&c.city));
    let fixed = if c.treatment.is_some() { "fixed" } else { "suggested" };
    println!("Tax treatment: {} ({fixed})", c.treatment_in_effect);
    println!(
        "Currency {}  ·  language {}  ·  pays in {} days",
        c.currency,
        dash(&c.language),
        c.payment_days
            .map(|d| d.to_string())
            .unwrap_or_else(|| "default".into())
    );
}

pub fn client(cli: &Cli, out: &mut Out, cmd: &ClientCmd) -> Result<i32> {
    match cmd {
        ClientCmd::List { all } => {
            let db = open_ro(cli)?;
            let list = parties::list_clients(&db.conn, *all)?;
            Ok(out.done(&json!({ "items": list }), || {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|c| {
                        vec![
                            c.slug.clone(),
                            c.name.clone(),
                            c.country.clone(),
                            dash(&c.vat_id),
                            c.treatment_in_effect.clone(),
                        ]
                    })
                    .collect();
                println!("{}", table(&["SLUG", "NAME", "CC", "VAT", "TREATMENT"], &rows, &[]));
            }))
        }
        ClientCmd::Show { client } => {
            let db = open_ro(cli)?;
            let (c, w) = parties::show_client(&db.conn, client)?;
            out.warnings.extend(w);
            let summary =
                factum_core::receivables::client_summary(&db.conn, &c.slug, &c.currency, &factum_core::today())?;
            Ok(out.done(&json!({ "client": c, "summary": summary }), || print_client(&c)))
        }
        ClientCmd::Add(a) => {
            let currency = load_config(out)?.invoice.currency;
            let mut db = open_rw(cli)?;
            let (c, w) = parties::add_client(&mut db.conn, &client_patch(a), &currency, actor(cli))?;
            out.warnings.extend(w);
            Ok(out.done(&json!({ "client": c }), || print_client(&c)))
        }
        ClientCmd::Edit { client, args } => {
            let mut db = open_ro(cli)?;
            let (c, w) = parties::edit_client(&mut db.conn, client, &client_patch(args), actor(cli))?;
            out.warnings.extend(w);
            Ok(out.done(&json!({ "client": c }), || print_client(&c)))
        }
        ClientCmd::Archive { client } | ClientCmd::Restore { client } => {
            let archived = matches!(cmd, ClientCmd::Archive { .. });
            let mut db = open_ro(cli)?;
            let c = parties::archive_client(&mut db.conn, client, archived, actor(cli))?;
            Ok(out.done(&json!({ "client": c }), || {
                println!("{} {}", c.name, if archived { "archived" } else { "restored" })
            }))
        }
    }
}

fn item_patch(a: &ItemArgs) -> ItemPatch {
    ItemPatch {
        slug: a.slug.clone(),
        name: a.name.clone(),
        description: a.description.clone(),
        unit: a.unit.clone(),
        unit_price: a.price.clone(),
        rate: a.rate.clone(),
    }
}

fn print_item(i: &parties::Item) {
    println!(
        "{}  ({})  {} per {}  ·  VAT {}",
        i.name,
        i.slug,
        i.unit_price,
        i.unit.as_deref().unwrap_or("unit"),
        i.rate
    );
}

pub fn item(cli: &Cli, out: &mut Out, cmd: &ItemCmd) -> Result<i32> {
    match cmd {
        ItemCmd::List { all } => {
            let db = open_ro(cli)?;
            let list = parties::list_items(&db.conn, *all)?;
            Ok(out.done(&json!({ "items": list }), || {
                let rows: Vec<Vec<String>> = list
                    .iter()
                    .map(|i| {
                        vec![
                            i.slug.clone(),
                            i.name.clone(),
                            i.unit_price.clone(),
                            dash(&i.unit),
                            i.rate.clone(),
                        ]
                    })
                    .collect();
                println!("{}", table(&["SLUG", "NAME", "PRICE", "UNIT", "VAT"], &rows, &[2]));
            }))
        }
        ItemCmd::Add(a) => {
            let mut db = open_rw(cli)?;
            let i = parties::add_item(&mut db.conn, &item_patch(a), actor(cli))?;
            Ok(out.done(&json!({ "item": i }), || print_item(&i)))
        }
        ItemCmd::Edit { item, args } => {
            let mut db = open_ro(cli)?;
            let i = parties::edit_item(&mut db.conn, item, &item_patch(args), actor(cli))?;
            Ok(out.done(&json!({ "item": i }), || print_item(&i)))
        }
        ItemCmd::Archive { item } | ItemCmd::Restore { item } => {
            let archived = matches!(cmd, ItemCmd::Archive { .. });
            let mut db = open_ro(cli)?;
            let i = parties::archive_item(&mut db.conn, item, archived, actor(cli))?;
            Ok(out.done(&json!({ "item": i }), || {
                println!("{} {}", i.name, if archived { "archived" } else { "restored" })
            }))
        }
    }
}

pub fn series(cli: &Cli, out: &mut Out, cmd: &crate::cli::SeriesCmd) -> Result<i32> {
    use crate::cli::SeriesCmd;
    let cfg = crate::load_config(out)?;
    let today = factum_core::today();
    match cmd {
        SeriesCmd::List => {
            let path = crate::db_path(cli);
            let db = if path.exists() { Some(open_ro(cli)?) } else { None };
            let mut items = vec![];
            for (name, s) in &cfg.series {
                let next = match &db {
                    Some(db) => factum_core::issuing::peek_number(&db.conn, name, s, &today)?,
                    None => factum_core::issuing::first_number(s, &today)?,
                };
                items.push(json!({ "series": name, "pattern": s.pattern, "reset": s.reset, "next": next }));
            }
            Ok(out.done(&json!({ "items": items }), || {
                for i in &items {
                    println!(
                        "{:<12} {:<16} next: {}",
                        i["series"].as_str().unwrap_or(""),
                        i["pattern"].as_str().unwrap_or(""),
                        i["next"].as_str().unwrap_or("")
                    );
                }
            }))
        }
        SeriesCmd::Set { series, next } => {
            let s = cfg.series.get(series).ok_or_else(|| {
                factum_core::Error::not_found("series_not_found", format!("There is no series `{series}`."))
                    .field("series")
                    .hint("factum series list")
            })?;
            let db = open_rw(cli)?;
            let number = factum_core::issuing::set_next(&db.conn, series, s, *next, &today, actor(cli))?;
            Ok(out.done(&json!({ "series": series, "next": number }), || {
                println!("The next in `{series}` is {number}.")
            }))
        }
    }
}
