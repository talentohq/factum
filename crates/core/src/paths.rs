//! Where everything lives (XDG, like Omarchy):
//!
//! - `/usr/share/factum/`      shipped with the package; not edited (`FACTUM_SHARE_DIR` overrides it).
//! - `~/.config/factum/`       the user's and their AI's; the app never overwrites it.
//! - `~/.local/share/factum/`  the data: `factum.db`, `backups/` and `demo/`.
//!
//! Database precedence: `--db` > `--demo` > `FACTUM_DB` > the default one.

use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn config_dir() -> PathBuf {
    env_path("FACTUM_CONFIG_DIR")
        .or_else(|| env_path("XDG_CONFIG_HOME").map(|p| p.join("factum")))
        .unwrap_or_else(|| home().join(".config/factum"))
}

pub fn data_dir() -> PathBuf {
    env_path("FACTUM_DATA_DIR")
        .or_else(|| env_path("XDG_DATA_HOME").map(|p| p.join("factum")))
        .unwrap_or_else(|| home().join(".local/share/factum"))
}

pub fn share_dir() -> PathBuf {
    env_path("FACTUM_SHARE_DIR").unwrap_or_else(|| PathBuf::from("/usr/share/factum"))
}

pub fn user_config_file() -> PathBuf {
    config_dir().join("config.toml")
}

/// The sample database for `factum demo`. Always separate from the real one.
pub fn demo_db() -> PathBuf {
    data_dir().join("demo/factum.db")
}

/// The database to work with.
pub fn db(explicit: Option<&Path>, demo: bool) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if demo || std::env::var("FACTUM_DEMO").is_ok_and(|v| v == "1") {
        return demo_db();
    }
    env_path("FACTUM_DB").unwrap_or_else(|| data_dir().join("factum.db"))
}

/// Backups live next to the database, in `backups/`.
pub fn backups_dir(db: &Path) -> PathBuf {
    db.parent().unwrap_or(Path::new(".")).join("backups")
}

/// Is this the sample database? The window shows it so it is not mistaken for the real one.
pub fn is_demo(db: &Path) -> bool {
    db == demo_db() || db.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "demo")
}
