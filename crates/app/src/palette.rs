//! `Palette`: the color tokens from `factum_core::theme` as QML colors, reloaded live when the
//! Omarchy theme changes. QML doesn't use it directly: `qml/Theme.qml` wraps it together with
//! the typography and spacing tokens.
//!
//! Watching: a thread rereads `colors.toml` every 400 ms and, if it changed, requests a reload
//! on the Qt thread. Omarchy switches themes by replacing files and symlinks, so rereading the
//! contents is more reliable than watching an inode.

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString};
use factum_core::theme::Tokens;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, name, READ, NOTIFY = changed)]
        #[qproperty(bool, dark, READ, NOTIFY = changed)]
        #[qproperty(i32, radius, READ, NOTIFY = changed)]
        #[qproperty(i32, radius_small, READ, NOTIFY = changed)]
        #[qproperty(QColor, bg, READ, NOTIFY = changed)]
        #[qproperty(QColor, surface, READ, NOTIFY = changed)]
        #[qproperty(QColor, text, READ, NOTIFY = changed)]
        #[qproperty(QColor, strong, READ, NOTIFY = changed)]
        #[qproperty(QColor, text2, READ, NOTIFY = changed)]
        #[qproperty(QColor, text3, READ, NOTIFY = changed)]
        #[qproperty(QColor, line, READ, NOTIFY = changed)]
        #[qproperty(QColor, line_strong, READ, NOTIFY = changed)]
        #[qproperty(QColor, fill_hover, READ, NOTIFY = changed)]
        #[qproperty(QColor, fill_cursor, READ, NOTIFY = changed)]
        #[qproperty(QColor, fill_selected, READ, NOTIFY = changed)]
        #[qproperty(QColor, fill_pressed, READ, NOTIFY = changed)]
        #[qproperty(QColor, accent, READ, NOTIFY = changed)]
        #[qproperty(QColor, accent_text, READ, NOTIFY = changed)]
        #[qproperty(QColor, accent_fill, READ, NOTIFY = changed)]
        #[qproperty(QColor, on_accent, READ, NOTIFY = changed)]
        #[qproperty(QColor, alert, READ, NOTIFY = changed)]
        #[qproperty(QColor, alert_text, READ, NOTIFY = changed)]
        #[qproperty(bool, alert_has_color, READ, NOTIFY = changed)]
        #[qproperty(QColor, alert_fill, READ, NOTIFY = changed)]
        #[qproperty(QColor, scrim, READ, NOTIFY = changed)]
        #[qproperty(QColor, paper, READ, NOTIFY = changed)]
        #[qproperty(QColor, paper_ink, READ, NOTIFY = changed)]
        type Palette = super::PaletteRust;

        #[qsignal]
        fn changed(self: Pin<&mut Palette>);

        /// Rereads the theme now (it also does so on its own when it changes).
        #[qinvokable]
        fn reload(self: Pin<&mut Palette>);
    }

    impl cxx_qt::Threading for Palette {}
    impl cxx_qt::Initialize for Palette {}
}

#[derive(Default)]
pub struct PaletteRust {
    name: QString,
    dark: bool,
    radius: i32,
    radius_small: i32,
    bg: QColor,
    surface: QColor,
    text: QColor,
    strong: QColor,
    text2: QColor,
    text3: QColor,
    line: QColor,
    line_strong: QColor,
    fill_hover: QColor,
    fill_cursor: QColor,
    fill_selected: QColor,
    fill_pressed: QColor,
    accent: QColor,
    accent_text: QColor,
    accent_fill: QColor,
    on_accent: QColor,
    alert: QColor,
    alert_text: QColor,
    alert_has_color: bool,
    alert_fill: QColor,
    scrim: QColor,
    paper: QColor,
    paper_ink: QColor,
    current: Option<Tokens>,
}

fn color(hex: &str) -> QColor {
    QColor::try_from(hex).unwrap_or_default()
}

/// Hyprland's `decoration:rounding`; 0 (square corners, the Omarchy default) if absent or in screenshot mode.
fn hypr_rounding() -> i32 {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() || crate::shots_mode() {
        return 0;
    }
    std::process::Command::new("hyprctl")
        .args(["-j", "getoption", "decoration:rounding"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| v.get("int")?.as_i64())
        .map_or(0, |v| v.clamp(0, 24) as i32)
}

impl cxx_qt::Initialize for qobject::Palette {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().reload();
        let thread = self.qt_thread();
        std::thread::Builder::new()
            .name("theme-watch".into())
            .spawn(move || {
                let read = || {
                    let colors = factum_core::theme::colors_path().and_then(|p| std::fs::read(p).ok());
                    (colors, factum_core::theme::theme_name())
                };
                let mut last = read();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let now = read();
                    if now != last {
                        last = now;
                        // If the object no longer exists, queue fails and the thread ends.
                        if thread.queue(|p| p.reload()).is_err() {
                            break;
                        }
                    }
                }
            })
            .ok();
    }
}

impl qobject::Palette {
    pub fn reload(mut self: Pin<&mut Self>) {
        let t = Tokens::load(hypr_rounding());
        if self.current.as_ref() == Some(&t) {
            return;
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.name = QString::from(t.name.as_str());
            r.dark = t.dark;
            r.radius = t.radius;
            r.radius_small = t.radius_small;
            r.bg = color(&t.bg);
            r.surface = color(&t.surface);
            r.text = color(&t.text);
            r.strong = color(&t.strong);
            r.text2 = color(&t.text2);
            r.text3 = color(&t.text3);
            r.line = color(&t.line);
            r.line_strong = color(&t.line_strong);
            r.fill_hover = color(&t.fill_hover);
            r.fill_cursor = color(&t.fill_cursor);
            r.fill_selected = color(&t.fill_selected);
            r.fill_pressed = color(&t.fill_pressed);
            r.accent = color(&t.accent);
            r.accent_text = color(&t.accent_text);
            r.accent_fill = color(&t.accent_fill);
            r.on_accent = color(&t.on_accent);
            r.alert = color(&t.alert);
            r.alert_text = color(&t.alert_text);
            r.alert_has_color = t.alert_has_color;
            r.alert_fill = color(&t.alert_fill);
            r.scrim = color(&t.scrim);
            r.paper = color(&t.paper);
            r.paper_ink = color(&t.paper_ink);
            r.current = Some(t);
        }
        self.changed();
    }
}
