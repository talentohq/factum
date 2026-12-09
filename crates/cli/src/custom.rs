//! What makes factum adaptable by the user's AI: the custom template (`template`), hooks
//! (`hook`), the commented samples (`config sample`) and what `factum check` adds on top of all
//! that. Everything is text files in `~/.config/factum/`.

use crate::cli::{HookCmd, TemplateCmd};
use crate::output::Out;
use factum_core::check::Problem;
use factum_core::{Actor, Db, Error, Result, Warning, invoices, paths};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ───────────────────────────── template ─────────────────────────────

/// The package template as it was when ejected: with it, `template diff` shows what has
/// changed in the base since then and `check` warns that it is out of date.
fn base_copy() -> PathBuf {
    factum_pdf::user_template_dir().join(".base").join("invoice.typ")
}

fn header(today: &str) -> String {
    format!(
        "// factum-template {} · ejected on {today}. This copy is yours: factum uses it instead of the\n\
         // package template and never overwrites it. After an update, `factum template diff` shows\n\
         // what changed in the package template; `factum template reset` goes back to it.\n",
        factum_pdf::TEMPLATE_VERSION
    )
}

/// The package template version the user's copy is based on (from its header).
fn ejected_version(text: &str) -> Option<u32> {
    text.lines()
        .next()?
        .strip_prefix("// factum-template ")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn stamp() -> String {
    factum_core::today().replace('-', "")
}

/// Moves a file aside without deleting it: `<name>.bak.<date>` (plus a number if that exists).
fn set_aside(p: &Path) -> Result<PathBuf> {
    let mut n = 0;
    loop {
        let suffix = if n == 0 {
            format!("bak.{}", stamp())
        } else {
            format!("bak.{}-{n}", stamp())
        };
        let target = PathBuf::from(format!("{}.{suffix}", p.display()));
        if !target.exists() {
            std::fs::rename(p, &target)?;
            return Ok(target);
        }
        n += 1;
    }
}

fn unified(a: &str, b: &str, from: &str, to: &str) -> String {
    similar::TextDiff::from_lines(a, b)
        .unified_diff()
        .context_radius(3)
        .header(from, to)
        .to_string()
}

pub fn template(_cli: &crate::cli::Cli, out: &mut Out, cmd: &TemplateCmd) -> Result<i32> {
    let dir = factum_pdf::user_template_dir();
    let mine = dir.join("invoice.typ");
    match cmd {
        TemplateCmd::Path => {
            let package = paths::share_dir().join("template/invoice.typ");
            let data = json!({
                "package": package,
                "yours": { "path": mine, "exists": mine.is_file() },
                "texts": dir.join("i18n"),
                "fonts": paths::config_dir().join("fonts"),
                "in_use": if mine.is_file() { "yours" } else { "package" },
                "version": factum_pdf::TEMPLATE_VERSION,
            });
            Ok(out.done(&data, || {
                println!("package  {}", package.display());
                println!(
                    "yours    {}{}",
                    mine.display(),
                    if mine.is_file() {
                        "  (in use)"
                    } else {
                        "  (not ejected)"
                    }
                );
                println!(
                    "texts    {}/<lang>.toml  (only the keys you change)",
                    dir.join("i18n").display()
                );
                println!("fonts    {}", paths::config_dir().join("fonts").display());
            }))
        }
        TemplateCmd::Eject { force } => {
            let mut set_aside_to = None;
            if mine.exists() {
                if !force {
                    return Err(Error::conflict(
                        "template_exists",
                        format!("You already have your own template: {}. It was left as it is.", mine.display()),
                    )
                    .hint("Edit it; `factum template diff` shows what changed in the package one. To start again from the package template: `factum template eject --force` (yours is kept as a .bak)."));
                }
                if !crate::rehearsing() {
                    set_aside_to = Some(set_aside(&mine)?);
                }
            }
            if !crate::rehearsing() {
                std::fs::create_dir_all(base_copy().parent().unwrap_or(&dir))?;
                std::fs::write(
                    &mine,
                    format!("{}{}", header(&factum_core::today()), factum_pdf::TEMPLATE),
                )?;
                std::fs::write(base_copy(), factum_pdf::TEMPLATE)?;
            }
            let data = json!({ "path": mine, "set_aside": set_aside_to, "version": factum_pdf::TEMPLATE_VERSION });
            Ok(out.done(&data, || {
                println!("{}", mine.display());
                if let Some(b) = &set_aside_to {
                    println!("Your previous one is in {}", b.display());
                }
                println!("factum uses it from now on. After a change: `factum check`, then `factum invoice pdf <id> --png` to see it.");
            }))
        }
        TemplateCmd::Reset => {
            if !mine.exists() {
                return Ok(out.done(&json!({ "path": null, "set_aside": null }), || {
                    println!("You were already using the package template.")
                }));
            }
            let mut aside = None;
            if !crate::rehearsing() {
                aside = Some(set_aside(&mine)?);
                let _ = std::fs::remove_dir_all(dir.join(".base"));
            }
            Ok(out.done(&json!({ "path": mine, "set_aside": aside }), || {
                println!("Back to the package template.");
                if let Some(a) = &aside {
                    println!("Yours is kept in {}", a.display());
                }
            }))
        }
        TemplateCmd::Diff { mine: show_mine } => {
            let Ok(text) = std::fs::read_to_string(&mine) else {
                return Err(Error::not_found(
                    "no_template",
                    "You use the package template: there is nothing to compare.",
                )
                .hint("`factum template eject` makes it yours."));
            };
            let base = std::fs::read_to_string(base_copy()).ok();
            let (diff, what) = if *show_mine {
                let from = base.as_deref().unwrap_or(factum_pdf::TEMPLATE);
                let body = text
                    .split_once('\n')
                    .filter(|_| ejected_version(&text).is_some())
                    .map(|x| x.1);
                // The eject header does not count as your change.
                let body = body.map(|b| b.splitn(3, '\n').nth(2).unwrap_or(b)).unwrap_or(&text);
                (unified(from, body, "package (as ejected)", "yours"), "yours")
            } else {
                match &base {
                    Some(b) => (
                        unified(b, factum_pdf::TEMPLATE, "package (as ejected)", "package (now)"),
                        "package",
                    ),
                    None => (
                        unified(&text, factum_pdf::TEMPLATE, "yours", "package (now)"),
                        "yours_vs_package",
                    ),
                }
            };
            let changed = !diff.is_empty();
            let data = json!({ "compares": what, "changed": changed, "diff": diff });
            Ok(out.done(&data, || {
                if !changed {
                    println!(
                        "{}",
                        if *show_mine {
                            "No changes of yours."
                        } else {
                            "The package template has not changed since you ejected yours."
                        }
                    );
                } else {
                    print!("{diff}");
                }
            }))
        }
    }
}

// ───────────────────────────── hooks ─────────────────────────────

pub const EVENTS: [(&str, &str); 5] = [
    (
        "invoice-issued",
        "an invoice or credit note was issued: $1 = number, FACTUM_PDF",
    ),
    ("quote-issued", "a quote was issued: $1 = number, FACTUM_PDF"),
    ("payment-recorded", "a payment was recorded: $1 = P-n"),
    (
        "expense-added",
        "an expense was recorded (also each one of an import): $1 = E-n",
    ),
    (
        "period-exported",
        "a period was exported (ZIP or your exporter): $1 = period, FACTUM_FILE",
    ),
];

const HOOK_SAMPLES: &[(&str, &str)] = &[
    (
        "hooks/invoice-issued.d/copy-pdf",
        include_str!("../../../share/hooks/invoice-issued.copy-pdf.sample"),
    ),
    (
        "hooks/payment-recorded.d/notify",
        include_str!("../../../share/hooks/payment-recorded.notify.sample"),
    ),
];

fn hooks_dir() -> PathBuf {
    paths::config_dir().join("hooks")
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

/// The scripts for an event, in alphabetical order. Skips `*.sample`, hidden files and
/// editor backups (`~`, `.bak…`), like `omarchy-hook`.
pub fn scripts(event: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(hooks_dir().join(format!("{event}.d")))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            !(n.starts_with('.') || n.ends_with(".sample") || n.ends_with('~') || n.contains(".bak"))
        })
        .collect();
    v.sort();
    v
}

fn timeout() -> Duration {
    let s = std::env::var("FACTUM_HOOK_TIMEOUT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30);
    Duration::from_secs(s)
}

#[derive(serde::Serialize)]
pub struct Ran {
    pub script: PathBuf,
    pub ok: bool,
    pub exit: Option<i32>,
    pub seconds: f64,
    pub output: String,
}

/// Runs the hooks for an event, one after another. What is done is not undone: if a hook
/// fails or takes longer than 30 s, a warning is left and factum carries on.
pub fn fire(out: &mut Out, event: &str, arg: &str, payload: &Value, env: &[(&str, String)], who: Actor) -> Vec<Ran> {
    if crate::rehearsing() {
        return vec![];
    }
    let list = scripts(event);
    if list.is_empty() {
        return vec![];
    }
    let mut ran = vec![];
    for s in list {
        let name = s.display().to_string();
        if !is_executable(&s) {
            out.warnings.push(
                Warning::new(
                    "hook_not_executable",
                    format!("The hook {name} is not executable, so it did not run."),
                )
                .hint(format!("chmod +x {name}")),
            );
            continue;
        }
        let r = run_one(&s, event, arg, payload, env, who);
        if !r.ok {
            let why = match r.exit {
                None if r.seconds >= timeout().as_secs_f64() => {
                    format!("it took more than {} s and was stopped", timeout().as_secs())
                }
                None => "it could not be started".to_string(),
                Some(c) => format!("exit {c}"),
            };
            let last = r
                .output
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            out.warnings.push(
                Warning::new(
                    "hook_failed",
                    format!(
                        "The {event} hook {name} failed ({why}){}. What you did stands; nothing was undone.",
                        if last.is_empty() {
                            String::new()
                        } else {
                            format!(": {last}")
                        }
                    ),
                )
                .hint(format!("Fix it and try it with `factum hook test {event} {arg}`.")),
            );
        }
        ran.push(r);
    }
    ran
}

fn run_one(script: &Path, event: &str, arg: &str, payload: &Value, env: &[(&str, String)], who: Actor) -> Ran {
    let start = Instant::now();
    let fail = |output: String| Ran {
        script: script.to_path_buf(),
        ok: false,
        exit: None,
        seconds: start.elapsed().as_secs_f64(),
        output,
    };
    // Input and output through files, not pipes: factum restores SIGPIPE (for `| head`) and
    // writing to the pipe of a script that does not read it would kill it.
    let Ok(dir) = tempfile::tempdir() else {
        return fail("cannot create a temporary folder".into());
    };
    let input = dir.path().join("in.json");
    let output = dir.path().join("out.txt");
    if std::fs::write(&input, payload.to_string()).is_err() {
        return fail("cannot write the input".into());
    }
    let (Ok(stdin), Ok(stdout)) = (std::fs::File::open(&input), std::fs::File::create(&output)) else {
        return fail("cannot prepare the input".into());
    };
    let Ok(stderr) = stdout.try_clone() else {
        return fail("cannot prepare the output".into());
    };
    let mut cmd = std::process::Command::new(script);
    cmd.arg(arg)
        .env("FACTUM_EVENT", event)
        .env("FACTUM_ACTOR", who.as_str())
        .stdin(stdin)
        .stdout(stdout)
        .stderr(stderr);
    if let Some(dir) = script.parent() {
        cmd.current_dir(dir);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(e.to_string()),
    };
    let limit = timeout();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if start.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break None,
        }
    };
    let mut text = std::fs::read_to_string(&output).unwrap_or_default();
    if text.len() > 4000 {
        text = text[text.len() - 4000..].to_string();
    }
    Ran {
        script: script.to_path_buf(),
        ok: status.is_some_and(|s| s.success()),
        exit: status.and_then(|s| s.code()),
        seconds: if status.is_none() {
            limit.as_secs_f64()
        } else {
            start.elapsed().as_secs_f64()
        },
        output: text,
    }
}

/// What a hook receives for an issued invoice or quote.
pub fn fire_issued(out: &mut Out, db: &Db, id: i64, who: Actor) {
    if crate::rehearsing() || (scripts("invoice-issued").is_empty() && scripts("quote-issued").is_empty()) {
        return;
    }
    let Ok((doc, _)) = invoices::build(&db.conn, id, &factum_core::today()) else {
        return;
    };
    let event = if doc.kind == "quote" {
        "quote-issued"
    } else {
        "invoice-issued"
    };
    let pdf = factum_pdf::issued_pdf(&db.conn, &db.path, id)
        .map(|p| p.0.display().to_string())
        .unwrap_or_default();
    let payload = serde_json::to_value(&doc).unwrap_or(Value::Null);
    fire(out, event, &doc.id, &payload, &[("FACTUM_PDF", pdf)], who);
}

pub fn hook(cli: &crate::cli::Cli, out: &mut Out, cmd: &HookCmd) -> Result<i32> {
    match cmd {
        HookCmd::List => {
            let events: Vec<Value> = EVENTS
                .iter()
                .map(|(e, what)| {
                    let s: Vec<Value> = scripts(e)
                        .iter()
                        .map(|p| json!({ "path": p, "executable": is_executable(p) }))
                        .collect();
                    json!({ "event": e, "when": what, "folder": hooks_dir().join(format!("{e}.d")), "scripts": s })
                })
                .collect();
            let samples: Vec<&str> = HOOK_SAMPLES.iter().map(|s| s.0).collect();
            Ok(out.done(&json!({ "events": events, "samples": samples }), || {
                for (e, what) in EVENTS {
                    let s = scripts(e);
                    println!("{e:<17} {what}");
                    for p in s {
                        let mark = if is_executable(&p) {
                            ""
                        } else {
                            "  (not executable: it will not run)"
                        };
                        println!("                  {}{mark}", p.display());
                    }
                }
                println!("\nSamples: {}  (`factum config sample <name>`)", samples.join(", "));
            }))
        }
        HookCmd::Test { event, what } => {
            if !EVENTS.iter().any(|e| e.0 == event) {
                return Err(
                    Error::invalid("unknown_event", format!("There is no hook event `{event}`."))
                        .field("event")
                        .hint(format!(
                            "Events: {}.",
                            EVENTS.iter().map(|e| e.0).collect::<Vec<_>>().join(", ")
                        )),
                );
            }
            let db = Db::open_existing(&crate::db_path(cli), crate::actor(cli))?;
            let (arg, payload, env) = test_payload(&db, event, what)?;
            let list = scripts(event);
            if list.is_empty() {
                return Err(Error::not_found(
                    "no_hooks",
                    format!(
                        "There are no hooks for {event} in {}.",
                        hooks_dir().join(format!("{event}.d")).display()
                    ),
                )
                .hint("`factum help hooks`; samples with `factum config sample`."));
            }
            if crate::rehearsing() {
                let would: Vec<_> = list.iter().map(|p| p.display().to_string()).collect();
                return Ok(out.done(&json!({ "event": event, "would_run": would }), || {}));
            }
            let ran = fire(out, event, &arg, &payload, &env, crate::actor(cli));
            Ok(out.done(&json!({ "event": event, "argument": arg, "ran": ran }), || {
                for r in &ran {
                    println!(
                        "{}  {}  ({:.1} s)",
                        if r.ok { "ok    " } else { "FAILED" },
                        r.script.display(),
                        r.seconds
                    );
                    for l in r.output.lines() {
                        println!("        {l}");
                    }
                }
            }))
        }
    }
}

/// What a hook would have received for that invoice, payment, expense or period:
/// `$1`, the JSON input and the hook's variables.
type Payload = (String, Value, Vec<(&'static str, String)>);

fn test_payload(db: &Db, event: &str, what: &str) -> Result<Payload> {
    let today = factum_core::today();
    match event {
        "invoice-issued" | "quote-issued" => {
            let id = invoices::resolve(&db.conn, what)?;
            let (doc, _) = invoices::build(&db.conn, id, &today)?;
            let pdf = factum_pdf::issued_pdf(&db.conn, &db.path, id)
                .map(|p| p.0.display().to_string())
                .unwrap_or_default();
            Ok((
                doc.id.clone(),
                serde_json::to_value(&doc).unwrap_or(Value::Null),
                vec![("FACTUM_PDF", pdf)],
            ))
        }
        "payment-recorded" => {
            let rows = factum_core::payments::list(&db.conn, &Default::default())?;
            let p = rows.into_iter().find(|p| p.id == what).ok_or_else(|| {
                Error::not_found("payment_not_found", format!("There is no payment {what}."))
                    .hint("`factum payment list` shows them (P-12).")
            })?;
            let id = invoices::resolve(&db.conn, &p.invoice)?;
            let (doc, _) = invoices::build(&db.conn, id, &today)?;
            let payload =
                json!({ "payment": p, "invoice": { "id": doc.id, "status": doc.status, "totals": doc.totals } });
            Ok((what.to_string(), payload, vec![]))
        }
        "expense-added" => {
            let e = factum_core::expenses::show(&db.conn, what)?;
            Ok((e.id.clone(), json!({ "expense": e }), vec![]))
        }
        _ => {
            let (rep, _, _, _) = factum_core::period::package_files(&db.conn, what, &today)?;
            let label = rep.period.label.clone();
            Ok((
                label,
                json!({ "path": null, "summary": rep }),
                vec![("FACTUM_FILE", String::new())],
            ))
        }
    }
}

// ───────────────────────────── samples ─────────────────────────────

/// A sample file: its name under ~/.config/factum, the text written there (commented out when
/// yours sits on top of the package's key by key, whole when yours replaces it) and a short note
/// for the list.
struct Sample {
    name: String,
    text: String,
    note: &'static str,
}

fn commented(src: &str, from: &str) -> String {
    let mut out = format!(
        "# Sample from {from}, all commented out.\n\
         # Uncomment and change ONLY what you want different: the rest keeps following the package,\n\
         # so improvements in new versions still reach you. Then run `factum check`.\n#\n"
    );
    for l in src.lines() {
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            out.push_str(l);
        } else {
            out.push_str("# ");
            out.push_str(l);
        }
        out.push('\n');
    }
    out
}

/// The window's texts, for the samples (the CLI does not link Qt: only the text).
const APP_I18N: &[(&str, &str)] = &[
    ("es", include_str!("../../../share/app/i18n/es.toml")),
    ("de", include_str!("../../../share/app/i18n/de.toml")),
    ("fr", include_str!("../../../share/app/i18n/fr.toml")),
    ("it", include_str!("../../../share/app/i18n/it.toml")),
    ("pt", include_str!("../../../share/app/i18n/pt.toml")),
    ("nl", include_str!("../../../share/app/i18n/nl.toml")),
    ("pl", include_str!("../../../share/app/i18n/pl.toml")),
];

fn samples() -> Vec<Sample> {
    let mut v = vec![
        Sample {
            name: "config.toml".into(),
            text: commented(factum_core::config::DEFAULTS, "defaults/config.toml"),
            note: "settings: language, payment terms, [pdf], numbering",
        },
        Sample {
            name: "agent.toml".into(),
            text: commented(factum_core::policy::DEFAULTS, "defaults/agent.toml"),
            note: "what your agent does alone and what it asks",
        },
        Sample {
            name: "formats.toml".into(),
            text: commented(factum_core::formats::FORMATS, "formats.toml"),
            note: "how numbers and dates are written, per language",
        },
        Sample {
            name: "taxes.d/mentions.toml".into(),
            text: commented(factum_core::tax::MENTIONS, "mentions.toml"),
            note: "legal mentions per language",
        },
        Sample {
            name: "expense-categories.toml".into(),
            text: factum_core::expenses::CATEGORIES.to_string(),
            note: "expense categories (yours replaces the whole list)",
        },
    ];
    for (cc, src) in factum_core::tax::COUNTRIES {
        v.push(Sample {
            name: format!("taxes.d/{}.toml", cc.to_lowercase()),
            text: commented(src, &format!("countries/{}.toml", cc.to_lowercase())),
            note: "a country's rates, withholdings and mentions",
        });
    }
    for lang in factum_pdf::template_languages() {
        v.push(Sample {
            name: format!("template/i18n/{lang}.toml"),
            text: commented(
                factum_pdf::base_strings(lang).unwrap_or_default(),
                &format!("template/i18n/{lang}.toml"),
            ),
            note: "the words on the PDF, key by key (\"Fees\" instead of \"Description\")",
        });
    }
    for (lang, src) in APP_I18N {
        v.push(Sample {
            name: format!("i18n/{lang}.toml"),
            text: src.to_string(),
            note: "the window's words (keys: the English text); a new language starts from a copy",
        });
    }
    for (name, src) in factum_core::receivables::TEXTS {
        v.push(Sample {
            name: format!("texts/{name}.md"),
            text: src.to_string(),
            note: "a reminder text (yours replaces it)",
        });
    }
    for (name, src) in HOOK_SAMPLES {
        v.push(Sample {
            name: name.to_string(),
            text: src.to_string(),
            note: "a hook (written as .sample: rename it and chmod +x to turn it on)",
        });
    }
    v
}

pub fn config_sample(out: &mut Out, name: Option<&str>, as_lang: Option<&str>) -> Result<i32> {
    let all = samples();
    let Some(name) = name else {
        let list: Vec<Value> = all.iter().map(|s| json!({ "name": s.name, "what": s.note })).collect();
        return Ok(
            out.done(&json!({ "samples": list, "folder": paths::config_dir() }), || {
                let mut last = "";
                for s in &all {
                    if s.note != last {
                        println!("{:<34} {}", s.name, s.note);
                        last = s.note;
                    } else {
                        println!("{}", s.name);
                    }
                }
                println!("\nExporters: `factum export sample generic-csv`.");
            }),
        );
    };
    let wanted = name.trim_end_matches(".sample");
    let Some(s) = all
        .iter()
        .find(|s| s.name == wanted || s.name.trim_end_matches(".toml") == wanted)
    else {
        return Err(
            Error::not_found("sample_not_found", format!("There is no sample `{name}`."))
                .hint("`factum config sample` lists them all."),
        );
    };
    let mut target = paths::config_dir().join(&s.name);
    let mut text = s.text.clone();
    if let Some(new) = as_lang {
        // A new language from one factum ships: the same file with the other code, not
        // commented out (every key is needed), ready to translate.
        let new = new.trim().to_lowercase();
        let from = factum_pdf::template_languages().into_iter().find(|l| {
            s.name == format!("template/i18n/{l}.toml")
                || s.name == format!("i18n/{l}.toml")
                || s.name.ends_with(&format!(".{l}.md"))
        });
        let (Some(from), true) = (from, new.len() == 2 && new.chars().all(|c| c.is_ascii_lowercase())) else {
            return Err(Error::invalid(
                "bad_sample_language",
                format!("`--new {new}` works with a language file (template/i18n/…, i18n/…, texts/reminder-…) and a two-letter code."),
            )
            .hint("factum help languages"));
        };
        let name = if s.name.ends_with(".md") {
            s.name.replace(&format!(".{from}.md"), &format!(".{new}.md"))
        } else {
            s.name
                .replace(&format!("/{from}.toml"), &format!("/{new}.toml"))
                .replace(&format!("i18n/{from}.toml"), &format!("i18n/{new}.toml"))
        };
        target = paths::config_dir().join(&name);
        if s.name.starts_with("template/i18n/") {
            text = factum_pdf::base_strings(from).unwrap_or_default().to_string();
        }
        text = format!(
            "# {new}: started from the {from} file by `factum config sample --new {new}`. Translate the values.
{text}"
        );
    }
    if s.name.starts_with("hooks/") {
        target = PathBuf::from(format!("{}.sample", target.display()));
    }
    if target.exists() {
        return Err(Error::conflict(
            "file_exists",
            format!("{} already exists; it was left as it is.", target.display()),
        )
        .hint("Edit it. The sample is only a starting point."));
    }
    if !crate::rehearsing() {
        std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&target, &text)?;
        if s.name.starts_with("hooks/") {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644))?;
        }
    }
    Ok(out.done(&json!({ "path": target, "what": s.note }), || {
        println!("{}", target.display())
    }))
}

// ───────────────────────────── check ─────────────────────────────

/// What `factum check` looks at beyond the core: `[pdf]`, the custom template and its
/// texts, and that hooks and exporters can be run.
pub fn check(cfg: Option<&factum_core::config::Config>) -> Vec<Problem> {
    let mut p = vec![];
    if let Some(cfg) = cfg {
        for (key, why) in cfg.pdf.problems() {
            p.push(Problem::warning(
                Warning::new(
                    "pdf_setting",
                    format!("[pdf] {key}: {why} The default is used instead."),
                )
                .hint("`factum config sample config.toml` shows every [pdf] key with what it accepts."),
                "config.toml [pdf]",
            ));
        }
    }
    for f in std::fs::read_dir(factum_pdf::user_template_dir().join("i18n"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = f.path();
        if path.extension().is_some_and(|e| e == "toml")
            && let Ok(src) = std::fs::read_to_string(&path)
            && let Err(e) = src.parse::<toml::Table>()
        {
            p.push(Problem::error(
                Error::invalid("template_texts", format!("Not valid TOML: {}", e.message()))
                    .hint("Until it is fixed, the PDF uses the package words for that language."),
                &path.display().to_string(),
            ));
        }
    }
    if let Some(mine) = factum_pdf::user_template() {
        let at = mine.display().to_string();
        let text = std::fs::read_to_string(&mine).unwrap_or_default();
        match std::fs::read_to_string(base_copy()) {
            Ok(base) if base != factum_pdf::TEMPLATE => p.push(Problem::warning(
                Warning::new(
                    "template_outdated",
                    format!(
                        "The package template changed since you ejected yours (yours: factum-template {}, package: {}).",
                        ejected_version(&text).map(|v| v.to_string()).unwrap_or("?".into()),
                        factum_pdf::TEMPLATE_VERSION
                    ),
                )
                .hint("`factum template diff` shows what changed; your AI can bring it into yours."),
                &at,
            )),
            Err(_) if ejected_version(&text).is_none_or(|v| v != factum_pdf::TEMPLATE_VERSION) => p.push(Problem::warning(
                Warning::new("template_unknown_base", "Your template does not say which package version it is based on.")
                    .hint("`factum template diff` compares it with the package one."),
                &at,
            )),
            _ => {}
        }
        p.extend(check_template_compiles(&at));
    }
    for (event, _) in EVENTS {
        for s in scripts(event) {
            if !is_executable(&s) {
                p.push(Problem::warning(
                    Warning::new(
                        "hook_not_executable",
                        "This hook is not executable, so it does not run.",
                    )
                    .hint(format!("chmod +x {}", s.display())),
                    &s.display().to_string(),
                ));
            }
        }
    }
    for f in std::fs::read_dir(hooks_dir()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if f.path().is_dir() && !EVENTS.iter().any(|e| format!("{}.d", e.0) == n) {
            p.push(Problem::warning(
                Warning::new(
                    "unknown_hook_event",
                    format!("`{n}` is not a hook event, so nothing in it runs."),
                )
                .hint(format!(
                    "Events: {}.",
                    EVENTS
                        .iter()
                        .map(|e| format!("{}.d", e.0))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
                &f.path().display().to_string(),
            ));
        }
    }
    for f in std::fs::read_dir(paths::config_dir().join("exporters"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = f.path();
        if path.is_file() && !path.to_string_lossy().ends_with(".sample") && !is_executable(&path) {
            p.push(Problem::warning(
                Warning::new("exporter_not_executable", "This exporter is not executable.")
                    .hint(format!("chmod +x {}", path.display())),
                &path.display().to_string(),
            ));
        }
    }
    p
}

/// Compiles the custom template with sample documents (from the demo data: reverse-charge
/// invoice, credit note, quote, foreign currency) and compares what it prints with what the
/// package template prints: if a mandatory field (VAT Directive, art. 226) is missing, it warns.
fn check_template_compiles(at: &str) -> Vec<Problem> {
    let mut p = vec![];
    let Ok(dir) = tempfile::tempdir() else {
        return p;
    };
    // The demo data, in a throwaway folder (demo::create only writes to `demo/`).
    let path = dir.path().join("demo").join("factum.db");
    if factum_core::demo::create(&path).is_err() {
        return p;
    }
    let Ok(db) = Db::open_existing(&path, Actor::System) else {
        return p;
    };
    let today = factum_core::today();
    let q = invoices::ListQuery {
        kind: Some("all".into()),
        limit: 500,
        ..Default::default()
    };
    let Ok(page) = invoices::list(&db.conn, &q, &today) else {
        return p;
    };
    let mut picked: Vec<invoices::InvoiceDoc> = vec![];
    let mut seen: Vec<String> = vec![];
    for r in page.items {
        let Ok((doc, _)) = invoices::build(&db.conn, r.internal_id, &today) else {
            continue;
        };
        if doc.status == invoices::Status::Draft {
            continue;
        }
        let tags = [
            format!("kind:{}", doc.kind),
            format!("treatment:{}", doc.treatment),
            format!("foreign:{}", doc.tax_currency.is_some()),
        ];
        if tags.iter().any(|t| !seen.contains(t)) {
            seen.extend(tags);
            picked.push(doc);
        }
    }
    // Invoices first: they are the best example of what is missing.
    picked.sort_by_key(|d| d.kind == "quote");
    let mut missing: std::collections::BTreeMap<String, String> = Default::default();
    for doc in picked {
        let mine = match factum_pdf::printed_fields(&doc) {
            Ok(f) => f,
            Err(e) => {
                p.push(Problem::error(
                    Error {
                        hint: Some(
                            "Issuing stops until it compiles (nothing is numbered). Fix it, or `factum template reset`.".into(),
                        ),
                        ..e
                    },
                    at,
                ));
                return p;
            }
        };
        let Ok(base) = factum_pdf::printed_fields_package(&doc) else {
            continue;
        };
        for f in base.iter().filter(|f| !mine.contains(f)) {
            missing.entry(f.clone()).or_insert_with(|| doc.id.clone());
        }
    }
    if !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(|(f, id)| format!("{f} (e.g. on {id})")).collect();
        p.push(Problem::warning(
            Warning::new(
                "template_field_missing",
                format!("Your template no longer prints what the law requires: {}.", list.join(", ")),
            )
            .hint("The VAT Directive (art. 226) requires them. Wrap what prints each one in field(\"<name>\", …), as the package template does; `factum template diff --mine` shows what you changed."),
            at,
        ));
    }
    p
}

// ───────────────────────────── config set / put ─────────────────────────────

/// A value as typed: a number, true/false, an array or inline table in TOML, or else text.
fn toml_value(raw: &str) -> toml_edit::Value {
    let t = raw.trim();
    if let Ok(v) = format!("x = {t}").parse::<toml_edit::DocumentMut>()
        && let Some(v) = v.get("x").and_then(|i| i.as_value())
    {
        return v.clone();
    }
    toml_edit::Value::from(t)
}

/// Whether the file, as it would be written, still loads. Returns its warnings.
fn validate(file: &str, path: &Path) -> Result<Vec<Warning>> {
    match file {
        "config.toml" => Ok(factum_core::config::Config::load_from(path)?.warnings),
        "agent.toml" => Ok(factum_core::policy::Policy::load()?.1),
        _ => {
            let src = std::fs::read_to_string(path)?;
            src.parse::<toml::Table>()
                .map_err(|e| Error::invalid("config_syntax", format!("{file}: {}", e.message())))?;
            Ok(vec![])
        }
    }
}

/// `factum config set`: one key of your config.toml, agent.toml or expense-categories.toml,
/// keeping comments and order. If the result does not load, the file is left as it was.
pub fn config_set(out: &mut Out, file: &str, key: &str, value: Option<&str>, unset: bool) -> Result<i32> {
    if !["config.toml", "agent.toml", "expense-categories.toml"].contains(&file) {
        return Err(
            Error::invalid("bad_file", format!("`{file}` cannot be changed with config set."))
                .field("file")
                .hint("config.toml, agent.toml or expense-categories.toml. Texts: factum config put texts/…"),
        );
    }
    if value.is_none() && !unset {
        return Err(
            Error::invalid("missing_value", "Give a value, or --unset to go back to the default.").field("value"),
        );
    }
    let path = paths::config_dir().join(file);
    // A file that exists but cannot be read (not UTF-8…) is an error: never start over and lose it.
    let before = match std::fs::read_to_string(&path) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(
                Error::invalid("config_unreadable", format!("{} cannot be read: {e}", path.display()))
                    .field(file.to_string())
                    .hint("Fix or move the file; factum does not overwrite it."),
            );
        }
    };
    // Categories replace the package list as a whole: start from it, so nothing disappears.
    let base = match (&before, file) {
        (Some(s), _) => s.clone(),
        (None, "expense-categories.toml") => paths::share_dir()
            .join("expense-categories.toml")
            .exists()
            .then(|| std::fs::read_to_string(paths::share_dir().join("expense-categories.toml")).ok())
            .flatten()
            .unwrap_or_else(|| factum_core::expenses::CATEGORIES.to_string()),
        (None, _) => String::new(),
    };
    let mut doc: toml_edit::DocumentMut = base.parse().map_err(|e: toml_edit::TomlError| {
        Error::invalid("config_syntax", format!("{file}: {e}")).field(file.to_string())
    })?;
    let parts = key_parts(key);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    if parts.is_empty() {
        return Err(Error::invalid("bad_key", "Give a key such as invoice.payment_days.").field("key"));
    }
    // agent.toml: only `confirm.<class>` or `confirm.commands.<command>` (a typo would be ignored
    // and leave the person thinking the agent asks when it does not).
    if file == "agent.toml" {
        const CLASSES: [&str; 7] = ["draft", "record", "issue", "delete", "batch", "config", "send"];
        let ok = match parts.as_slice() {
            ["confirm", class] => CLASSES.contains(class),
            ["confirm", "commands", cmd] => crate::surface::META.iter().any(|m| m.0 == *cmd),
            _ => false,
        };
        if !ok {
            return Err(
                Error::invalid("bad_key", format!("`{key}` is not a setting of agent.toml."))
                    .field("key")
                    .hint(format!(
                        "confirm.<class> ({}) or confirm.commands.\"<command>\"",
                        CLASSES.join(", ")
                    )),
            );
        }
    }
    let (last, tables) = parts.split_last().expect("not empty");
    let mut table = doc.as_table_mut();
    for t in tables {
        if !table.contains_key(t) {
            if unset {
                return Ok(out.done(&json!({ "file": path, "key": key, "unset": true }), || {
                    println!("{key} was not set")
                }));
            }
            table.insert(t, toml_edit::Item::Table(toml_edit::Table::new()));
        }
        table = table
            .get_mut(t)
            .and_then(|i| i.as_table_mut())
            .ok_or_else(|| Error::invalid("bad_key", format!("`{t}` in {key} is not a section.")).field("key"))?;
    }
    if !unset && table.get(last).is_some_and(|i| i.is_table() || i.is_array_of_tables()) {
        return Err(Error::invalid("bad_key", format!("`{key}` is a whole section, not one setting.")).field("key"));
    }
    if unset {
        table.remove(last);
    } else {
        table.insert(last, toml_edit::Item::Value(toml_value(value.unwrap_or_default())));
    }
    if !unset && let Some(allowed) = choices(file, &parts) {
        let v = value.unwrap_or_default().trim().trim_matches('"');
        if !allowed.contains(&v) {
            return Err(Error::invalid("bad_value", format!("`{v}` is not a value for {key}."))
                .field("value")
                .hint(format!("One of: {}", allowed.join(", "))));
        }
    }
    let header = if before.is_none() && file != "expense-categories.toml" {
        "# Your settings: only what differs from the defaults (`factum config show` for all).\n\
         # Written by factum (the window or `factum config set`); your comments are kept.\n\n"
    } else {
        ""
    };
    let unknown_before: Vec<String> = match file {
        "config.toml" => factum_core::config::Config::load_from(&path)
            .map(|l| {
                l.warnings
                    .into_iter()
                    .filter(|w| w.code == "unknown_config_key")
                    .map(|w| w.message)
                    .collect()
            })
            .unwrap_or_default(),
        _ => vec![],
    };
    // A rehearsal (--dry-run, or the preview when the agent must ask) writes nothing: it checks
    // the result on a copy.
    if crate::rehearsing() {
        if file == "config.toml" {
            let tmp = std::env::temp_dir().join(format!("factum-config-{}.toml", std::process::id()));
            std::fs::write(&tmp, format!("{header}{doc}"))?;
            let r = factum_core::config::Config::load_from(&tmp);
            let _ = std::fs::remove_file(&tmp);
            let w = r?.warnings;
            if let Some(bad) = w
                .iter()
                .find(|w| w.code == "unknown_config_key" && !unknown_before.contains(&w.message))
            {
                return Err(Error::invalid("bad_key", bad.message.clone()).field("key"));
            }
        }
        return Ok(out.done(
            &json!({ "file": path, "key": key, "value": if unset { Value::Null } else { json!(value) } }),
            || println!("{key} would be set ({})", path.display()),
        ));
    }
    std::fs::create_dir_all(paths::config_dir())?;
    std::fs::write(&path, format!("{header}{doc}"))?;
    match validate(file, &path) {
        Ok(w) => {
            // A key factum does not know (here or in a section name) is a typo: undo it.
            if let Some(bad) = w
                .iter()
                .find(|w| w.code == "unknown_config_key" && !unknown_before.contains(&w.message))
            {
                let msg = bad.message.clone();
                restore(&path, before.as_deref())?;
                return Err(Error::invalid("bad_key", msg)
                    .field("key")
                    .hint("`factum config show` lists the keys."));
            }
            out.warnings.extend(w);
        }
        Err(e) => {
            restore(&path, before.as_deref())?;
            return Err(e);
        }
    }
    let shown = if unset {
        "(default)".to_string()
    } else {
        value.unwrap_or_default().to_string()
    };
    Ok(out.done(
        &json!({ "file": path, "key": key, "value": if unset { Value::Null } else { json!(value) } }),
        || println!("{key} = {shown}  ({})", path.display()),
    ))
}

/// A dotted key, TOML style: `confirm.commands."payment add"` → [confirm, commands, payment add].
fn key_parts(key: &str) -> Vec<String> {
    let mut parts = vec![];
    let mut cur = String::new();
    let mut quoted: Option<char> = None;
    for c in key.chars() {
        match (quoted, c) {
            (None, '"' | '\'') => quoted = Some(c),
            (Some(q), c) if c == q => quoted = None,
            (None, '.') => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Settings with a fixed set of values (the rest are checked when the file loads).
fn choices(file: &str, parts: &[&str]) -> Option<&'static [&'static str]> {
    match (file, parts) {
        ("config.toml", ["pdf", "logo_position"]) => Some(&["left", "right"]),
        ("config.toml", ["pdf", "paper"]) => Some(&["a4", "us-letter"]),
        ("config.toml", ["series", _, "reset"]) => Some(&["yearly", "never"]),
        ("agent.toml", ["confirm", ..]) => Some(&["ask", "tell"]),
        _ => None,
    }
}

fn restore(path: &Path, before: Option<&str>) -> Result<()> {
    match before {
        Some(s) => std::fs::write(path, s)?,
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

fn text_name_ok(name: &str) -> Result<()> {
    let ok = name.starts_with("texts/") && name.ends_with(".md") && !name.contains("..") && !name[6..].contains('/');
    if ok {
        Ok(())
    } else {
        Err(
            Error::invalid("bad_file", format!("`{name}` is not one of your text files."))
                .field("name")
                .hint("texts/reminder-1.es.md, texts/reminder-2.de.md… (`factum help reminders`)"),
        )
    }
}

/// `factum config put`: one of your text files (reminders), whole; `--reset` removes yours.
pub fn config_put(out: &mut Out, name: &str, text: Option<&str>, reset: bool) -> Result<i32> {
    text_name_ok(name)?;
    let path = paths::config_dir().join(name);
    if reset {
        if !crate::rehearsing() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(out.done(&json!({ "file": path, "reset": true }), || {
            println!("Back to the package text: {name}")
        }));
    }
    let text = text.unwrap_or_default();
    if !text.lines().any(|l| l.starts_with("Subject:")) {
        return Err(Error::invalid("no_subject", "A reminder starts with a line `Subject: …`.").field("text"));
    }
    if crate::rehearsing() {
        return Ok(out.done(&json!({ "file": path }), || println!("Would save {}", path.display())));
    }
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let body = if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    std::fs::write(&path, body)?;
    Ok(out.done(&json!({ "file": path }), || println!("Saved {}", path.display())))
}

/// `factum config get`: the text in effect (yours, else the package's, else English).
pub fn config_get(out: &mut Out, name: &str) -> Result<i32> {
    text_name_ok(name)?;
    let mine = paths::config_dir().join(name);
    let package = paths::share_dir().join(name);
    let english = paths::share_dir().join(
        name.rsplitn(3, '.')
            .collect::<Vec<_>>()
            .get(2)
            .map(|stem| format!("{stem}.en.md"))
            .unwrap_or_default(),
    );
    let (text, from) = if let Ok(t) = std::fs::read_to_string(&mine) {
        (t, "yours")
    } else if let Ok(t) = std::fs::read_to_string(&package) {
        (t, "package")
    } else if let Some((_, t)) = factum_core::receivables::TEXTS
        .iter()
        .find(|(n, _)| format!("texts/{n}.md") == name)
    {
        // The texts are also inside factum: an older or partial package still has them.
        (t.to_string(), "package")
    } else if let Ok(t) = std::fs::read_to_string(&english) {
        (t, "english")
    } else {
        return Err(Error::not_found("no_text", format!("There is no text {name}.")).field("name"));
    };
    Ok(out.done(&json!({ "name": name, "text": text, "from": from }), || {
        print!("{text}")
    }))
}
