//! Preview and confirmation.
//!
//! Every command that writes has a class (`surface::META`). Depending on `agent.toml`, it is
//! done and reported ("tell") or asked about first ("ask"). Asking works like this:
//!
//! 1. The command is rehearsed on a **copy of the database** (the real one does not change) and
//!    its result is the preview.
//! 2. A **code** is derived from the command and the preview (`policy::confirmation_code`).
//! 3. An agent gets `needs_confirmation` with the preview and the code, and exits with 5.
//!    The person says "yes"; the agent repeats the same command with `--confirm <code>`.
//! 4. With `--confirm`, it is rehearsed again: if the code matches, it is done for real. If
//!    something changed (another number, another total), it is not done: exit 4 and a new preview.
//! 5. A person at the terminal sees the preview and answers `[y/N]`.
//!
//! `--dry-run` does only step 1, for any command that writes.

use crate::cli::Cli;
use crate::output::Out;
use crate::{actor, db_path, execute, surface};
use factum_core::policy::{self, Mode, Policy};
use factum_core::{Actor, Db, Error, Result, proposals};
use serde_json::{Value, json};
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

const WRITES: [&str; 6] = ["draft", "record", "issue", "delete", "config", "batch"];

/// `invoice issue` from the command line, skipping the global options.
pub fn command_path(raw: &[String]) -> String {
    let mut cmd = <Cli as clap::CommandFactory>::command();
    let Ok(m) = cmd.try_get_matches_from_mut(raw) else {
        return String::new();
    };
    let mut parts = vec![];
    let mut cur = &m;
    while let Some((name, sub)) = cur.subcommand() {
        parts.push(name.to_string());
        cur = sub;
    }
    parts.join(" ")
}

/// The command without what does not change what gets done: for the fingerprint and to repeat it.
fn significant_args(raw: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut skip = false;
    for a in raw.iter().skip(1) {
        if skip {
            skip = false;
            continue;
        }
        match a.as_str() {
            // Where the database lives does not change what gets done: this way the window can
            // confirm a proposal the agent made with --demo or --db.
            "--json" | "--dry-run" | "--demo" => {}
            "--confirm" | "--as" | "--db" => skip = true,
            x if x.starts_with("--confirm=") || x.starts_with("--as=") || x.starts_with("--db=") => {}
            x => out.push(x.to_string()),
        }
    }
    out
}

fn shell_quote(a: &str) -> String {
    if a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@".contains(c)) {
        a.to_string()
    } else {
        format!("'{}'", a.replace('\'', "'\\''"))
    }
}

/// Rehearses the command on a copy of the database. Returns its answer data and its warnings.
fn rehearse(cli: &Cli, print_human: bool) -> Result<(Value, Vec<factum_core::Warning>)> {
    let real = db_path(cli);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir: PathBuf = std::env::temp_dir().join(format!("factum-preview-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let scratch = dir.join("factum.db");
    if real.exists() {
        let db = Db::open_existing(&real, actor(cli))?;
        db.conn.execute("VACUUM INTO ?1", [scratch.to_string_lossy()])?;
        // The copy must not point at real files: rehearsing `invoice reopen` deletes the stored
        // PDF it points to. Without a path, the rehearsal works on its own files in `dir`.
        let copy = Db::open_existing(&scratch, actor(cli))?;
        copy.conn
            .execute("UPDATE invoices SET pdf = NULL WHERE pdf IS NOT NULL", [])?;
    }
    let mut c = cli.clone();
    c.db = Some(scratch);
    c.demo = false;
    c.dry_run = false;
    c.confirm = None;
    let mut o = Out::new(false);
    o.silent = !print_human;
    let was = crate::rehearsing();
    crate::set_rehearsing(true);
    let result = execute(&c, &mut o);
    crate::set_rehearsing(was);
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    Ok((o.last.unwrap_or(Value::Null), o.warnings))
}

fn summary(path: &str, preview: &Value) -> String {
    let id = preview
        .get("id")
        .or_else(|| preview.pointer("/invoice/id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let who = preview.pointer("/buyer/name").and_then(Value::as_str).unwrap_or("");
    let total = preview.pointer("/totals/payable").and_then(Value::as_str);
    let cur = preview.get("currency").and_then(Value::as_str).unwrap_or("");
    match total {
        Some(t) => format!("factum {path} → {id} · {who} · {t} {cur}"),
        None => format!("factum {path} {id}").trim().to_string(),
    }
}

/// Entry point: runs the command, or its preview, according to its class and the policy.
pub fn run(cli: &Cli, raw: &[String], out: &mut Out) -> Result<i32> {
    let path = command_path(raw);
    let class = surface::class_of(&path);
    let writes = WRITES.contains(&class);
    // Commands that handle --dry-run themselves (what they do outside the database cannot be rehearsed on a copy).
    const OWN_DRY_RUN: [&str; 1] = ["year close"];
    if OWN_DRY_RUN.contains(&path.as_str()) {
        return execute(cli, out);
    }
    if cli.dry_run && writes {
        let (preview, w) = rehearse(cli, !cli.json)?;
        out.warnings.extend(w);
        return Ok(out.status("preview", &preview, 0, || {
            println!("\n(preview only: nothing was changed)");
        }));
    }
    if !writes {
        return execute(cli, out);
    }
    let (policy, pw) = Policy::load()?;
    out.warnings.extend(pw);
    // In the window, what the person does rules, not agent.toml.
    let mode = if crate::from_window() {
        if ["issue", "delete", "batch"].contains(&class) {
            Mode::Ask
        } else {
            Mode::Tell
        }
    } else {
        policy.mode(&path, class)
    };
    if mode == Mode::Tell {
        return execute(cli, out);
    }

    // Ask for confirmation.
    let args = significant_args(raw);
    let person_at_terminal = actor(cli) == Actor::Human
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal()
        && !cli.json
        && cli.confirm.is_none();
    let (preview, w) = rehearse(cli, person_at_terminal || (!cli.json && cli.confirm.is_none()))?;
    let code = policy::confirmation_code(&args, &preview);

    if person_at_terminal {
        out.warnings.extend(w);
        out.print_warnings();
        out.warnings.clear();
        eprint!("\nDo it for real? [y/N] ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        if !matches!(line.trim().to_lowercase().as_str(), "y" | "yes") {
            eprintln!("Nothing was changed.");
            return Ok(0);
        }
        out.silent = true;
        let r = execute(cli, out)?;
        eprintln!("Done.");
        return Ok(r);
    }

    match &cli.confirm {
        None => {
            out.warnings.extend(w);
            // The command to confirm goes to the same database as the proposal (--demo, --db).
            let mut again: Vec<String> = vec!["factum".into()];
            if cli.demo {
                again.push("--demo".into());
            }
            if let Some(db) = &cli.db {
                again.push("--db".into());
                again.push(shell_quote(&db.to_string_lossy()));
            }
            again.extend(args.iter().map(|a| shell_quote(a)));
            again.push("--confirm".into());
            again.push(code.clone());
            if cli.json {
                again.push("--json".into());
            }
            let again = again.join(" ");
            if crate::from_window() {
                // The window shows its own dialog: this is not a pending agent proposal.
            } else if let Ok(db) = Db::open_existing(&db_path(cli), actor(cli)) {
                let _ = proposals::record(&db.conn, &code, &args, &summary(&path, &preview), &preview, actor(cli));
            }
            let data = json!({
                "command": path,
                "preview": preview,
                "confirm": code,
                "run_to_confirm": again,
                "instructions": "Show this preview to the person, with factum's figures as they are, and wait for an explicit yes in a new turn. Then run `run_to_confirm`. Never confirm in the same turn.",
            });
            Ok(out.status("needs_confirmation", &data, 5, || {
                println!("\nThis needs confirmation (nothing was changed yet). To do it:\n  {again}");
            }))
        }
        Some(given) if *given == code => {
            let r = execute(cli, out)?;
            if let Ok(db) = Db::open_existing(&db_path(cli), actor(cli)) {
                let _ = proposals::confirmed(&db.conn, &code, &args);
            }
            Ok(r)
        }
        Some(_) => Err(Error::conflict(
            "stale_confirmation",
            "Something changed since that preview (a number, a total…), so it was not done.",
        )
        .field("confirm")
        .hint("Run the same command without --confirm to see the new preview, show it to the person, and confirm that one.")),
    }
}
