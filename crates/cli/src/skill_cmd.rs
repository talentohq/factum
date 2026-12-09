//! `factum skill`: the guide for AI agents (Claude Code, Codex…). It ships inside the binary and
//! in the package (`/usr/share/factum/skill/`). `install` links it where agents look for it:
//! `~/.claude/skills/factum` and `~/.agents/skills/factum`. It never overwrites anything that is
//! not its own link, and never installs itself: the person runs it.

use crate::cli::SkillCmd;
use crate::output::Out;
use factum_core::{Error, Result, paths};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const FILES: &[(&str, &str)] = &[
    ("SKILL.md", include_str!("../../../share/skill/SKILL.md")),
    (
        "references/workflows.md",
        include_str!("../../../share/skill/references/workflows.md"),
    ),
    (
        "references/customizing.md",
        include_str!("../../../share/skill/references/customizing.md"),
    ),
    (
        "references/countries.md",
        include_str!("../../../share/skill/references/countries.md"),
    ),
];

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Where agents look for it.
fn targets() -> Vec<PathBuf> {
    vec![
        home().join(".claude/skills/factum"),
        home().join(".agents/skills/factum"),
    ]
}

/// The skill on disk: the package's if installed; otherwise (development), a copy that
/// factum writes to its data folder and refreshes on every `install`.
fn source() -> Result<PathBuf> {
    let packaged = paths::share_dir().join("skill");
    if packaged.join("SKILL.md").is_file() {
        return Ok(packaged);
    }
    let dir = paths::data_dir().join("skill");
    for (name, text) in FILES {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(p, text)?;
    }
    Ok(dir)
}

fn state(target: &Path) -> (&'static str, Option<PathBuf>) {
    match std::fs::symlink_metadata(target) {
        Err(_) => ("missing", None),
        Ok(m) if m.file_type().is_symlink() => {
            let to = std::fs::read_link(target).ok();
            if to
                .as_ref()
                .is_some_and(|t| t.join("SKILL.md").is_file() || target.join("SKILL.md").is_file())
            {
                ("linked", to)
            } else {
                ("broken", to)
            }
        }
        Ok(_) => ("foreign", None),
    }
}

fn status_json() -> serde_json::Value {
    json!(
        targets()
            .iter()
            .map(|t| {
                let (s, to) = state(t);
                json!({ "path": t, "state": s, "points_to": to })
            })
            .collect::<Vec<_>>()
    )
}

pub fn run(out: &mut Out, cmd: &Option<SkillCmd>) -> Result<i32> {
    match cmd {
        None | Some(SkillCmd::Show) => {
            let files: Vec<_> = FILES.iter().map(|(n, t)| json!({ "file": n, "text": t })).collect();
            Ok(out.done(&json!({ "files": files }), || print!("{}", FILES[0].1)))
        }
        Some(SkillCmd::Status) => {
            let s = status_json();
            Ok(out.done(&json!({ "targets": s }), || {
                for t in s.as_array().unwrap() {
                    println!(
                        "{:<8} {}",
                        t["state"].as_str().unwrap_or(""),
                        t["path"].as_str().unwrap_or("")
                    );
                }
            }))
        }
        Some(SkillCmd::Install) => {
            let src = source()?;
            let mut done = vec![];
            let mut skipped = vec![];
            for t in targets() {
                match state(&t).0 {
                    "foreign" => skipped.push(t),
                    _ if crate::rehearsing() => done.push(t),
                    s => {
                        if s != "missing" {
                            std::fs::remove_file(&t)?;
                        }
                        std::fs::create_dir_all(t.parent().unwrap_or(Path::new(".")))?;
                        std::os::unix::fs::symlink(&src, &t)
                            .map_err(|e| Error::internal("skill_link", format!("Cannot link {}: {e}", t.display())))?;
                        done.push(t);
                    }
                }
            }
            for s in &skipped {
                out.warnings.push(
                    factum_core::Warning::new(
                        "skill_path_taken",
                        format!("{} exists and is not factum's link; left untouched.", s.display()),
                    )
                    .hint("Move it away and run `factum skill install` again, if you want factum's skill there."),
                );
            }
            Ok(
                out.done(&json!({ "source": src, "linked": done, "skipped": skipped }), || {
                    for d in &done {
                        println!("linked  {} → {}", d.display(), src.display());
                    }
                    println!("Your agent will find the factum skill from its next session.");
                }),
            )
        }
        Some(SkillCmd::Uninstall) => {
            let mut removed = vec![];
            for t in targets() {
                if matches!(state(&t).0, "linked" | "broken") {
                    if !crate::rehearsing() {
                        std::fs::remove_file(&t)?;
                    }
                    removed.push(t);
                }
            }
            Ok(out.done(&json!({ "removed": removed }), || {
                for r in &removed {
                    println!("removed {}", r.display());
                }
            }))
        }
    }
}
