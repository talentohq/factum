//! `factum`: the command for people at the terminal and for AI agents. No Qt.
//! Everything it computes comes from `factum-core`; here we only parse the command and write
//! the answer (`output`). See `factum help agents`.
//!
//! It is also a library: the window calls the same commands with [`call`], in-process, and
//! gets the same JSON envelope an agent would.

#![allow(clippy::result_large_err, clippy::large_enum_variant)]

mod books_cmd;
mod cli;
mod custom;
mod extra_cmd;
mod guard;
mod help;
mod invoice_cmd;
mod money_cmd;
mod open;
mod output;
mod records;
mod skill_cmd;
mod surface;

use clap::error::{ContextKind, ErrorKind};
use clap::{CommandFactory, Parser};
use cli::{ActorArg, Cli, Cmd, ConfigCmd, InvoiceCmd, LogActor, StatusArg};
use factum_core::config::Config;
use factum_core::invoices::{self, ListQuery, Status};
use factum_core::{Actor, Db, Error, Result, audit, paths};
use output::{Out, table};
use serde_json::{Value, json};
use std::io::IsTerminal;
use std::path::PathBuf;

/// The whole `factum` command: reads the arguments, answers and returns the exit code.
pub fn run() -> i32 {
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let wants_json = raw.iter().any(|a| a == "--json");
    let cli = match Cli::try_parse_from(&raw) {
        Ok(c) => c,
        Err(e) => return usage_error(e, wants_json),
    };
    let mut out = Out::new(cli.json);
    let args: Vec<String> = raw.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    // `--demo` without sample data yet: it is made first (one command to look around).
    if cli.db.is_none() && db_path(&cli) == paths::demo_db() {
        match factum_core::demo::ensure(&paths::demo_db()) {
            Ok(true) => out.warnings.push(factum_core::Warning::new(
                "demo_created",
                "Sample data created (all invented; your real data is untouched).",
            )),
            Ok(false) => {}
            Err(e) => return out.fail(&e),
        }
    }
    match guard::run(&cli, &args, &mut out) {
        Ok(code) => code,
        Err(e) => out.fail(&e),
    }
}

thread_local! {
    /// This call comes from the window (see [`call`]).
    static WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// A command is being rehearsed on a copy of the database (`--dry-run`, preview): anything
    /// outside the database (files in ~/.config, hooks) is not done.
    static REHEARSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn rehearsing() -> bool {
    REHEARSING.with(|r| r.get())
}

pub(crate) fn set_rehearsing(on: bool) {
    REHEARSING.with(|r| r.set(on));
}

pub(crate) fn from_window() -> bool {
    WINDOW.with(|w| w.get())
}

/// A `factum` command from the window, in-process: `args` without the leading `factum`
/// (`["invoice", "show", "2026-045"]`). Returns the JSON envelope an agent would see
/// (`{ok, status, data, warnings}` or `{ok: false, error}`), plus `exit`.
///
/// What the person does in the window runs as `human`, on database `db`. Issuing,
/// correcting, deleting and batches always answer `needs_confirmation` with their preview,
/// whatever `agent.toml` says (that is the agent's policy): the window shows the dialog
/// and repeats the command with `--confirm`.
pub fn call(db: &std::path::Path, args: &[String]) -> Value {
    let mut raw: Vec<String> = vec!["factum".into(), "--json".into(), "--as".into(), "human".into()];
    raw.push("--db".into());
    raw.push(db.to_string_lossy().into_owned());
    raw.extend(args.iter().cloned());
    let mut out = Out::capturing();
    let code = match Cli::try_parse_from(&raw) {
        Ok(cli) => {
            WINDOW.with(|w| w.set(true));
            let r = guard::run(&cli, &raw, &mut out);
            WINDOW.with(|w| w.set(false));
            match r {
                Ok(code) => code,
                Err(e) => out.fail(&e),
            }
        }
        Err(e) => {
            let err = Error::invalid(
                "usage",
                e.to_string().lines().next().unwrap_or("").replace("error: ", ""),
            );
            out.fail(&err)
        }
    };
    let mut env = out
        .envelope
        .take()
        .unwrap_or_else(|| json!({"ok": code == 0, "status": "done", "data": null}));
    env["exit"] = json!(code);
    env
}

/// Whether the command (without the leading `factum`) writes to the database.
pub fn writes(args: &[String]) -> bool {
    // A rehearsal changes nothing (the window asks what is possible with --dry-run all the time).
    if args.iter().any(|a| a == "--dry-run") {
        return false;
    }
    let mut raw = vec!["factum".to_string()];
    raw.extend(args.iter().cloned());
    let class = surface::class_of(&guard::command_path(&raw));
    ["draft", "record", "issue", "delete", "config", "batch"].contains(&class)
}

/// clap usage errors also go out in the JSON envelope, with exit code 2.
fn usage_error(e: clap::Error, json: bool) -> i32 {
    if matches!(
        e.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) {
        let _ = e.print();
        return e.exit_code();
    }
    let rendered = e.render().to_string();
    let message = rendered
        .lines()
        .next()
        .unwrap_or("invalid usage")
        .trim_start_matches("error: ")
        .to_string();
    let mut tip = rendered
        .lines()
        .find_map(|l| l.trim().strip_prefix("tip: ").map(str::to_owned));
    if let Some(clap::error::ContextValue::Strings(valid)) = e.get(ContextKind::ValidValue) {
        tip = Some(format!("Valid values: {}.", valid.join(", ")));
    }
    let mut err = Error::invalid("usage", message).hint(
        tip.unwrap_or_else(|| "See `factum <command> --help`, or `factum surface --json` for everything.".into()),
    );
    if let Some(arg) = e.get(ContextKind::InvalidArg) {
        err = err.field(arg.to_string());
    }
    Out::new(json).fail(&err)
}

pub(crate) fn actor(cli: &Cli) -> Actor {
    match cli.acting_as {
        Some(ActorArg::Human) => Actor::Human,
        Some(ActorArg::Agent) => Actor::Agent,
        None => match std::env::var("FACTUM_ACTOR").ok().as_deref().and_then(Actor::parse) {
            Some(a) => a,
            None if std::io::stdin().is_terminal() => Actor::Human,
            None => Actor::Agent,
        },
    }
}

pub(crate) fn db_path(cli: &Cli) -> PathBuf {
    paths::db(cli.db.as_deref(), cli.demo)
}

/// Reads JSON from a file, or from stdin when `path` is `-` (`--file` of draft, expense, import
/// and time commands). `code` is the error code for bad JSON, `what` names it in the message and
/// `topic` is the `factum help` page with its format.
pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &str, code: &str, what: &str, topic: &str) -> Result<T> {
    use std::io::Read;
    let src = if path == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    } else {
        std::fs::read_to_string(path).map_err(|e| {
            Error::invalid("bad_file", format!("Cannot read {path}: {e}"))
                .field("file")
                .hint("Pass the path of a JSON file, or `-` to read it from stdin.")
        })?
    };
    serde_json::from_str(&src).map_err(|e| {
        Error::invalid(code, format!("The {what} JSON is not valid: {e}"))
            .field("file")
            .hint(format!("`factum help {topic}` shows the format."))
    })
}

pub(crate) fn load_config(out: &mut Out) -> Result<Config> {
    let loaded = Config::load()?;
    out.warnings.extend(loaded.warnings);
    Ok(loaded.config)
}

fn status_of(s: StatusArg) -> Status {
    match s {
        StatusArg::Draft => Status::Draft,
        StatusArg::Issued => Status::Issued,
        StatusArg::Sent => Status::Sent,
        StatusArg::Paid => Status::Paid,
        StatusArg::Overdue => Status::Overdue,
        StatusArg::Void => Status::Void,
    }
}

pub(crate) fn execute(cli: &Cli, out: &mut Out) -> Result<i32> {
    let Some(cmd) = &cli.command else {
        return open_window(cli, out, None);
    };
    match cmd {
        Cmd::Invoice {
            cmd: InvoiceCmd::List(a),
        } => {
            let lang = load_config(out)?.language();
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            let today = factum_core::today();
            let q = ListQuery {
                kind: None,
                status: a.status.map(status_of),
                client: a.client.clone(),
                search: a.search.clone(),
                limit: a.limit,
                offset: a.offset,
            };
            let page = invoices::list(&db.conn, &q, &today)?;
            Ok(out.done(&page, || {
                let rows: Vec<Vec<String>> = page
                    .items
                    .iter()
                    .map(|r| {
                        vec![
                            r.id.clone(),
                            r.client.name.clone(),
                            r.issue_date.clone().unwrap_or_else(|| "—".into()),
                            r.status.as_str().into(),
                            invoices::relative_label(r, &today),
                            invoices::people_amount(r.total_cents, &lang),
                            r.currency.clone(),
                        ]
                    })
                    .collect();
                println!(
                    "{}",
                    table(&["ID", "CLIENT", "ISSUED", "STATUS", "", "TOTAL", ""], &rows, &[5])
                );
                match &page.next {
                    Some(next) => println!("\n{} of {} invoices · next page: {next}", page.returned, page.total),
                    None if page.total == 0 => println!("\nNo invoices."),
                    None if page.total == 1 => println!("\n1 invoice"),
                    None => println!("\n{} invoices", page.total),
                }
            }))
        }
        Cmd::Invoice {
            cmd: InvoiceCmd::Show { invoice },
        } => {
            let lang = load_config(out)?.language();
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            let id = invoices::resolve(&db.conn, invoice)?;
            let (doc, w) = invoices::build(&db.conn, id, &factum_core::today())?;
            out.warnings.extend(w);
            Ok(out.done(&doc, || print_invoice(&doc, &lang)))
        }
        Cmd::Invoice { cmd } => invoice_cmd::run(cli, out, cmd),
        Cmd::Issuer { cmd } => records::issuer(cli, out, cmd),
        Cmd::Quote { cmd } => invoice_cmd::quote(cli, out, cmd),
        Cmd::Import { cmd } => extra_cmd::import(cli, out, cmd),
        Cmd::Recurring { cmd } => extra_cmd::recurring(cli, out, cmd),
        Cmd::Time { cmd } => extra_cmd::time(cli, out, cmd),
        Cmd::Year { cmd } => extra_cmd::year(cli, out, cmd),
        Cmd::Series { cmd } => records::series(cli, out, cmd),
        Cmd::Proposal { cmd } => {
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            match cmd {
                cli::ProposalCmd::List => {
                    let items = factum_core::proposals::pending(&db.conn)?;
                    Ok(out.done(&json!({ "items": items }), || {
                        if items.is_empty() {
                            println!("Nothing waits for your yes.");
                        }
                        for p in &items {
                            println!("{}  {}  {}", p.code, p.created_at, p.summary);
                        }
                    }))
                }
                cli::ProposalCmd::Dismiss { code } => {
                    let p = factum_core::proposals::dismiss(&db.conn, code, actor(cli))?;
                    Ok(out.done(&json!({ "dismissed": p }), || println!("Dismissed: {}", p.summary)))
                }
            }
        }
        Cmd::Expense { cmd } => books_cmd::expense(cli, out, cmd),
        Cmd::Export { cmd } => books_cmd::export(cli, out, cmd),
        Cmd::Report {
            cmd: cli::ReportCmd::Period { period },
        } => books_cmd::period_report(cli, out, period),
        Cmd::Report {
            cmd: cli::ReportCmd::Ecsl { period },
        } => books_cmd::ecsl(cli, out, period),
        Cmd::Payment { cmd } => money_cmd::payment(cli, out, cmd),
        Cmd::Report { cmd } => money_cmd::report(cli, out, cmd),
        Cmd::Reminder { cmd } => money_cmd::reminder(cli, out, cmd),
        Cmd::Client { cmd } => records::client(cli, out, cmd),
        Cmd::Item { cmd } => records::item(cli, out, cmd),
        Cmd::Log(a) => {
            let db = Db::open_existing(&db_path(cli), actor(cli))?;
            let invoice = a
                .invoice
                .as_deref()
                .map(|i| invoices::resolve(&db.conn, i))
                .transpose()?;
            let client = a
                .client
                .as_deref()
                .map(|c| factum_core::parties::resolve_client(&db.conn, c))
                .transpose()?;
            let f = audit::Filter {
                actor: a.actor.map(|x| match x {
                    LogActor::Human => Actor::Human,
                    LogActor::Agent => Actor::Agent,
                    LogActor::System => Actor::System,
                }),
                entity: if invoice.is_some() {
                    Some("invoice".into())
                } else if client.is_some() {
                    Some("client".into())
                } else {
                    a.entity.clone()
                },
                entity_id: invoice.or(client),
                limit: a.limit,
            };
            let entries = audit::list(&db.conn, &f)?;
            Ok(out.done(&json!({ "items": entries }), || {
                let rows: Vec<Vec<String>> = entries
                    .iter()
                    .map(|e| vec![e.at.clone(), e.actor.clone(), e.action.clone(), e.summary.clone()])
                    .collect();
                println!("{}", table(&["WHEN (UTC)", "WHO", "ACTION", "WHAT"], &rows, &[]));
            }))
        }
        Cmd::Demo => {
            let s = factum_core::demo::create(&paths::demo_db())?;
            let next = ["factum --demo invoice list", "factum --demo open"];
            Ok(out.done(&json!({ "demo": s, "next": next }), || {
                println!(
                    "Sample database ready: {} clients and {} invoices, all invented.",
                    s.clients, s.invoices
                );
                println!("It lives apart from your real data: {}", s.database);
                println!("\nTry:\n  {}\n  {}", next[0], next[1]);
                println!(
                    "\nThe data was written for {}; set FACTUM_TODAY={} to see it as it was written.",
                    s.reference_today, s.reference_today
                );
            }))
        }
        Cmd::Open { invoice } => open_window(cli, out, invoice.as_deref()),
        Cmd::Config { cmd: ConfigCmd::Path } => {
            let defaults = paths::share_dir().join("defaults/config.toml");
            let user = paths::user_config_file();
            let db = db_path(cli);
            let entry = |p: &PathBuf| json!({ "path": p, "exists": p.exists() });
            let data = json!({
                "defaults": entry(&defaults),
                "user": entry(&user),
                "database": entry(&db),
                "backups": entry(&paths::backups_dir(&db)),
                "demo": entry(&paths::demo_db()),
            });
            Ok(out.done(&data, || {
                for (label, p) in [("defaults", &defaults), ("user", &user), ("database", &db)] {
                    let mark = if p.exists() { "" } else { "  (not created yet)" };
                    println!("{label:<9} {}{mark}", p.display());
                }
            }))
        }
        Cmd::Config { cmd: ConfigCmd::Show } => {
            let config = load_config(out)?;
            let language = config.language();
            // What your agent does on its own ("tell") and what it asks you about ("ask"), by class (agent.toml).
            let (policy, pw) = factum_core::policy::Policy::load()?;
            out.warnings.extend(pw);
            let classes = ["draft", "record", "issue", "delete", "batch", "config", "send"];
            let agent: serde_json::Map<String, Value> = classes
                .iter()
                .map(|c| {
                    let m = policy.mode("", c);
                    let s = if m == factum_core::policy::Mode::Ask {
                        "ask"
                    } else {
                        "tell"
                    };
                    (c.to_string(), json!(s))
                })
                .collect();
            let data = json!({ "config": config, "language_in_effect": language, "agent": agent });
            Ok(out.done(&data, || {
                print!("{}", config.to_toml());
                println!("\n# language in effect: {language}");
            }))
        }
        Cmd::Skill { cmd } => skill_cmd::run(out, cmd),
        Cmd::Config {
            cmd: ConfigCmd::Sample { name, as_lang },
        } => custom::config_sample(out, name.as_deref(), as_lang.as_deref()),
        Cmd::Config {
            cmd:
                ConfigCmd::Set {
                    key,
                    value,
                    unset,
                    file,
                },
        } => custom::config_set(out, file, key, value.as_deref(), *unset),
        Cmd::Config {
            cmd: ConfigCmd::Put { name, text, reset },
        } => custom::config_put(out, name, text.as_deref(), *reset),
        Cmd::Config {
            cmd: ConfigCmd::Get { name },
        } => custom::config_get(out, name),
        Cmd::Template { cmd } => custom::template(cli, out, cmd),
        Cmd::Hook { cmd } => custom::hook(cli, out, cmd),
        Cmd::Check => {
            let path = db_path(cli);
            let db = if path.exists() {
                Some(Db::open_existing(&path, actor(cli))?)
            } else {
                None
            };
            let mut report = factum_core::check::run(db.as_ref().map(|d| &d.conn), &factum_core::today());
            let cfg = factum_core::config::Config::load().ok().map(|l| l.config);
            report.extend(custom::check(cfg.as_ref()));
            Ok(out.done(&report, || {
                if report.problems.is_empty() {
                    println!("All good.");
                }
                for p in &report.problems {
                    println!(
                        "{:<8} {}  ({})",
                        p.severity,
                        p.message,
                        p.r#where.clone().unwrap_or_default()
                    );
                    if let Some(h) = &p.hint {
                        println!("         {h}");
                    }
                }
                if !report.problems.is_empty() {
                    println!("\n{} error(s), {} warning(s)", report.errors, report.warnings);
                }
            }))
        }
        Cmd::Surface => {
            let s = surface::build();
            Ok(out.done(&s, || {
                println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default())
            }))
        }
        Cmd::Help { topic } => help(out, topic),
        Cmd::Version => {
            let data = json!({
                "factum": factum_core::VERSION,
                "database_schema": factum_core::db::SCHEMA_VERSION,
                "invoice_schema": invoices::INVOICE_SCHEMA,
                "surface_schema": surface::SCHEMA,
            });
            Ok(out.done(&data, || {
                println!("factum {}", factum_core::VERSION);
                println!("Made by TalentoHQ · https://talentohq.com");
            }))
        }
    }
}

fn open_window(cli: &Cli, out: &mut Out, invoice: Option<&str>) -> Result<i32> {
    let db = db_path(cli);
    if let Some(i) = invoice {
        // Better to say now that it does not exist than to open a blank window.
        let conn = Db::open_existing(&db, actor(cli))?;
        invoices::resolve(&conn.conn, i)?;
    }
    let app = open::launch(&db, invoice)?;
    Ok(out.done(&json!({ "launched": true, "app": app, "database": db }), || {}))
}

fn help(out: &mut Out, topic: &[String]) -> Result<i32> {
    let mut root = Cli::command();
    if topic.is_empty() {
        let text = root.render_long_help().to_string();
        return Ok(out.done(
            &json!({ "text": text, "topics": help::TOPICS.iter().map(|t| t.0).collect::<Vec<_>>() }),
            || {
                println!("{text}");
            },
        ));
    }
    if let [one] = topic
        && let Some(text) = help::topic(one)
    {
        return Ok(out.done(&json!({ "topic": one, "text": text }), || print!("{text}")));
    }
    // Is it a command? `factum help invoice list`.
    root.build();
    let mut cmd = root.clone();
    let mut found = true;
    for word in topic {
        match cmd.find_subcommand(word) {
            Some(c) => cmd = c.clone(),
            None => {
                found = false;
                break;
            }
        }
    }
    if found {
        let text = cmd.render_long_help().to_string();
        return Ok(out.done(&json!({ "topic": topic.join(" "), "text": text }), || {
            println!("{text}")
        }));
    }
    Err(
        Error::not_found("help_topic_not_found", format!("No help on `{}`.", topic.join(" "))).hint(format!(
            "Topics: {}. Or a command, like `factum help invoice list`.",
            help::TOPICS.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")
        )),
    )
}

pub(crate) fn print_invoice(d: &invoices::InvoiceDoc, lang: &str) {
    let amount = |s: &str| invoices::people_amount(factum_core::money::parse_cents(s).unwrap_or(0), lang);
    let kind = match d.kind.as_str() {
        "credit_note" => "credit note",
        "quote" => "quote",
        _ => "invoice",
    };
    println!("{}  ·  {kind}  ·  {}  ·  {}", d.id, d.buyer.name, d.status.as_str());
    let mut facts = vec![format!("treatment {}", d.treatment), format!("language {}", d.language)];
    if let Some(date) = &d.issue_date {
        facts.push(format!("issued {date}"));
    }
    if let Some(date) = &d.due_date {
        facts.push(format!("due {date}"));
    }
    if let Some(p) = &d.period {
        facts.push(format!("period {} – {}", p.start, p.end));
    }
    if let Some(r) = &d.reference {
        facts.push(format!("ref {r}"));
    }
    if let Some(c) = &d.corrects {
        facts.push(format!("corrects {}", c.id));
    }
    println!("{}", facts.join("  ·  "));
    println!();
    let rows: Vec<Vec<String>> = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.id.clone(),
                l.name.clone(),
                l.quantity.clone(),
                amount(&l.unit_price),
                format!("{} {}%", l.vat.category, l.vat.rate),
                amount(&l.net),
            ]
        })
        .collect();
    if rows.is_empty() {
        println!("(no lines yet: factum invoice add-line {} --name … --price …)", d.id);
    } else {
        println!(
            "{}",
            table(&["#", "LINE", "QTY", "PRICE", "VAT", "NET"], &rows, &[2, 3, 5])
        );
    }
    println!();
    let t = &d.totals;
    println!(
        "Net {}  ·  VAT {}  ·  Total {} {}",
        amount(&t.net),
        amount(&t.tax),
        amount(&t.gross),
        d.currency
    );
    if let Some(w) = &d.withholding {
        println!(
            "Withholding {} {}%  −{}  ·  To pay {} {}",
            w.code,
            w.rate,
            amount(&w.amount),
            amount(&t.payable),
            d.currency
        );
    }
    if let (Some(tc), Some(v)) = (
        &d.tax_currency,
        t.tax_in_tax_currency.as_ref().filter(|_| t.tax != "0.00"),
    ) {
        println!("VAT in {tc}: {}", amount(v));
    }
    if t.paid != "0.00" || t.credited != "0.00" {
        println!(
            "Paid {}  ·  Credited {}  ·  Due {} {}",
            amount(&t.paid),
            amount(&t.credited),
            amount(&t.due),
            d.currency
        );
    }
    for m in &d.mentions {
        println!("“{}”", m.text);
    }
}
