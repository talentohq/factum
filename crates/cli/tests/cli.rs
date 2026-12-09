//! The real CLI, the way an agent uses it: the binary, with `--json`, on demo data.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        Env {
            dir: tempfile::tempdir().unwrap(),
        }
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_factum"));
        c.args(args)
            .env("FACTUM_DATA_DIR", self.dir.path().join("data"))
            .env("FACTUM_CONFIG_DIR", self.dir.path().join("config"))
            .env("FACTUM_TODAY", "2026-11-12")
            .env("FACTUM_APP", "/nonexistent/factum-app")
            .env_remove("FACTUM_DB")
            .env_remove("FACTUM_DEMO")
            .env_remove("FACTUM_ACTOR")
            .env("LANG", "C");
        c
    }
    /// Runs and returns (exit code, JSON envelope, stderr).
    fn json(&self, args: &[&str]) -> (i32, Value, String) {
        let mut all = args.to_vec();
        all.push("--json");
        let o = self.cmd(&all).output().unwrap();
        let stdout = String::from_utf8(o.stdout).unwrap();
        let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {stdout}"));
        (o.status.code().unwrap(), v, String::from_utf8(o.stderr).unwrap())
    }
    /// Like an obedient agent: if the command asks for confirmation, confirms it with its code.
    fn confirmed(&self, args: &[&str]) -> (i32, Value, String) {
        let (code, v, e) = self.json(args);
        if code != 5 {
            return (code, v, e);
        }
        assert_eq!(v["status"], "needs_confirmation");
        let c = v["data"]["confirm"].as_str().unwrap().to_string();
        let mut again = args.to_vec();
        again.extend(["--confirm", c.as_str()]);
        self.json(&again)
    }
    fn config(&self, toml: &str) {
        let p = self.dir.path().join("config");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("config.toml"), toml).unwrap();
    }
}

#[test]
fn demo_then_list_and_show() {
    let env = Env::new();
    let (code, v, _) = env.json(&["demo"]);
    assert_eq!(code, 0);
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["demo"]["invoices"], 12);
    assert!(Path::new(v["data"]["demo"]["database"].as_str().unwrap()).ends_with("data/demo/factum.db"));

    let (code, v, _) = env.json(&["--demo", "invoice", "list", "--status", "overdue"]);
    assert_eq!(code, 0);
    assert_eq!(v["status"], "done");
    let ids: Vec<&str> = v["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["2026-044", "2026-036", "2026-031"]);
    assert_eq!(v["data"]["items"][1]["outstanding"], "1000.00");

    let (code, v, _) = env.json(&["--demo", "invoice", "show", "2026-045"]);
    assert_eq!(code, 0);
    let d = &v["data"];
    assert_eq!(d["schema"], "factum.invoice/1");
    assert_eq!(d["totals"]["gross"], "1210.00");
    assert_eq!(d["tax_breakdown"][0]["amount"], "210.00");
    assert_eq!(d["buyer"]["slug"], "casaverde");
}

#[test]
fn envelope_keys_come_in_order() {
    let env = Env::new();
    let o = env.cmd(&["version", "--json"]).output().unwrap();
    let s = String::from_utf8(o.stdout).unwrap();
    assert!(s.trim_start().starts_with("{\n  \"ok\": true"), "{s}");
}

#[test]
fn not_found_has_candidates_and_exit_3() {
    let env = Env::new();
    env.json(&["demo"]);
    let (code, v, stderr) = env.json(&["--demo", "invoice", "show", "2026-04"]);
    assert_eq!(code, 3);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "invoice_not_found");
    assert!(!v["error"]["candidates"].as_array().unwrap().is_empty());
    assert!(stderr.starts_with("factum: "), "one readable line on stderr");
}

#[test]
fn usage_errors_are_json_with_exit_2() {
    let env = Env::new();
    let (code, v, _) = env.json(&["invoice", "list", "--status", "nope"]);
    assert_eq!(code, 2);
    assert_eq!(v["error"]["code"], "usage");
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("overdue"),
        "lists the valid values"
    );
    let (code, v, _) = env.json(&["invoice", "frobnicate"]);
    assert_eq!(code, 2);
    assert_eq!(v["ok"], false);
}

#[test]
fn no_database_points_to_demo() {
    let env = Env::new();
    let (code, v, _) = env.json(&["invoice", "list"]);
    assert_eq!(code, 3);
    assert_eq!(v["error"]["code"], "no_database");
    assert!(v["error"]["hint"].as_str().unwrap().contains("factum demo"));
}

#[test]
fn demo_flag_makes_the_sample_data_the_first_time() {
    let env = Env::new();
    let (code, v, _) = env.json(&["--demo", "invoice", "list"]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["items"].as_array().unwrap().len() > 3);
    assert_eq!(v["warnings"][0]["code"], "demo_created");
    // The second time it is just used.
    let (_, v, _) = env.json(&["--demo", "invoice", "list"]);
    assert!(
        v["warnings"]
            .as_array()
            .is_none_or(|w| w.iter().all(|x| x["code"] != "demo_created"))
    );
    // The real database is still not there.
    let (code, ..) = env.json(&["invoice", "list"]);
    assert_eq!(code, 3);
}

#[test]
fn config_warns_without_blocking() {
    let env = Env::new();
    env.json(&["demo"]);
    env.config("[invoice]\npayment_dayz = 10\n");
    let (code, v, _) = env.json(&["--demo", "invoice", "list"]);
    assert_eq!(code, 0);
    assert_eq!(v["warnings"][0]["code"], "unknown_config_key");
    let (_, v, _) = env.json(&["config", "show"]);
    assert_eq!(v["data"]["config"]["invoice"]["payment_days"], 30);
    env.config("[invoice]\npayment_days = \"soon\"\n");
    let (code, v, _) = env.json(&["config", "show"]);
    assert_eq!(code, 2);
    assert_eq!(v["error"]["code"], "config_value");
}

#[test]
fn config_set_keeps_comments_and_refuses_bad_values() {
    let env = Env::new();
    env.config("# my note\n[invoice]\npayment_days = 30 # thirty\n");
    let (code, _, _) = env.json(&["config", "set", "invoice.payment_days", "15"]);
    assert_eq!(code, 0);
    let (code, v, _) = env.json(&["config", "set", "pdf.logo_position", "diagonal"]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("bad_value")));
    let (code, v, _) = env.json(&["config", "set", "invoice.paymnet_days", "15"]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("bad_key")));
    let (code, v, _) = env.json(&["config", "set", "invoice.payment_days", "\"many\""]);
    assert_eq!(code, 2, "{v}");
    let file = std::fs::read_to_string(env.dir.path().join("config/config.toml")).unwrap();
    assert!(
        file.contains("# my note") && file.contains("payment_days = 15"),
        "{file}"
    );
    let (_, v, _) = env.json(&["config", "show"]);
    assert_eq!(v["data"]["config"]["invoice"]["payment_days"], 15);
    let (code, _, _) = env.json(&["config", "set", "invoice.payment_days", "--unset"]);
    assert_eq!(code, 0);
    let (_, v, _) = env.json(&["config", "show"]);
    assert_eq!(v["data"]["config"]["invoice"]["payment_days"], 30);
    // A rehearsal writes nothing.
    let (code, v, _) = env.json(&["config", "set", "invoice.payment_days", "45", "--dry-run"]);
    assert_eq!((code, v["status"].as_str()), (0, Some("preview")));
    let (_, v, _) = env.json(&["config", "show"]);
    assert_eq!(
        v["data"]["config"]["invoice"]["payment_days"], 30,
        "--dry-run must not write"
    );
    env.json(&[
        "config",
        "put",
        "texts/reminder-1.es.md",
        "--text",
        "Subject: x",
        "--dry-run",
    ]);
    assert!(!env.dir.path().join("config/texts/reminder-1.es.md").exists());
    // A typo in a section is refused; agent.toml only takes known keys; a section is not a value.
    let (code, _, _) = env.json(&["config", "set", "invoce.payment_days", "3"]);
    assert_eq!(code, 2);
    let (code, _, _) = env.json(&["config", "set", "confirm.isue", "tell", "--file", "agent.toml"]);
    assert_eq!(code, 2);
    let (code, _, _) = env.json(&["config", "set", "invoice", "3"]);
    assert_eq!(code, 2);
    let (code, _, _) = env.json(&["config", "set", "pdf.paper", "us-letter"]);
    assert_eq!(code, 0);
    // Quoted parts of a key, TOML style.
    let (code, _, _) = env.json(&[
        "config",
        "set",
        "confirm.commands.\"payment add\"",
        "ask",
        "--file",
        "agent.toml",
    ]);
    assert_eq!(code, 0);
    let agent = std::fs::read_to_string(env.dir.path().join("config/agent.toml")).unwrap();
    assert!(agent.contains("\"payment add\" = \"ask\""), "{agent}");
    // Categories start from the package list: adding one keeps the rest.
    env.json(&["issuer", "set", "--name", "Mi Estudio SL", "--country", "ES"]);
    env.json(&[
        "config",
        "set",
        "pets.en",
        "Pet food",
        "--file",
        "expense-categories.toml",
    ]);
    let (_, v, _) = env.json(&["expense", "categories"]);
    let keys: Vec<&str> = v["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&"pets") && keys.contains(&"software"), "{keys:?}");
}

#[test]
fn surface_describes_every_command() {
    let env = Env::new();
    let (code, v, _) = env.json(&["surface"]);
    assert_eq!(code, 0);
    let s = &v["data"];
    assert_eq!(s["schema"], "factum.surface/1");
    let cmds: Vec<&str> = s["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["command"].as_str().unwrap())
        .collect();
    for c in [
        "invoice list",
        "invoice show",
        "log",
        "demo",
        "open",
        "surface",
        "help",
        "version",
    ] {
        assert!(cmds.contains(&c), "missing {c}");
    }
    let list = s["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["command"] == "invoice list")
        .unwrap();
    let status = list["args"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "status")
        .unwrap();
    assert!(status["values"].as_array().unwrap().iter().any(|x| x == "overdue"));
    assert!(
        s["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["class"] != "unknown")
    );
    assert_eq!(s["exit_codes"].as_array().unwrap().len(), 6);
    assert!(
        s["global_flags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["flag"] == "--json")
    );
}

#[test]
fn help_topics_and_commands() {
    let env = Env::new();
    let (_, v, _) = env.json(&["help", "exit-codes"]);
    assert!(v["data"]["text"].as_str().unwrap().contains("never force"));
    let (_, v, _) = env.json(&["help", "invoice", "list"]);
    assert!(v["data"]["text"].as_str().unwrap().contains("--status"));
    let (code, _, _) = env.json(&["help", "nonsense"]);
    assert_eq!(code, 3);
}

#[test]
fn log_records_the_actor() {
    let env = Env::new();
    env.json(&["demo"]);
    let (_, v, _) = env.json(&["--demo", "log", "--actor", "system"]);
    assert_eq!(v["data"]["items"][0]["action"], "demo.create");
    // The demo data comes with a history that includes your agent's actions; one more shows up.
    let agent = |env: &Env| {
        env.json(&["--demo", "log", "--actor", "agent"]).1["data"]["items"]
            .as_array()
            .unwrap()
            .len()
    };
    let before = agent(&env);
    env.json(&[
        "--demo",
        "--as",
        "agent",
        "client",
        "edit",
        "fjord",
        "--email",
        "ap@fjord.se",
    ]);
    assert_eq!(agent(&env), before + 1);
    // What can be undone comes with its reverse command.
    let (_, v, _) = env.json(&["--demo", "log", "--actor", "agent"]);
    let undo: Vec<_> = v["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e.get("undo"))
        .collect();
    assert!(
        undo.iter()
            .any(|u| *u == &serde_json::json!(["invoice", "delete", "D-52"])),
        "{undo:?}"
    );
    assert!(
        undo.iter()
            .any(|u| *u == &serde_json::json!(["expense", "delete", "E-69"])),
        "{undo:?}"
    );
    // And the proposal waiting for your yes can be dismissed.
    let (_, v, _) = env.json(&["--demo", "proposal", "list"]);
    let code = v["data"]["items"][0]["code"].as_str().unwrap().to_string();
    env.json(&["--demo", "proposal", "dismiss", &code]);
    let (_, v, _) = env.json(&["--demo", "proposal", "list"]);
    assert_eq!(v["data"]["items"].as_array().unwrap().len(), 0);
}

#[test]
fn open_without_window_says_how_to_get_it() {
    let env = Env::new();
    let (code, v, _) = env.json(&["open"]);
    assert_eq!(code, 3);
    assert_eq!(v["error"]["code"], "app_not_found");
}

#[test]
fn cli_does_not_link_qt() {
    let o = Command::new("ldd").arg(env!("CARGO_BIN_EXE_factum")).output();
    if let Ok(o) = o {
        assert!(
            !String::from_utf8_lossy(&o.stdout).contains("libQt"),
            "the CLI must not depend on Qt"
        );
    }
}

#[test]
fn issuer_clients_and_catalogue() {
    let env = Env::new();
    // With no issuer, the database is created on the first `issuer set`.
    let (code, v, _) = env.json(&[
        "issuer",
        "set",
        "--name",
        "Mi Estudio SL",
        "--country",
        "es",
        "--vat-id",
        "esb 12345678",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["issuer"]["vat_id"], "ESB12345678");
    assert_eq!(v["data"]["issuer"]["country"], "ES");
    let warn: Vec<&str> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["code"].as_str().unwrap())
        .collect();
    assert!(warn.contains(&"issuer_no_address") && warn.contains(&"issuer_no_iban"));

    let (code, v, _) = env.json(&[
        "client",
        "add",
        "--name",
        "Nordlicht GmbH",
        "--country",
        "DE",
        "--vat-id",
        "DE298451773",
    ]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["client"]["slug"], "nordlicht");
    assert_eq!(v["data"]["client"]["treatment_in_effect"], "eu-b2b-services");
    let (_, v, _) = env.json(&["client", "add", "--name", "Halden & Co Ltd", "--country", "GB"]);
    assert_eq!(v["data"]["client"]["treatment_in_effect"], "outside-scope");
    assert_eq!(v["data"]["client"]["currency"], "GBP");
    // Set the tax treatment by hand and go back to the suggested one.
    let (_, v, _) = env.json(&["client", "edit", "nordlicht", "--treatment", "domestic"]);
    assert_eq!(v["data"]["client"]["treatment"], "domestic");
    let (_, v, _) = env.json(&["client", "edit", "nordlicht", "--treatment", "auto"]);
    assert_eq!(v["data"]["client"]["treatment_in_effect"], "eu-b2b-services");
    // Ambiguous → candidates and exit 3.
    let (code, v, _) = env.json(&["client", "show", "l"]);
    assert_eq!((code, v["error"]["code"].as_str()), (3, Some("ambiguous")));
    // Archiving does not delete it.
    env.json(&["client", "archive", "halden"]);
    let (_, v, _) = env.json(&["client", "list"]);
    assert_eq!(v["data"]["items"].as_array().unwrap().len(), 1);
    let (_, v, _) = env.json(&["client", "list", "--all"]);
    assert_eq!(v["data"]["items"].as_array().unwrap().len(), 2);

    let (code, v, _) = env.json(&[
        "item",
        "add",
        "--name",
        "Frontend development",
        "--price",
        "85",
        "--unit",
        "HUR",
    ]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["item"]["unit_price"], "85.00");
    let (code, v, _) = env.json(&["item", "add", "--name", "X", "--price", "1", "--rate", "luxury"]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("unknown_rate")));

    // Everything stays in the history, with who did it.
    let (_, v, _) = env.json(&["log", "--actor", "agent"]);
    let actions: Vec<&str> = v["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert!(
        actions.contains(&"issuer.create") && actions.contains(&"client.archive") && actions.contains(&"item.create")
    );
}

#[test]
fn drafts_by_flags_and_json() {
    let env = Env::new();
    env.json(&[
        "issuer",
        "set",
        "--name",
        "Mi Estudio SL",
        "--country",
        "ES",
        "--vat-id",
        "ESB12345678",
        "--withholding",
        "IRPF:pro",
    ]);
    env.json(&[
        "client",
        "add",
        "--name",
        "Casa Verde SL",
        "--country",
        "ES",
        "--vat-id",
        "ESB46213587",
    ]);
    let (code, v, _) = env.json(&["invoice", "new", "--client", "casa", "--period", "2026-10"]);
    assert_eq!(code, 0, "{v}");
    let id = v["data"]["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("D-"));
    assert_eq!(v["data"]["language"], "es");
    let (_, v, _) = env.json(&[
        "invoice",
        "add-line",
        &id,
        "--name",
        "Mantenimiento web",
        "--price",
        "1000",
    ]);
    assert_eq!(v["data"]["totals"]["payable"], "1060.00");
    // Via JSON on stdin.
    let mut c = env.cmd(&["invoice", "new", "--file", "-", "--json"]);
    c.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"client":"casa-verde","withholding":"","lines":[{"name":"Hosting","unit_price":"10","quantity":"12"}]}"#)
        .unwrap();
    let o = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["data"]["totals"]["gross"], "145.20");
    assert!(v["data"]["withholding"].is_null());
    // JSON with a misspelled field: a clear error, not ignored.
    let mut c = env.cmd(&["invoice", "new", "--file", "-", "--json"]);
    c.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"client":"casa-verde","lines":[{"nmae":"x"}]}"#)
        .unwrap();
    let o = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(
        (o.status.code(), v["error"]["code"].as_str()),
        (Some(2), Some("bad_draft_json"))
    );
    // Duplicate and delete.
    let (_, v, _) = env.json(&["invoice", "duplicate", &id]);
    assert_eq!(v["data"]["period"]["start"], "2026-11-01");
    let copy = v["data"]["id"].as_str().unwrap().to_string();
    let (code, _, _) = env.confirmed(&["invoice", "delete", &copy]);
    assert_eq!(code, 0);
    let (code, v, _) = env.json(&["invoice", "show", &copy]);
    assert_eq!((code, v["error"]["code"].as_str()), (3, Some("invoice_not_found")));
}

#[test]
fn issue_reopen_correct_by_cli() {
    let env = Env::new();
    env.config("[series.invoice]\nstart = 15\n");
    env.json(&[
        "issuer",
        "set",
        "--name",
        "Mi Estudio SL",
        "--country",
        "ES",
        "--vat-id",
        "ESB12345678",
        "--address",
        "Calle 1",
        "--city",
        "Madrid",
    ]);
    env.json(&[
        "client",
        "add",
        "--name",
        "Nordlicht GmbH",
        "--country",
        "DE",
        "--vat-id",
        "DE298451773",
        "--address",
        "Str 1",
        "--city",
        "Hamburg",
    ]);
    let (_, v, _) = env.json(&["invoice", "new", "--client", "nordlicht"]);
    let d = v["data"]["id"].as_str().unwrap().to_string();
    // No lines, no issuing: exit 2 and the reason.
    let (code, v, _) = env.confirmed(&["invoice", "issue", &d]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("cannot_issue")));
    env.json(&["invoice", "add-line", &d, "--name", "Work", "--price", "100"]);
    let (code, v, _) = env.confirmed(&["invoice", "issue", &d]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["number"], "2026-015");
    assert_eq!(v["data"]["status"], "issued");
    assert_eq!(v["data"]["mentions"][0]["reviewed"], true, "all 8 languages reviewed");
    assert!(
        !v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "mention_unreviewed")
    );
    // Rehearsing a reopen (what the window does to show the action) leaves the stored PDF alone.
    let (_, v, _) = env.json(&["invoice", "pdf", "2026-015"]);
    let pdf = std::path::PathBuf::from(v["data"]["path"].as_str().unwrap());
    assert!(pdf.exists());
    let (code, _, _) = env.json(&["invoice", "reopen", "2026-015", "--dry-run"]);
    assert_eq!(code, 0);
    assert!(pdf.exists(), "a rehearsal must not delete the real PDF");
    // Repeating is safe.
    let (code, v, _) = env.confirmed(&["invoice", "issue", "2026-015"]);
    assert_eq!((code, v["warnings"][0]["code"].as_str()), (0, Some("already_issued")));
    // Issued cannot be edited: conflict with a hint.
    let (code, v, _) = env.json(&["invoice", "edit", "2026-015", "--notes", "x"]);
    assert_eq!((code, v["error"]["code"].as_str()), (4, Some("not_a_draft")));
    // Sent → cannot be reopened → gets corrected.
    env.json(&["invoice", "mark-sent", "2026-015"]);
    let (code, _, _) = env.confirmed(&["invoice", "reopen", "2026-015"]);
    assert_eq!(code, 4);
    let (_, v, _) = env.json(&["invoice", "correct", "2026-015", "--reason", "Wrong"]);
    let cn = v["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(v["data"]["kind"], "credit_note");
    let (_, v, _) = env.confirmed(&["invoice", "issue", &cn]);
    assert_eq!(v["data"]["number"], "R2026-001");
    let (_, v, _) = env.json(&["invoice", "show", "2026-015"]);
    assert_eq!(v["data"]["status"], "void");
}

#[test]
fn pdf_is_stored_on_issue_and_copied_on_request() {
    let env = Env::new();
    env.json(&[
        "issuer",
        "set",
        "--name",
        "Mi Estudio SL",
        "--country",
        "ES",
        "--vat-id",
        "ESB12345678",
        "--address",
        "Calle 1",
        "--city",
        "Madrid",
        "--iban",
        "ES9121000418450200051332",
        "--brand-color",
        "#2a6f97",
    ]);
    env.json(&[
        "client",
        "add",
        "--name",
        "Casa Verde SL",
        "--country",
        "ES",
        "--vat-id",
        "ESB46213587",
        "--address",
        "C 1",
        "--city",
        "València",
    ]);
    let (_, v, _) = env.json(&["invoice", "new", "--client", "casa"]);
    let d = v["data"]["id"].as_str().unwrap().to_string();
    env.json(&["invoice", "add-line", &d, "--name", "Web", "--price", "1000"]);
    // The draft PDF is made on request and not stored.
    let (code, v, _) = env.json(&["invoice", "pdf", &d]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["draft"], true);
    let (_, v, _) = env.confirmed(&["invoice", "issue", &d]);
    assert!(
        !v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "pdf_failed"),
        "{v}"
    );
    let number = v["data"]["number"].as_str().unwrap().to_string();
    let (code, v, _) = env.json(&["invoice", "pdf", &number]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["created"], false, "it was stored on issue");
    let path = v["data"]["path"].as_str().unwrap();
    assert!(std::fs::read(path).unwrap().starts_with(b"%PDF"));
    let out = env.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let (_, v, _) = env.json(&["invoice", "pdf", &number, "--out", out.to_str().unwrap()]);
    assert!(std::path::Path::new(v["data"]["copy"].as_str().unwrap()).exists());
    let (_, v, _) = env.json(&["invoice", "pdf", &number, "--data"]);
    assert_eq!(v["data"]["schema"], "factum.render/1");
    assert_eq!(v["data"]["totals"]["due_fmt"], "1.210,00");
    assert_eq!(v["data"]["seller"]["brand_color"], "#2a6f97");
}

#[test]
fn getting_paid_by_cli() {
    let env = Env::new();
    env.json(&["demo"]);
    let (_, v, _) = env.json(&["--demo", "report", "aging"]);
    let eur = v["data"]["totals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["currency"] == "EUR")
        .unwrap()
        .clone();
    assert_eq!(
        (eur["outstanding"].as_str(), eur["overdue"].as_str()),
        (Some("15400.00"), Some("5820.00"))
    );
    assert_eq!(v["data"]["invoices"][0]["id"], "2026-031");
    let (code, v, _) = env.json(&["--demo", "payment", "add", "2026-044", "--ref", "FJORD 0444"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["invoice"]["status"], "paid");
    let (code, v, _) = env.json(&["--demo", "payment", "add", "2026-044", "--ref", "FJORD 0444"]);
    assert_eq!((code, v["error"]["code"].as_str()), (4, Some("duplicate_payment")));
    let (_, v, _) = env.json(&["--demo", "report", "aging", "--overdue"]);
    assert_eq!(v["data"]["invoices"].as_array().unwrap().len(), 2);
    let (code, v, _) = env.json(&["--demo", "reminder", "template", "2026-036"]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["reminder"]["level"], 2);
    assert!(v["data"]["attachment"].as_str().unwrap().ends_with("2026-036.pdf"));
    let (code, _, _) = env.json(&[
        "--demo", "reminder", "log", "2026-036", "--level", "2", "--via", "email",
    ]);
    assert_eq!(code, 0);
    let (_, v, _) = env.json(&["--demo", "report", "aging", "--client", "brume"]);
    let i = v["data"]["invoices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "2026-036")
        .unwrap()
        .clone();
    assert_eq!(i["reminders_sent"], 2);
    let (_, v, _) = env.json(&["--demo", "payment", "list", "--invoice", "2026-044"]);
    let pid = v["data"]["items"][0]["id"].as_str().unwrap().to_string();
    let (code, _, _) = env.confirmed(&["--demo", "payment", "remove", &pid]);
    assert_eq!(code, 0);
    let (_, v, _) = env.json(&["--demo", "invoice", "show", "2026-044"]);
    assert_eq!(v["data"]["status"], "overdue");
}

#[test]
fn risky_commands_need_a_confirmed_preview() {
    let env = Env::new();
    env.json(&["demo"]);
    // Issuing without confirming: does nothing, gives the preview and exits with 5.
    let (code, v, _) = env.json(&["--demo", "invoice", "issue", "D-52"]);
    assert_eq!((code, v["status"].as_str()), (5, Some("needs_confirmation")));
    assert_eq!(v["data"]["preview"]["number"], "2026-048", "the number it will get");
    assert!(v["data"]["run_to_confirm"].as_str().unwrap().contains("--confirm"));
    let (_, v2, _) = env.json(&["--demo", "invoice", "show", "D-52"]);
    assert_eq!(v2["data"]["status"], "draft", "nothing changed");
    let code_a = v["data"]["confirm"].as_str().unwrap().to_string();
    // Something changes between the preview and the yes: what was not seen is not issued.
    env.json(&[
        "--demo", "invoice", "add-line", "D-52", "--name", "Extra", "--price", "10",
    ]);
    let (code, v, _) = env.json(&["--demo", "invoice", "issue", "D-52", "--confirm", &code_a]);
    assert_eq!((code, v["error"]["code"].as_str()), (4, Some("stale_confirmation")));
    // With the new preview, it is.
    let (code, v, _) = env.confirmed(&["--demo", "invoice", "issue", "D-52"]);
    assert_eq!((code, v["data"]["number"].as_str()), (0, Some("2026-048")));
    // --dry-run never changes anything.
    let (code, v, _) = env.json(&["--demo", "payment", "add", "2026-045", "--dry-run"]);
    assert_eq!(
        (code, v["status"].as_str(), v["data"]["invoice"]["status"].as_str()),
        (0, Some("preview"), Some("paid"))
    );
    let (_, v, _) = env.json(&["--demo", "invoice", "show", "2026-045"]);
    assert_eq!(v["data"]["status"], "sent");
    // Recording a payment is "tell": done without asking.
    let (code, _, _) = env.json(&["--demo", "payment", "add", "2026-045"]);
    assert_eq!(code, 0);
}

#[test]
fn agent_toml_decides_what_asks() {
    let env = Env::new();
    env.json(&["demo"]);
    let dir = env.dir.path().join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("agent.toml"),
        "[confirm.commands]\n\"invoice issue\" = \"tell\"\n\"payment add\" = \"ask\"\n",
    )
    .unwrap();
    let (code, v, _) = env.json(&["--demo", "invoice", "issue", "D-52"]);
    assert_eq!(
        (code, v["status"].as_str()),
        (0, Some("done")),
        "do not ask me to confirm issuing"
    );
    let (code, _, _) = env.json(&["--demo", "payment", "add", "2026-045"]);
    assert_eq!(code, 5);
}

#[test]
fn check_warns_and_finds_broken_files() {
    let env = Env::new();
    env.json(&["demo"]);
    let (code, v, _) = env.json(&["--demo", "check"]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["ok"], true, "{v}");
    let dir = env.dir.path().join("config/taxes.d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("es.toml"), "[vat]\ngeneral = [{ rate = 22 }]\n").unwrap();
    std::fs::write(
        env.dir.path().join("config/agent.toml"),
        "[confirm]\nissue = \"sometimes\"\n",
    )
    .unwrap();
    let (code, v, _) = env.json(&["--demo", "check"]);
    assert_eq!(code, 0, "check warns; it does not fail");
    assert_eq!(v["data"]["ok"], false);
    let codes: Vec<&str> = v["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap())
        .collect();
    assert!(
        codes.contains(&"taxes_value") && codes.contains(&"agent_bad_value"),
        "{codes:?}"
    );
}

#[test]
fn skill_installs_as_links_and_respects_what_is_there() {
    let env = Env::new();
    let home = env.dir.path().join("home");
    std::fs::create_dir_all(home.join(".agents/skills/factum")).unwrap();
    let run = |args: &[&str]| {
        let mut all = args.to_vec();
        all.push("--json");
        let o = env
            .cmd(&all)
            .env("HOME", &home)
            .env("FACTUM_SHARE_DIR", env.dir.path().join("no-share"))
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            serde_json::from_slice::<Value>(&o.stdout).unwrap(),
        )
    };
    let (code, v) = run(&["skill", "install"]);
    assert_eq!(code, 0, "{v}");
    let link = home.join(".claude/skills/factum");
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert!(link.join("SKILL.md").is_file());
    assert_eq!(
        v["warnings"][0]["code"], "skill_path_taken",
        "does not overwrite what is not its own"
    );
    assert!(home.join(".agents/skills/factum").is_dir());
    let (_, v) = run(&["skill", "status"]);
    assert_eq!(v["data"]["targets"][0]["state"], "linked");
    let (_, v) = run(&["skill"]);
    assert!(
        v["data"]["files"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("---\nname: factum")
    );
    run(&["skill", "uninstall"]);
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert!(
        home.join(".agents/skills/factum").is_dir(),
        "the foreign one is still there"
    );
}

#[test]
fn quarter_package_for_the_adviser() {
    let env = Env::new();
    env.json(&["demo"]);
    let receipt = env.dir.path().join("receipt.pdf");
    std::fs::write(&receipt, b"invented").unwrap();
    let (code, v, _) = env.json(&[
        "--demo",
        "expense",
        "add",
        "--supplier",
        "Nordhost GmbH",
        "--vat-id",
        "DE999999901",
        "--total",
        "38.90",
        "--attach",
        receipt.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["expense"]["reverse_charge"], true);
    let (_, v, _) = env.json(&["--demo", "report", "period", "2026-Q4"]);
    assert_eq!(v["data"]["vat"]["result"], "222.70");
    assert_eq!(v["data"]["ecsl_matches_sales"], true);
    let zip = env.dir.path().join("q4-2026.zip");
    let (code, v, _) = env.json(&["--demo", "export", "period", "2026-Q4", "--out", zip.to_str().unwrap()]);
    assert_eq!(code, 0, "{v}");
    let files: Vec<&str> = v["data"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    for f in [
        "summary.json",
        "invoices.csv",
        "expenses.csv",
        "payments.csv",
        "pdf/2026-045.pdf",
    ] {
        assert!(files.contains(&f), "missing {f}");
    }
    assert!(std::fs::read(&zip).unwrap().starts_with(b"PK"));
    // A batch of expenses asks first.
    let batch = env.dir.path().join("batch.json");
    std::fs::write(
        &batch,
        r#"[{"supplier":"A","total":"10"},{"supplier":"B","total":"20"}]"#,
    )
    .unwrap();
    let (code, _, _) = env.json(&["--demo", "expense", "import", "--file", batch.to_str().unwrap()]);
    assert_eq!(code, 5);
    let (code, v, _) = env.confirmed(&["--demo", "expense", "import", "--file", batch.to_str().unwrap()]);
    assert_eq!((code, v["data"]["expenses"].as_array().map(|a| a.len())), (0, Some(2)));
    // The sample exporter.
    env.json(&["export", "sample", "generic-csv"]);
    let csv = env.dir.path().join("q4.csv");
    let (code, v, _) = env.json(&[
        "--demo",
        "export",
        "run",
        "generic-csv",
        "--period",
        "2026-Q4",
        "--out",
        csv.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{v}");
    let csv = std::fs::read_to_string(&csv).unwrap();
    let header = csv.lines().next().unwrap_or_default();
    assert!(header.starts_with("type") && header.contains("number"), "{header}");
}

#[test]
fn quotes_hours_recurring_import_and_year_by_cli() {
    let env = Env::new();
    env.json(&["demo"]);
    // Quote: new, issued in its series, converted.
    let (_, v, _) = env.json(&["--demo", "quote", "new", "--client", "fjord"]);
    let d = v["data"]["id"].as_str().unwrap().to_string();
    env.json(&[
        "--demo",
        "quote",
        "add-line",
        &d,
        "--name",
        "Plan",
        "--quantity",
        "60",
        "--price",
        "110",
    ]);
    let (code, v, _) = env.confirmed(&["--demo", "quote", "issue", &d]);
    assert_eq!((code, v["data"]["number"].as_str()), (0, Some("P-2026-012")), "{v}");
    let (_, v, _) = env.json(&["--demo", "quote", "convert", "P-2026-012"]);
    assert_eq!(
        (v["data"]["kind"].as_str(), v["data"]["totals"]["gross"].as_str()),
        (Some("invoice"), Some("6600.00"))
    );
    let (code, _, _) = env.json(&["--demo", "quote", "show", "2026-045"]);
    assert_eq!(code, 2, "an invoice is not a quote");
    // Hours → invoice.
    let (_, v, _) = env.json(&[
        "--demo",
        "invoice",
        "new",
        "--client",
        "fjord",
        "--from-time",
        "2026-10",
    ]);
    assert_eq!(v["data"]["totals"]["net"], "1595.00");
    // Recurring: drafts only.
    env.json(&[
        "--demo",
        "recurring",
        "add",
        "--from",
        "2026-045",
        "--start",
        "2026-11-01",
    ]);
    let (_, v, _) = env.json(&["--demo", "recurring", "run"]);
    let draft = v["data"]["drafts"][0]["draft"].as_str().unwrap().to_string();
    let (_, v, _) = env.json(&["--demo", "invoice", "show", &draft]);
    assert_eq!(v["data"]["status"], "draft");
    // Import: a batch, so it asks; then numbering continues.
    let hist = env.dir.path().join("hist.json");
    std::fs::write(&hist, r#"[{"number":"2027-012","issue_date":"2027-01-31","client":{"name":"Acme Labs SL","country":"ES","address":"C 1","city":"Bilbao"},"lines":[{"name":"X","unit_price":"100","vat_rate":"21"}]}]"#).unwrap();
    let (code, _, _) = env.json(&["--demo", "import", "invoices", "--file", hist.to_str().unwrap()]);
    assert_eq!(code, 5);
    let (code, v, _) = env.confirmed(&["--demo", "import", "invoices", "--file", hist.to_str().unwrap()]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["next_numbers"][0][1], "2027-013");
    // Year closing with no backup on --dry-run.
    let (_, v, _) = env.json(&["--demo", "year", "close", "2026", "--dry-run"]);
    assert!(v["data"]["backup"].is_null());
    assert_eq!(v["status"], "done");
}

#[test]
fn edit_line_keeps_what_you_do_not_give() {
    let env = Env::new();
    env.json(&["demo"]);
    let (code, v, _) = env.json(&["--demo", "invoice", "edit-line", "D-52", "1", "--quantity", "30"]);
    assert_eq!(code, 0, "{v}");
    let l = &v["data"]["lines"][0];
    assert_eq!(
        (l["quantity"].as_str(), l["unit_price"].as_str()),
        (Some("30"), Some("85.00")),
        "{l}"
    );
    assert_eq!(l["name"], "Frontend-Entwicklung · Oktober");
    let (code, _, _) = env.json(&["--demo", "invoice", "edit-line", "D-52", "9", "--quantity", "1"]);
    assert_eq!(code, 3);
    let (_, v, _) = env.json(&["--demo", "invoice", "pdf", "D-52", "--png"]);
    let png = std::fs::read(v["data"]["path"].as_str().unwrap()).unwrap();
    assert_eq!(&png[1..4], b"PNG");
}

#[test]
fn what_the_window_needs_from_the_cli() {
    let env = Env::new();
    env.json(&["demo"]);
    // How much a client owes, how much they were invoiced and how long they take to pay (fully paid only).
    let (_, v, _) = env.json(&["--demo", "client", "show", "fjord"]);
    let s = &v["data"]["summary"];
    assert_eq!(
        (s["outstanding"].as_str(), s["overdue"].as_str()),
        (Some("2420.00"), Some("2420.00")),
        "{s}"
    );
    assert_eq!(s["average_days_to_pay"], 13);
    let (_, v, _) = env.json(&["--demo", "client", "show", "bravo"]);
    assert!(
        v["data"]["summary"]["average_days_to_pay"].is_null(),
        "a partial payment does not count"
    );
    // "Continue from 60", but never backwards.
    let (code, _, _) = env.json(&["--demo", "series", "set", "invoice", "--next", "40"]);
    assert_eq!(code, 4);
    let (_, v, _) = env.json(&["--demo", "series", "set", "invoice", "--next", "60"]);
    assert_eq!(v["data"]["next"], "2026-060");
    // History per client and per invoice.
    env.json(&["--demo", "client", "edit", "fjord", "--email", "ap@fjord.se"]);
    let (_, v, _) = env.json(&["--demo", "log", "--client", "fjord"]);
    assert_eq!(v["data"]["items"].as_array().unwrap().len(), 1);
    env.json(&["--demo", "payment", "add", "2026-044", "--amount", "100"]);
    let (_, v, _) = env.json(&["--demo", "log", "--invoice", "2026-044"]);
    assert_eq!(v["data"]["items"][0]["action"], "payment.add");
    // Expense categories and the sample invoice with your details.
    let (_, v, _) = env.json(&["--demo", "expense", "categories"]);
    assert!(
        v["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["key"] == "hosting")
    );
    let (_, v, _) = env.json(&["--demo", "issuer", "preview"]);
    assert!(std::fs::metadata(v["data"]["path"].as_str().unwrap()).unwrap().len() > 10_000);
}

/// What your AI changes through files.
#[test]
fn adaptable_by_your_ai() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    env.json(&["demo"]);
    let cfg = env.dir.path().join("config");

    // Commented-out samples: they change nothing until uncommented, and never overwrite.
    let (code, v, _) = env.json(&["config", "sample"]);
    assert_eq!(code, 0);
    assert!(v["data"]["samples"].as_array().unwrap().len() > 40);
    for s in [
        "config.toml",
        "agent.toml",
        "formats.toml",
        "taxes.d/mentions.toml",
        "taxes.d/es.toml",
        "template/i18n/es.toml",
    ] {
        let (code, _, e) = env.json(&["config", "sample", s]);
        assert_eq!(code, 0, "{s}: {e}");
    }
    let (code, v, _) = env.json(&["config", "sample", "config.toml"]);
    assert_eq!((code, v["error"]["code"].as_str()), (4, Some("file_exists")));
    let (_, v, _) = env.json(&["--demo", "check"]);
    assert_eq!(v["data"]["errors"], 0, "all commented out = same as no files: {v}");

    // [pdf] with an impossible value: a warning, and the PDF uses the default.
    std::fs::write(
        cfg.join("config.toml"),
        "[pdf]\nlogo_position = \"right\"\nsize = \"huge\"\n",
    )
    .unwrap();
    let (_, v, _) = env.json(&["--demo", "check"]);
    let codes: Vec<&str> = v["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"pdf_setting"), "{codes:?}");
    let (code, v, _) = env.json(&["--demo", "invoice", "pdf", "2026-045", "--png"]);
    assert_eq!(code, 0, "{v}");

    // Custom template: eject, diff, and if it does not compile, issuing stops without using up a number.
    let (code, v, _) = env.json(&["--demo", "template", "eject"]);
    assert_eq!(code, 0, "{v}");
    let mine = cfg.join("template/invoice.typ");
    assert!(
        std::fs::read_to_string(&mine)
            .unwrap()
            .starts_with("// factum-template 1")
    );
    let (_, v, _) = env.json(&["--demo", "template", "diff"]);
    assert_eq!(v["data"]["changed"], false);
    let (code, _, _) = env.json(&["--demo", "template", "eject"]);
    assert_eq!(code, 4, "does not overwrite yours without --force");
    let text = std::fs::read_to_string(&mine).unwrap();
    std::fs::write(&mine, format!("{text}\n#oops(\n")).unwrap();
    let (_, v, _) = env.json(&["--demo", "check"]);
    assert!(
        v["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["code"] == "template_broken"),
        "{v}"
    );
    let (code, v, _) = env.confirmed(&["--demo", "invoice", "issue", "D-52"]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("template_broken")), "{v}");
    let (_, v, _) = env.json(&["--demo", "series", "list"]);
    let next = v["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series"] == "invoice")
        .unwrap()["next"]
        .clone();
    assert_eq!(next, "2026-048", "no number used up");

    // Removing a mandatory detail: a warning (not an error).
    std::fs::write(
        &mine,
        text.replace(
            "field(prefix + \".vat_id\", p.at(\"vat_id_fmt\", default: p.vat_id))",
            "p.at(\"vat_id_fmt\", default: p.vat_id)",
        ),
    )
    .unwrap();
    let (_, v, _) = env.json(&["--demo", "check"]);
    let p = v["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "template_field_missing")
        .cloned();
    assert!(
        p.is_some_and(|p| p["message"].as_str().unwrap().contains("seller.vat_id")),
        "{v}"
    );
    let (_, v, _) = env.json(&["--demo", "template", "diff", "--mine"]);
    assert!(v["data"]["diff"].as_str().unwrap().contains("-  if has(p, \"vat_id\")"));
    let (code, _, _) = env.json(&["--demo", "template", "reset"]);
    assert_eq!(code, 0);
    assert!(!mine.exists());

    // Hooks: after actually issuing (not on preview), with a warning if they fail.
    let hooks = cfg.join("hooks/invoice-issued.d");
    std::fs::create_dir_all(&hooks).unwrap();
    let seen = env.dir.path().join("seen.txt");
    std::fs::write(
        hooks.join("10-note"),
        format!(
            "#!/bin/sh\nread -r json\necho \"$1 $FACTUM_ACTOR $(basename $FACTUM_PDF)\" >> {}\n",
            seen.display()
        ),
    )
    .unwrap();
    std::fs::write(hooks.join("20-fail"), "#!/bin/sh\necho boom >&2\nexit 3\n").unwrap();
    std::fs::write(hooks.join("30-off.sample"), "#!/bin/sh\nexit 1\n").unwrap();
    for f in ["10-note", "20-fail", "30-off.sample"] {
        std::fs::set_permissions(hooks.join(f), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (code, v, _) = env.json(&["--demo", "invoice", "issue", "D-52", "--as", "agent"]);
    assert_eq!(code, 5, "{v}");
    assert!(!seen.exists(), "the preview does not run hooks");
    let (code, v, _) = env.confirmed(&["--demo", "invoice", "issue", "D-52", "--as", "agent"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), "2026-048 agent 2026-048.pdf\n");
    let w = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "hook_failed")
        .unwrap();
    assert!(w["message"].as_str().unwrap().contains("boom"));

    let (code, v, _) = env.json(&["--demo", "hook", "test", "invoice-issued", "2026-045"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["data"]["ran"].as_array().unwrap().len(),
        2,
        "the .sample does not run"
    );
    let (code, v, _) = env.json(&["--demo", "hook", "test", "invoice-sent", "2026-045"]);
    assert_eq!((code, v["error"]["code"].as_str()), (2, Some("unknown_event")));

    // One that hangs is cut off at its timeout.
    std::fs::remove_file(hooks.join("20-fail")).unwrap();
    std::fs::write(hooks.join("40-slow"), "#!/bin/sh\nsleep 10\n").unwrap();
    std::fs::set_permissions(hooks.join("40-slow"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let t = std::time::Instant::now();
    let o = env
        .cmd(&["--demo", "hook", "test", "invoice-issued", "2026-045", "--json"])
        .env("FACTUM_HOOK_TIMEOUT", "1")
        .output()
        .unwrap();
    assert!(t.elapsed().as_secs() < 5);
    assert!(String::from_utf8_lossy(&o.stdout).contains("was stopped"));

    // A hook without execute permission: check reports it.
    std::fs::set_permissions(hooks.join("40-slow"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let (_, v, _) = env.json(&["--demo", "check"]);
    assert!(
        v["data"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["code"] == "hook_not_executable")
    );
}
