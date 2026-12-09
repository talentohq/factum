//! `factum-app`: the window. Launched by `factum` (or `factum open`); not meant to be run by hand.
//!
//!   factum-app [--db PATH | --demo] [--select 2026-045] [--qml-dir DIR]
//!              [--shots PREFIX [--scenario still|live|script:FILE]]
//!
//! `--select` opens that invoice (the QML reads it from the arguments). The core is `factum-core`; the QML gets `Invoices` (the list) and `Palette` (the theme
//! colors) from the `Factum` module. `--qml-dir` loads the QML from disk: changing the interface
//! means relaunching, no rebuild. `--shots` renders offscreen and saves screenshots.

#![allow(clippy::result_large_err)]

mod core;
mod harness;
mod i18n;
mod invoices;
mod palette;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQuickStyle, QString, QUrl};
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Config {
    pub db: PathBuf,
    pub language: String,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

pub fn config() -> &'static Config {
    CONFIG.get().expect("set before the QML engine is created")
}

static STRINGS: OnceLock<i18n::Strings> = OnceLock::new();

/// The interface texts in the configured language.
pub fn strings() -> &'static i18n::Strings {
    STRINGS.get_or_init(|| i18n::Strings::load(&config().language))
}

pub fn shots_mode() -> bool {
    std::env::var_os("FACTUM_SHOTS").is_some()
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let shots = arg(&args, "--shots");
    // SAFETY: no other threads exist yet (that's why set_var is unsafe in Rust 2024).
    unsafe {
        if shots.is_some() {
            std::env::set_var("QT_QPA_PLATFORM", "offscreen");
            std::env::set_var("FACTUM_SHOTS", "1");
            // With stderr redirected, Qt sends QML warnings to the journal: in screenshot mode we
            // want them in front of us, so a broken view doesn't pass as fine.
            std::env::set_var("QT_FORCE_STDERR_LOGGING", "1");
        }
        // Off screen the gtk3 platform theme would try to open a display. On the desktop the
        // session's theme stays (Omarchy sets gtk3): file dialogs are then the desktop's own.
        if shots.is_some() || std::env::var("QT_QPA_PLATFORM").is_ok_and(|p| p == "offscreen") {
            std::env::set_var("QT_QPA_PLATFORMTHEME", "generic");
        }
    }
    // A broken config.toml doesn't stop the window from opening: defaults are used.
    let language = factum_core::config::Config::load()
        .map(|l| l.config.language())
        .unwrap_or_else(|_| factum_core::config::resolve_language("auto"));
    let demo = args.iter().any(|a| a == "--demo");
    if demo && arg(&args, "--db").is_none() {
        // `factum --demo` on a computer without sample data: made first.
        let _ = factum_core::demo::ensure(&factum_core::paths::demo_db());
    }
    let _ = CONFIG.set(Config {
        db: factum_core::paths::db(arg(&args, "--db").map(PathBuf::from).as_deref(), demo),
        language,
    });

    let mut app = QGuiApplication::new();
    // The Wayland app id and the .desktop file share the package name (Omarchy convention).
    QGuiApplication::set_desktop_file_name(&QString::from("factum"));
    if let Some(a) = app.as_mut() {
        a.set_application_name(&QString::from("factum"));
    }
    QQuickStyle::set_style(&QString::from("Basic"));

    let mut engine = QQmlApplicationEngine::new();
    let url = match arg(&args, "--qml-dir") {
        Some(dir) => QUrl::from_local_file(&QString::from(format!("{dir}/Main.qml"))),
        None => QUrl::from(&QString::from("qrc:/qml/Main.qml")),
    };
    let Some(mut eng) = engine.as_mut() else {
        std::process::exit(1)
    };
    eng.as_mut().load(&url);
    if !harness::ffi::has_root_window(&eng) {
        eprintln!("factum-app: could not load the interface (Main.qml)");
        std::process::exit(1);
    }
    if let Some(prefix) = shots {
        let scenario = arg(&args, "--scenario").unwrap_or_else(|| "still".into());
        harness::ffi::install_shots(eng.as_mut(), &QString::from(prefix), &QString::from(scenario));
    }
    if let Some(app) = app.as_mut() {
        std::process::exit(app.exec());
    }
}
