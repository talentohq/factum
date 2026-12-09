//! `factum open` (and bare `factum`): launches the window and returns right away. The window is a
//! separate binary, `factum-app`, so the CLI does not depend on Qt. It is looked up in this order:
//! `FACTUM_APP`, next to this binary (development) and `/usr/lib/factum/factum-app` (package).

use factum_core::{Error, Result};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn app_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("FACTUM_APP").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("factum-app")));
    sibling
        .into_iter()
        .chain([PathBuf::from("/usr/lib/factum/factum-app")])
        .find(|p| p.is_file())
}

pub fn launch(db: &Path, invoice: Option<&str>) -> Result<PathBuf> {
    let app = app_binary().filter(|p| p.is_file()).ok_or_else(|| {
        Error::not_found("app_not_found", "The factum window is not installed.")
            .hint("Install the factum package. Building from source: `cargo build -p factum-app`.")
    })?;
    let mut cmd = Command::new(&app);
    cmd.arg("--db").arg(db);
    if let Some(i) = invoice {
        cmd.arg("--select").arg(i);
    }
    // Its own process group: closing the terminal (or the agent exiting) does not close it.
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    cmd.spawn()
        .map_err(|e| Error::internal("app_launch_failed", format!("Could not open the window: {e}")))?;
    Ok(app)
}
