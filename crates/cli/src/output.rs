//! How factum answers.
//!
//! With `--json`, always a single envelope on stdout:
//! - success: `{"ok":true,"status":"done","data":{…},"warnings":[…]}`
//! - failure: `{"ok":false,"error":{"code":…,"message":…,"field":…,"hint":…,"candidates":[…]}}`
//!   plus a readable line on stderr.
//!
//! Without `--json`, human text on stdout; errors and warnings on stderr.

use factum_core::{Error, Warning};
use serde::Serialize;
use serde_json::json;

pub struct Out {
    pub json: bool,
    pub warnings: Vec<Warning>,
    /// Writes nothing (previews): only stores `data` in `last`.
    pub silent: bool,
    /// The data of the last answer, for the preview and its fingerprint.
    pub last: Option<serde_json::Value>,
    /// Instead of printing the JSON envelope, stores it here (the window, `crate::call`).
    pub capture: bool,
    pub envelope: Option<serde_json::Value>,
}

impl Out {
    pub fn new(json: bool) -> Self {
        Self {
            json,
            warnings: vec![],
            silent: false,
            last: None,
            capture: false,
            envelope: None,
        }
    }

    pub fn capturing() -> Self {
        Self {
            capture: true,
            ..Self::new(true)
        }
    }

    /// Finishes successfully: in JSON, the envelope with `data`; otherwise `human()` prints the text.
    pub fn done<T: Serialize>(&mut self, data: &T, human: impl FnOnce()) -> i32 {
        self.last = serde_json::to_value(data).ok();
        if self.silent {
            return 0;
        }
        if self.capture {
            self.envelope = Some(json!({"ok": true, "status": "done", "data": data, "warnings": self.warnings}));
            return 0;
        }
        if self.json {
            let env = json!({"ok": true, "status": "done", "data": data, "warnings": self.warnings});
            println!("{}", serde_json::to_string_pretty(&env).expect("JSON serializable"));
        } else {
            human();
            self.print_warnings();
        }
        0
    }

    pub fn fail(&mut self, e: &Error) -> i32 {
        if self.capture {
            self.envelope = Some(json!({"ok": false, "error": e, "warnings": self.warnings}));
            return e.exit_code();
        }
        if self.json {
            let env = json!({"ok": false, "error": e, "warnings": self.warnings});
            println!("{}", serde_json::to_string_pretty(&env).expect("JSON serializable"));
            eprintln!("factum: {}", e.message);
        } else {
            self.print_warnings();
            eprintln!("factum: {}", e.message);
            if !e.candidates.is_empty() {
                let list: Vec<String> = e.candidates.iter().map(|c| format!("{} ({})", c.id, c.name)).collect();
                eprintln!("  did you mean: {}", list.join(", "));
            }
            if let Some(h) = &e.hint {
                eprintln!("  hint: {h}");
            }
        }
        e.exit_code()
    }

    /// An answer with another status (`preview`, `needs_confirmation`) and its exit code.
    pub fn status(&mut self, status: &str, data: &serde_json::Value, code: i32, human: impl FnOnce()) -> i32 {
        if self.capture {
            self.envelope = Some(json!({"ok": true, "status": status, "data": data, "warnings": self.warnings}));
            return code;
        }
        if self.json {
            let env = json!({"ok": true, "status": status, "data": data, "warnings": self.warnings});
            println!("{}", serde_json::to_string_pretty(&env).expect("JSON serializable"));
        } else {
            human();
            self.print_warnings();
        }
        code
    }

    pub fn print_warnings(&self) {
        for w in &self.warnings {
            eprintln!("warning: {}", w.message);
            if let Some(h) = &w.hint {
                eprintln!("  hint: {h}");
            }
        }
    }
}

/// Plain text table with aligned columns. `right` marks the numeric columns.
pub fn table(headers: &[&str], rows: &[Vec<String>], right: &[usize]) -> String {
    let n = headers.len();
    let mut w: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(n) {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let fmt_row = |cells: Vec<&str>| {
        let mut s = String::new();
        for (i, c) in cells.iter().enumerate() {
            let pad = w[i] - c.chars().count();
            if i > 0 {
                s.push_str("  ");
            }
            if right.contains(&i) {
                s.push_str(&" ".repeat(pad));
                s.push_str(c);
            } else {
                s.push_str(c);
                if i + 1 < n {
                    s.push_str(&" ".repeat(pad));
                }
            }
        }
        s.trim_end().to_string()
    };
    let mut out = fmt_row(headers.to_vec());
    for r in rows {
        out.push('\n');
        out.push_str(&fmt_row(r.iter().map(String::as_str).collect()));
    }
    out
}
