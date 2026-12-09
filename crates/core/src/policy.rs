//! The agent policy (`agent.toml`): which commands ask for confirmation ("ask") and which are
//! done and reported ("tell"). Package defaults, overlaid with the user's.
//!
//! Also the confirmation code: a fingerprint of what is about to happen (the command and its
//! preview). If something changes between the preview and the confirmation (another number,
//! another total), the fingerprint doesn't match and factum doesn't do it. The check needs no
//! stored state: factum recomputes the fingerprint from the fresh preview and compares. (The
//! pending proposals in `proposals.rs` are only there for the window to show them.)

use crate::error::{Error, Result, Warning};
use serde_json::Value;
use std::collections::BTreeMap;
use toml::Table;

pub const DEFAULTS: &str = include_str!("../../../share/defaults/agent.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ask,
    Tell,
}

#[derive(Debug, Clone)]
pub struct Policy {
    classes: BTreeMap<String, Mode>,
    commands: BTreeMap<String, Mode>,
}

fn mode(v: &str) -> Option<Mode> {
    match v {
        "ask" => Some(Mode::Ask),
        "tell" => Some(Mode::Tell),
        _ => None,
    }
}

impl Policy {
    pub fn load() -> Result<(Policy, Vec<Warning>)> {
        let path = crate::paths::config_dir().join("agent.toml");
        let user = match std::fs::read_to_string(&path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Self::from_sources(user.as_deref(), &path.display().to_string())
    }

    pub fn from_sources(user: Option<&str>, name: &str) -> Result<(Policy, Vec<Warning>)> {
        let mut p = Policy {
            classes: BTreeMap::new(),
            commands: BTreeMap::new(),
        };
        let mut warnings = vec![];
        let defaults: Table = DEFAULTS.parse().expect("default agent.toml is valid TOML");
        p.apply(defaults, "defaults", &mut vec![])?;
        if let Some(src) = user {
            let t: Table = src.parse().map_err(|e: toml::de::Error| {
                Error::invalid("agent_syntax", format!("{name} is not valid TOML: {}", e.message()))
                    .field(name)
                    .hint("`factum help agents` explains the format.")
            })?;
            p.apply(t, name, &mut warnings)?;
        }
        Ok((p, warnings))
    }

    fn apply(&mut self, t: Table, name: &str, w: &mut Vec<Warning>) -> Result<()> {
        let Some(toml::Value::Table(confirm)) = t.get("confirm") else {
            return Ok(());
        };
        for (k, v) in confirm {
            if k == "commands" {
                if let toml::Value::Table(cmds) = v {
                    for (cmd, v) in cmds {
                        match v.as_str().and_then(mode) {
                            Some(m) => {
                                self.commands.insert(cmd.clone(), m);
                            }
                            None => w.push(Warning::new(
                                "agent_bad_value",
                                format!("{name}: `{cmd}` must be \"ask\" or \"tell\"; ignored."),
                            )),
                        }
                    }
                }
                continue;
            }
            match v.as_str().and_then(mode) {
                Some(m) => {
                    self.classes.insert(k.clone(), m);
                }
                None => w.push(Warning::new(
                    "agent_bad_value",
                    format!("{name}: `{k}` must be \"ask\" or \"tell\"; ignored."),
                )),
            }
        }
        Ok(())
    }

    /// Must this command (`"invoice issue"`) of this class ask for confirmation?
    pub fn mode(&self, command: &str, class: &str) -> Mode {
        if let Some(m) = self.commands.get(command) {
            return *m;
        }
        match class {
            "read" | "demo" | "ui" => Mode::Tell,
            c => *self.classes.get(c).unwrap_or(&Mode::Ask),
        }
    }
}

/// Strips what changes on every run without changing what is done (timestamps, paths of the
/// test copy), so the fingerprint depends only on the content.
fn normalize(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "issued_at" | "created_at" | "at" | "path" | "copy" | "attachment"
                    )
                })
                .map(|(k, v)| (k.clone(), normalize(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(normalize).collect()),
        other => other.clone(),
    }
}

/// 64-bit FNV-1a fingerprint of the command and its preview: 16 hex digits.
pub fn confirmation_code(command: &[String], preview: &Value) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    for a in command {
        feed(a.as_bytes());
        feed(&[0]);
    }
    feed(normalize(preview).to_string().as_bytes());
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_and_overrides() {
        let (p, w) = Policy::from_sources(None, "x").unwrap();
        assert!(w.is_empty());
        assert_eq!(p.mode("invoice issue", "issue"), Mode::Ask);
        assert_eq!(p.mode("payment add", "record"), Mode::Tell);
        assert_eq!(p.mode("invoice delete", "delete"), Mode::Ask);
        assert_eq!(p.mode("invoice list", "read"), Mode::Tell);
        let user = "[confirm]\nrecord = \"ask\"\n[confirm.commands]\n\"invoice issue\" = \"tell\"\n";
        let (p, _) = Policy::from_sources(Some(user), "x").unwrap();
        assert_eq!(
            p.mode("invoice issue", "issue"),
            Mode::Tell,
            "don't ask me to confirm issuing"
        );
        assert_eq!(p.mode("invoice reopen", "issue"), Mode::Ask);
        assert_eq!(p.mode("payment add", "record"), Mode::Ask);
        let (_, w) = Policy::from_sources(Some("[confirm]\nissue = \"maybe\"\n"), "x").unwrap();
        assert_eq!(w[0].code, "agent_bad_value");
        assert!(Policy::from_sources(Some("[confirm"), "x").is_err());
    }

    #[test]
    fn code_depends_on_content_not_on_time() {
        let cmd = vec!["invoice".to_string(), "issue".into(), "D-5".into()];
        let a = confirmation_code(
            &cmd,
            &json!({ "number": "2026-015", "issued_at": "2026-11-24T10:00:00Z" }),
        );
        let b = confirmation_code(
            &cmd,
            &json!({ "number": "2026-015", "issued_at": "2026-11-24T10:00:09Z" }),
        );
        let c = confirmation_code(
            &cmd,
            &json!({ "number": "2026-016", "issued_at": "2026-11-24T10:00:00Z" }),
        );
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 16);
    }
}
