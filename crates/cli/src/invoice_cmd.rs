//! The `invoice` and `quote` commands that change a document: drafts (new, edit, lines,
//! duplicate, delete), issue, reopen, correct, mark-sent and pdf, plus the quote's accept, reject
//! and convert. The logic lives in `factum_core` (drafts, issuing, quotes); every command that
//! changes a document answers with all of it, like `invoice show`.

use crate::cli::{Cli, DraftArgs, InvoiceCmd, LineArgs};
use crate::output::Out;
use crate::{actor, db_path, load_config, print_invoice, read_json};
use factum_core::drafts::{self, DraftInput, LineInput};
use factum_core::{Db, Error, Result, invoices, issuing};

/// The file (if any) with the options applied on top.
pub(crate) fn draft_input(a: &DraftArgs) -> Result<DraftInput> {
    let mut d = match &a.file {
        Some(p) => read_json(p, "bad_draft_json", "draft", "draft")?,
        None => DraftInput::default(),
    };
    macro_rules! over {
        ($($f:ident),*) => { $( if a.$f.is_some() { d.$f = a.$f.clone(); } )* };
    }
    over!(
        client,
        series,
        issue_date,
        due_date,
        period,
        period_start,
        period_end,
        currency,
        language,
        reference,
        notes,
        treatment,
        withholding,
        fx,
        fx_date,
        fx_source
    );
    Ok(d)
}

pub(crate) fn line_input(a: &LineArgs) -> LineInput {
    LineInput {
        item: a.item.clone(),
        name: a.name.clone(),
        description: a.description.clone(),
        quantity: a.quantity.clone(),
        unit: a.unit.clone(),
        unit_price: a.price.clone(),
        rate: a.rate.clone(),
        category: a.category.clone(),
    }
}

/// Answers with the document of invoice `id`.
fn answer(out: &mut Out, db: &Db, id: i64, lang: &str, w: Vec<factum_core::Warning>) -> Result<i32> {
    let (doc, more) = invoices::build(&db.conn, id, &factum_core::today())?;
    // The command's warnings and the document's, without duplicates.
    for x in w.into_iter().chain(more) {
        if !out.warnings.iter().any(|y| y.code == x.code) {
            out.warnings.push(x);
        }
    }
    Ok(out.done(&doc, || print_invoice(&doc, lang)))
}

pub fn run(cli: &Cli, out: &mut Out, cmd: &InvoiceCmd) -> Result<i32> {
    let cfg = load_config(out)?;
    let lang = cfg.language();
    let open = || Db::open_existing(&db_path(cli), actor(cli));
    let who = actor(cli);
    match cmd {
        InvoiceCmd::List(_) | InvoiceCmd::Show { .. } => unreachable!("handled in lib.rs"),
        InvoiceCmd::New {
            args: a,
            from_time,
            group_by,
        } => {
            let mut db = open()?;
            let (id, w) = match from_time {
                Some(period) => {
                    let client = a.client.as_deref().ok_or_else(|| {
                        Error::invalid("draft_no_client", "--from-time needs --client.").field("client")
                    })?;
                    factum_core::time_entries::invoice(&mut db.conn, client, period, group_by, who)?
                }
                None => drafts::create(&mut db.conn, &draft_input(a)?, who)?,
            };
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::Edit { invoice, args } => {
            let mut db = open()?;
            let (id, w) = drafts::edit(&mut db.conn, invoice, &draft_input(args)?, who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::AddLine { invoice, args } => {
            let mut db = open()?;
            let (id, w) = drafts::add_line(&mut db.conn, invoice, &line_input(args), who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::EditLine { invoice, line, args } => {
            let mut db = open()?;
            let (id, w) = drafts::edit_line(&mut db.conn, invoice, *line, &line_input(args), who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::RemoveLine { invoice, line } => {
            let mut db = open()?;
            let (id, w) = drafts::remove_line(&mut db.conn, invoice, *line, who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::Duplicate { invoice, period } => {
            let mut db = open()?;
            let (id, w) = drafts::duplicate(&mut db.conn, invoice, period.as_deref(), who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::Issue { invoice } => {
            let mut db = open()?;
            template_ready(&db, invoice)?;
            let (id, mut w) = issuing::issue(&mut db.conn, invoice, &cfg, who)?;
            // The PDF is saved at issue time. If that fails, the invoice is already issued: warn,
            // and it can be created later with `invoice pdf`, from its frozen copy.
            if let Err(e) = factum_pdf::issued_pdf(&db.conn, &db.path, id) {
                w.push(
                    factum_core::Warning::new(
                        "pdf_failed",
                        format!("Issued, but the PDF could not be stored: {}", e.message),
                    )
                    .hint("Try again with `factum invoice pdf <number>`."),
                );
            }
            crate::custom::fire_issued(out, &db, id, who);
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::Pdf {
            invoice,
            out: dest,
            data,
            png,
        } => pdf(out, &open()?, invoice, dest.as_deref(), *data, *png),
        InvoiceCmd::Reopen { invoice } => {
            let mut db = open()?;
            let id = issuing::reopen(&mut db.conn, invoice, &cfg, who)?;
            answer(out, &db, id, &lang, vec![])
        }
        InvoiceCmd::Correct { invoice, reason } => {
            let mut db = open()?;
            let (id, w) = issuing::correct(&mut db.conn, invoice, reason.as_deref(), who)?;
            answer(out, &db, id, &lang, w)
        }
        InvoiceCmd::MarkSent { invoice, date, undo } => {
            let mut db = open()?;
            let id = issuing::mark_sent(&mut db.conn, invoice, date.as_deref(), *undo, who)?;
            answer(out, &db, id, &lang, vec![])
        }
        InvoiceCmd::Delete { invoice } => {
            let mut db = open()?;
            let id = drafts::delete(&mut db.conn, invoice, who)?;
            Ok(out.done(&serde_json::json!({ "deleted": id }), || {
                println!("Draft {id} deleted.")
            }))
        }
    }
}

/// `invoice pdf`: the PDF path (and a copy if asked), or the template data.
fn pdf(out: &mut Out, db: &Db, invoice: &str, dest: Option<&str>, data: bool, png: bool) -> Result<i32> {
    let id = invoices::resolve(&db.conn, invoice)?;
    let (doc, _) = invoices::build(&db.conn, id, &factum_core::today())?;
    if data {
        let d = factum_pdf::data(&doc)?;
        return Ok(out.done(&d, || {
            println!("{}", serde_json::to_string_pretty(&d).unwrap_or_default())
        }));
    }
    let draft = doc.status == invoices::Status::Draft;
    let (path, created) = if png {
        // An image to look at, never saved as a document: rendered every time.
        let p = db
            .path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("pdf/previews")
            .join(format!("{}.png", doc.id));
        std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new(".")))?;
        std::fs::write(&p, factum_pdf::render_png(&doc, 2.0)?)?;
        (p, true)
    } else if draft {
        // Drafts are not saved: rendered every time, in a separate folder.
        let p = db
            .path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("pdf/drafts")
            .join(format!("{}.pdf", doc.id));
        std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new(".")))?;
        std::fs::write(&p, factum_pdf::render(&doc)?)?;
        (p, true)
    } else {
        factum_pdf::issued_pdf(&db.conn, &db.path, id)?
    };
    let copy = match dest {
        Some(d) => {
            let mut target = std::path::PathBuf::from(d);
            if target.is_dir() {
                target = target.join(path.file_name().unwrap_or_default());
            }
            std::fs::copy(&path, &target).map_err(|e| {
                Error::invalid("bad_out", format!("Cannot write {}: {e}", target.display())).field("out")
            })?;
            Some(target)
        }
        None => None,
    };
    let answer = serde_json::json!({
        "invoice": doc.id,
        "path": path,
        "copy": copy,
        "draft": draft,
        "created": created,
    });
    Ok(out.done(&answer, || {
        println!("{}", copy.as_ref().unwrap_or(&path).display());
        if draft {
            println!("(draft: watermarked, not stored)");
        }
    }))
}

/// `quote …`: quotes use the same drafts, totals, issuing and PDF as invoices.
pub fn quote(cli: &Cli, out: &mut Out, cmd: &crate::cli::QuoteCmd) -> Result<i32> {
    use crate::cli::QuoteCmd as Q;
    let cfg = load_config(out)?;
    let lang = cfg.language();
    let who = actor(cli);
    let mut db = Db::open_existing(&db_path(cli), who)?;
    let is_quote = |db: &Db, what: &str| -> Result<()> {
        let id = invoices::resolve(&db.conn, what)?;
        if invoices::build(&db.conn, id, &factum_core::today())?.0.kind != "quote" {
            return Err(Error::invalid("not_a_quote", format!("{what} is not a quote."))
                .hint("Invoices go with `factum invoice …`."));
        }
        Ok(())
    };
    match cmd {
        Q::List { client } => {
            let q = invoices::ListQuery {
                kind: Some("quote".into()),
                client: client.clone(),
                ..Default::default()
            };
            let page = invoices::list(&db.conn, &q, &factum_core::today())?;
            Ok(out.done(&page, || {
                let rows: Vec<Vec<String>> = page
                    .items
                    .iter()
                    .map(|r| {
                        vec![
                            r.id.clone(),
                            r.client.name.clone(),
                            r.issue_date.clone().unwrap_or_else(|| "—".into()),
                            r.due_date.clone().unwrap_or_default(),
                            r.status.as_str().into(),
                            invoices::people_amount(r.total_cents, &lang),
                            r.currency.clone(),
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    crate::output::table(
                        &["QUOTE", "CLIENT", "DATE", "VALID UNTIL", "STATUS", "TOTAL", ""],
                        &rows,
                        &[5]
                    )
                );
            }))
        }
        Q::Show { quote } => {
            is_quote(&db, quote)?;
            let id = invoices::resolve(&db.conn, quote)?;
            answer(out, &db, id, &lang, vec![])
        }
        Q::New(a) => {
            let (id, w) = drafts::create_kind(&mut db.conn, &draft_input(a)?, "quote", who)?;
            answer(out, &db, id, &lang, w)
        }
        Q::Edit { quote, args } => {
            is_quote(&db, quote)?;
            let (id, w) = drafts::edit(&mut db.conn, quote, &draft_input(args)?, who)?;
            answer(out, &db, id, &lang, w)
        }
        Q::AddLine { quote, args } => {
            is_quote(&db, quote)?;
            let (id, w) = drafts::add_line(&mut db.conn, quote, &line_input(args), who)?;
            answer(out, &db, id, &lang, w)
        }
        Q::EditLine { quote, line, args } => {
            is_quote(&db, quote)?;
            let (id, w) = drafts::edit_line(&mut db.conn, quote, *line, &line_input(args), who)?;
            answer(out, &db, id, &lang, w)
        }
        Q::RemoveLine { quote, line } => {
            is_quote(&db, quote)?;
            let (id, w) = drafts::remove_line(&mut db.conn, quote, *line, who)?;
            answer(out, &db, id, &lang, w)
        }
        Q::Issue { quote } => {
            is_quote(&db, quote)?;
            template_ready(&db, quote)?;
            let (id, mut w) = issuing::issue(&mut db.conn, quote, &cfg, who)?;
            if let Err(e) = factum_pdf::issued_pdf(&db.conn, &db.path, id) {
                w.push(
                    factum_core::Warning::new(
                        "pdf_failed",
                        format!("Issued, but the PDF could not be stored: {}", e.message),
                    )
                    .hint("Try again with `factum quote pdf <number>`."),
                );
            }
            crate::custom::fire_issued(out, &db, id, who);
            answer(out, &db, id, &lang, w)
        }
        Q::Pdf { quote, out: dest, png } => {
            is_quote(&db, quote)?;
            pdf(out, &db, quote, dest.as_deref(), false, *png)
        }
        Q::Accept { quote } | Q::Reject { quote } => {
            is_quote(&db, quote)?;
            let id = factum_core::quotes::answer(&mut db.conn, quote, matches!(cmd, Q::Accept { .. }), who)?;
            answer(out, &db, id, &lang, vec![])
        }
        Q::Convert { quote } => {
            is_quote(&db, quote)?;
            let id = factum_core::quotes::convert(&mut db.conn, quote, who)?;
            answer(out, &db, id, &lang, vec![])
        }
        Q::Delete { quote } => {
            is_quote(&db, quote)?;
            let id = drafts::delete(&mut db.conn, quote, who)?;
            Ok(out.done(&serde_json::json!({ "deleted": id }), || {
                println!("Draft quote {id} deleted.")
            }))
        }
    }
}

/// With a custom template, issuing first checks (before assigning a number) that it compiles
/// with this document: the issued PDF is frozen, and a broken one or one from another template
/// would be worse than waiting (the only exception to "warn, don't block").
fn template_ready(db: &Db, ident: &str) -> Result<()> {
    if factum_pdf::user_template().is_none() {
        return Ok(());
    }
    let id = factum_core::invoices::resolve(&db.conn, ident)?;
    let (mut doc, _) = factum_core::invoices::build(&db.conn, id, &factum_core::today())?;
    doc.status = factum_core::invoices::Status::Issued;
    factum_pdf::render(&doc).map(|_| ()).map_err(|e| {
        if e.code == "template_broken" {
            e.hint("Nothing was issued and no number was used. Fix the template (`factum check`) or go back to the package one with `factum template reset`, then issue again.")
        } else {
            e
        }
    })
}
