//! `factum surface --json`: the CLI describes itself. Commands, flags, types and values come
//! from the same clap tree the parser uses; here we only add what clap does not know: the action
//! class and an example. A test requires every command to have its entry in `META`.

use clap::{Arg, ArgAction, Command, CommandFactory};
use serde_json::{Value, json};

pub const SCHEMA: &str = "factum.surface/1";

/// Action class (how risky it is) and an example, per command.
/// Classes: read = only reads · record = data (clients, catalogue) · config = your details and
/// settings · draft = drafts · delete = deletes a draft · issue = issues or reopens: touches the
/// numbering sequence · batch = many records at once (imports) · demo = only touches the demo
/// database · ui = opens the window.
pub const META: &[(&str, &str, &str)] = &[
    ("invoice list", "read", "factum invoice list --status overdue --json"),
    ("invoice show", "read", "factum invoice show 2026-045 --json"),
    (
        "invoice new",
        "draft",
        "factum invoice new --client nordlicht --period 2026-10 --json",
    ),
    (
        "invoice edit",
        "draft",
        "factum invoice edit D-52 --reference PO-2026-118 --json",
    ),
    (
        "invoice add-line",
        "draft",
        "factum invoice add-line D-52 --item frontend-development --quantity 32 --json",
    ),
    (
        "invoice edit-line",
        "draft",
        "factum invoice edit-line D-52 1 --quantity 30 --json",
    ),
    (
        "invoice remove-line",
        "draft",
        "factum invoice remove-line D-52 2 --json",
    ),
    ("invoice duplicate", "draft", "factum invoice duplicate 2026-045 --json"),
    ("invoice delete", "delete", "factum invoice delete D-52 --json"),
    ("invoice issue", "issue", "factum invoice issue D-52 --json"),
    ("invoice reopen", "issue", "factum invoice reopen 2026-045 --json"),
    (
        "invoice correct",
        "draft",
        "factum invoice correct 2026-045 --reason \"Wrong hours\" --json",
    ),
    (
        "invoice mark-sent",
        "record",
        "factum invoice mark-sent 2026-045 --json",
    ),
    (
        "invoice pdf",
        "read",
        "factum invoice pdf 2026-045 --out ~/Downloads --json",
    ),
    ("issuer show", "read", "factum issuer show --json"),
    (
        "issuer set",
        "config",
        "factum issuer set --name \"Mi Estudio SL\" --country ES --vat-id ESB12345678 --json",
    ),
    ("client list", "read", "factum client list --json"),
    ("client show", "read", "factum client show nordlicht --json"),
    (
        "client add",
        "record",
        "factum client add --name \"Nordlicht GmbH\" --country DE --vat-id DE298451773 --json",
    ),
    (
        "client edit",
        "record",
        "factum client edit nordlicht --payment-days 14 --json",
    ),
    ("client archive", "record", "factum client archive nordlicht --json"),
    ("client restore", "record", "factum client restore nordlicht --json"),
    ("item list", "read", "factum item list --json"),
    (
        "item add",
        "record",
        "factum item add --name \"Frontend development\" --price 85 --unit HUR --json",
    ),
    (
        "item edit",
        "record",
        "factum item edit frontend-development --price 90 --json",
    ),
    (
        "item archive",
        "record",
        "factum item archive frontend-development --json",
    ),
    (
        "item restore",
        "record",
        "factum item restore frontend-development --json",
    ),
    (
        "payment add",
        "record",
        "factum payment add 2026-045 --ref \"TRF 88231\" --json",
    ),
    ("payment list", "read", "factum payment list --since 2026-10-01 --json"),
    ("payment remove", "delete", "factum payment remove P-12 --json"),
    ("quote list", "read", "factum quote list --json"),
    ("quote show", "read", "factum quote show P-2026-011 --json"),
    ("quote new", "draft", "factum quote new --client fjord --json"),
    (
        "quote edit",
        "draft",
        "factum quote edit D-60 --notes \"Valid for 30 days\" --json",
    ),
    (
        "quote add-line",
        "draft",
        "factum quote add-line D-60 --name \"Migration plan\" --quantity 60 --price 110 --json",
    ),
    ("expense categories", "read", "factum expense categories --json"),
    ("proposal list", "read", "factum proposal list --json"),
    ("proposal dismiss", "record", "factum proposal dismiss 3f9a1c --json"),
    ("series list", "read", "factum series list --json"),
    ("series set", "config", "factum series set invoice --next 15 --json"),
    ("issuer preview", "read", "factum issuer preview --json"),
    (
        "quote edit-line",
        "draft",
        "factum quote edit-line D-60 1 --price 120 --json",
    ),
    ("quote remove-line", "draft", "factum quote remove-line D-60 1 --json"),
    ("quote issue", "issue", "factum quote issue D-60 --json"),
    ("quote pdf", "read", "factum quote pdf P-2026-012 --json"),
    ("quote accept", "record", "factum quote accept P-2026-011 --json"),
    ("quote reject", "record", "factum quote reject P-2026-011 --json"),
    ("quote convert", "draft", "factum quote convert P-2026-010 --json"),
    ("quote delete", "delete", "factum quote delete D-60 --json"),
    (
        "import invoices",
        "batch",
        "factum import invoices --file history.json --json",
    ),
    (
        "recurring add",
        "record",
        "factum recurring add --from 2026-045 --every month --json",
    ),
    ("recurring list", "read", "factum recurring list --json"),
    ("recurring due", "read", "factum recurring due --json"),
    ("recurring run", "draft", "factum recurring run --json"),
    ("recurring remove", "record", "factum recurring remove R-1 --json"),
    (
        "time add",
        "record",
        "factum time add --client fjord --hours 2.5 --project \"Payments API\" --rate 110 --json",
    ),
    ("time import", "batch", "factum time import --file toggl.json --json"),
    ("time list", "read", "factum time list --unbilled --json"),
    ("time delete", "delete", "factum time delete T-12 --json"),
    ("year close", "record", "factum year close 2026 --dry-run --json"),
    ("report aging", "read", "factum report aging --overdue --json"),
    ("report period", "read", "factum report period 2026-Q4 --json"),
    ("report ecsl", "read", "factum report ecsl 2026-Q4 --json"),
    (
        "expense add",
        "record",
        "factum expense add --supplier \"Nordhost GmbH\" --vat-id DE999999901 --total 38.90 --attach receipt.pdf --json",
    ),
    (
        "expense import",
        "batch",
        "factum expense import --file batch.json --json",
    ),
    (
        "expense edit",
        "record",
        "factum expense edit E-69 --category hosting --json",
    ),
    ("expense show", "read", "factum expense show E-69 --json"),
    (
        "expense list",
        "read",
        "factum expense list --period 2026-Q4 --no-attachment --json",
    ),
    (
        "expense attach",
        "record",
        "factum expense attach E-69 receipt.pdf --json",
    ),
    ("expense delete", "delete", "factum expense delete E-69 --json"),
    (
        "export period",
        "read",
        "factum export period 2026-Q4 --out ~/Documents/Q4-2026.zip --json",
    ),
    (
        "export run",
        "read",
        "factum export run generic-csv --period 2026-Q4 --out q4.csv --json",
    ),
    ("export sample", "config", "factum export sample generic-csv --json"),
    ("export list", "read", "factum export list --json"),
    ("reminder template", "read", "factum reminder template 2026-031 --json"),
    (
        "reminder log",
        "record",
        "factum reminder log 2026-031 --level 2 --via email --json",
    ),
    ("log", "read", "factum log --actor agent --limit 20 --json"),
    ("demo", "demo", "factum demo --json"),
    ("open", "ui", "factum open 2026-045"),
    ("config path", "read", "factum config path --json"),
    ("config show", "read", "factum config show --json"),
    (
        "config set",
        "config",
        "factum config set invoice.payment_days 15 --json",
    ),
    ("config get", "read", "factum config get texts/reminder-1.es.md --json"),
    (
        "config put",
        "config",
        "factum config put texts/reminder-1.es.md --text \"Subject: …\" --json",
    ),
    ("check", "read", "factum check --json"),
    (
        "config sample",
        "config",
        "factum config sample taxes.d/mentions.toml --json",
    ),
    ("template path", "read", "factum template path --json"),
    ("template eject", "config", "factum template eject --json"),
    ("template diff", "read", "factum template diff --json"),
    ("template reset", "config", "factum template reset --json"),
    ("hook list", "read", "factum hook list --json"),
    ("hook test", "config", "factum hook test invoice-issued 2026-045 --json"),
    ("skill show", "read", "factum skill --json"),
    ("skill install", "config", "factum skill install --json"),
    ("skill status", "read", "factum skill status --json"),
    ("skill uninstall", "config", "factum skill uninstall --json"),
    ("surface", "read", "factum surface --json"),
    ("help", "read", "factum help exit-codes"),
    ("version", "read", "factum version --json"),
];

/// The class of a command (`"invoice issue"` → `"issue"`). Unlisted ones are `read`.
pub fn class_of(path: &str) -> &'static str {
    META.iter().find(|m| m.0 == path).map(|m| m.1).unwrap_or("read")
}

pub const EXIT_CODES: &[(i32, &str, &str, &str)] = &[
    (0, "ok", "Done (also a preview).", "Read `status` and `data`."),
    (1, "internal", "Unexpected error.", "Report it; do not retry in a loop."),
    (
        2,
        "invalid",
        "Bad usage or input (missing flag, invalid value).",
        "Fix it using `field` and `hint`.",
    ),
    (
        3,
        "not_found",
        "Not found or ambiguous.",
        "Pick from `candidates` or ask the person.",
    ),
    (
        4,
        "conflict",
        "The current state does not allow it.",
        "Re-read and preview again; never force.",
    ),
    (
        5,
        "needs_confirmation",
        "The person must confirm first.",
        "Show the preview, wait for an explicit yes, then run `run_to_confirm`.",
    ),
];

fn arg_json(a: &Arg) -> Value {
    let takes_value = matches!(a.get_action(), ArgAction::Set | ArgAction::Append);
    let values: Vec<String> = a
        .get_possible_values()
        .iter()
        .map(|v| v.get_name().to_string())
        .collect();
    let defaults: Vec<String> = a
        .get_default_values()
        .iter()
        .map(|v| v.to_string_lossy().into_owned())
        .collect();
    json!({
        "name": a.get_id().as_str(),
        "flag": a.get_long().map(|l| format!("--{l}")),
        "positional": a.is_positional(),
        "takes_value": takes_value || a.is_positional(),
        "value_name": a.get_value_names().and_then(|v| v.first()).map(|s| s.to_string()),
        "required": a.is_required_set(),
        "repeatable": matches!(a.get_action(), ArgAction::Append) || a.get_num_args().is_some_and(|n| n.max_values() > 1),
        "values": values,
        "default": defaults.first(),
        "help": a.get_help().map(|h| h.to_string()),
    })
}

fn is_builtin(a: &Arg) -> bool {
    matches!(a.get_id().as_str(), "help" | "version")
}

/// The leaf commands (the ones that run), with their path: `["invoice", "list"]`.
pub fn leaves(cmd: &Command) -> Vec<(String, Command)> {
    fn walk(prefix: &str, c: &Command, out: &mut Vec<(String, Command)>) {
        for sub in c.get_subcommands() {
            let path = if prefix.is_empty() {
                sub.get_name().to_string()
            } else {
                format!("{prefix} {}", sub.get_name())
            };
            if sub.has_subcommands() {
                walk(&path, sub, out);
            } else {
                out.push((path, sub.clone()));
            }
        }
    }
    let mut out = vec![];
    walk("", cmd, &mut out);
    out
}

pub fn build() -> Value {
    let mut root = crate::cli::Cli::command();
    root.build();
    let globals: Vec<Value> = root
        .get_arguments()
        .filter(|a| a.is_global_set() && !is_builtin(a))
        .map(arg_json)
        .collect();
    let commands: Vec<Value> = leaves(&root)
        .into_iter()
        .map(|(path, c)| {
            let (class, example) = META
                .iter()
                .find(|m| m.0 == path)
                .map(|m| (m.1, m.2))
                .unwrap_or(("unknown", ""));
            let args: Vec<Value> = c
                .get_arguments()
                .filter(|a| !a.is_global_set() && !is_builtin(a))
                .map(arg_json)
                .collect();
            json!({
                "command": path,
                "about": c.get_about().map(|s| s.to_string()),
                "class": class,
                "args": args,
                "example": example,
            })
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "version": factum_core::VERSION,
        "usage": "factum [global flags] <command> [args]",
        "global_flags": globals,
        "commands": commands,
        "exit_codes": EXIT_CODES.iter().map(|(code, name, meaning, agent)| json!({
            "code": code, "name": name, "meaning": meaning, "agent_should": agent
        })).collect::<Vec<_>>(),
        "envelope": {
            "success": {"ok": true, "status": "done", "data": "…", "warnings": [{"code": "…", "message": "…", "hint": "…"}]},
            "error": {"ok": false, "error": {"code": "…", "message": "…", "field": "…", "hint": "…", "candidates": [{"id": "…", "name": "…"}]}}
        },
        "formats": {
            "amounts": "decimal strings with the currency next to them: \"1210.00\"",
            "dates": "ISO 8601: 2026-11-30",
            "invoice_ids": "2026-045 for issued invoices, D-52 for drafts",
            "invoice_schema": factum_core::invoices::INVOICE_SCHEMA
        },
        "help_topics": crate::help::TOPICS.iter().map(|t| t.0).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_meta_and_back() {
        let root = crate::cli::Cli::command();
        let paths: Vec<String> = leaves(&root).into_iter().map(|(p, _)| p).collect();
        for p in &paths {
            assert!(META.iter().any(|m| m.0 == p), "missing META for `{p}`");
        }
        for m in META {
            assert!(paths.iter().any(|p| p == m.0), "extra META entry: `{}`", m.0);
        }
    }

    /// The skill and the help must not cite commands that do not exist. Only looks at code:
    /// indented lines and text between `backticks`.
    #[test]
    fn docs_only_cite_real_commands() {
        let docs: Vec<(&str, &str)> = crate::skill_cmd::FILES
            .iter()
            .copied()
            .chain(crate::help::TOPICS.iter().copied())
            .collect();
        let is_path = |p: &str| META.iter().any(|m| m.0 == p);
        let mut checked = 0;
        for (name, text) in docs {
            let mut code: Vec<String> = vec![];
            for line in text.lines() {
                if line.starts_with("    ") {
                    code.push(line.to_string());
                } else {
                    code.extend(line.split('`').skip(1).step_by(2).map(str::to_string));
                }
            }
            for seg in code {
                for (i, _) in seg.match_indices("factum ") {
                    if i > 0 && !seg[..i].ends_with([' ', '(', '"', '$']) {
                        continue;
                    }
                    let words: Vec<String> = seg[i + 7..]
                        .split_whitespace()
                        .take(2)
                        .map(|w| {
                            w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                                .to_string()
                        })
                        .collect();
                    let Some(w1) = words.first() else { continue };
                    if w1.starts_with('-') || w1.is_empty() {
                        continue;
                    }
                    let w2 = words.get(1).cloned().unwrap_or_default();
                    let ok = is_path(&format!("{w1} {w2}")) || is_path(w1) || w1 == "skill";
                    assert!(ok, "{name}: `factum {w1} {w2}` is not a factum command");
                    checked += 1;
                }
            }
        }
        assert!(checked > 40, "only {checked} citations were checked");
    }

    #[test]
    fn clap_tree_is_valid() {
        crate::cli::Cli::command().debug_assert();
    }
}
