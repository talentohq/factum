//! `Core`: everything the window does goes through here.
//!
//! - `run('["invoice","show","2026-045"]')` runs the same command as the CLI, in-process, and
//!   returns the same JSON envelope an agent sees. The window computes nothing itself.
//! - `revision` goes up every time the database changes, whether the window, the CLI or the agent
//!   changed it: screens then ask again. A thread watches `PRAGMA data_version` on its own connection.
//! - `t("Invoices")` and `tn(n, "%1 invoice", "%1 invoices")` translate the interface (`i18n.rs`).
//! - `money`, `amount`, `date`, `percent`, `decimal`: the language's formats, from the core.

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use factum_core::formats::Format;
use factum_core::{Db, money};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(i32, revision, READ, NOTIFY)]
        #[qproperty(bool, demo, READ, CONSTANT)]
        #[qproperty(bool, has_database, READ, NOTIFY)]
        #[qproperty(QString, today, READ, CONSTANT)]
        type Core = super::CoreRust;

        /// A factum command: `args` is a JSON array of strings. Returns the JSON envelope.
        #[qinvokable]
        fn run(self: Pin<&mut Core>, args: &QString) -> QString;
        /// Checks the database again now (in addition to the watcher thread).
        #[qinvokable]
        fn poke(self: Pin<&mut Core>);
        /// Creates the (empty) database if it does not exist: "fill it in later" still lets you work.
        #[qinvokable]
        fn ensure_database(self: Pin<&mut Core>);
        #[qinvokable]
        fn t(self: &Core, english: &QString) -> QString;
        /// Singular or plural according to the language (CLDR), with `%1` filled in.
        #[qinvokable]
        fn tn(self: &Core, n: i32, one: &QString, many: &QString) -> QString;
        /// The text in English and every language, for searching (palette).
        #[qinvokable]
        fn every_language(self: &Core, english: &QString) -> QString;
        /// One of factum's messages (error, warning, history) in the window's language.
        #[qinvokable]
        fn msg(self: &Core, english: &QString) -> QString;
        /// "3200.00" + "EUR" → "3.200,00 €"
        #[qinvokable]
        fn money(self: &Core, decimal: &QString, currency: &QString) -> QString;
        /// "3200.00" → "3.200,00"
        #[qinvokable]
        fn amount(self: &Core, decimal: &QString) -> QString;
        /// "32" → "32", "2.5" → "2,5"
        #[qinvokable]
        fn decimal(self: &Core, decimal: &QString) -> QString;
        /// What the person typed ("12,5", "1.200,50") as factum reads it ("12.5", "1200.50").
        #[qinvokable]
        fn read_number(self: &Core, typed: &QString) -> QString;
        /// Opens a file, folder or `mailto:` link with the desktop's own choice (`xdg-open`, as
        /// the rest of Omarchy does). False if it could not even start: the window then asks Qt.
        #[qinvokable]
        fn open_external(self: &Core, url: &QString) -> bool;
        #[qinvokable]
        fn date(self: &Core, iso: &QString) -> QString;
        #[qinvokable]
        fn percent(self: &Core, rate: &QString) -> QString;
    }

    impl cxx_qt::Threading for Core {}
    impl cxx_qt::Initialize for Core {}
}

pub struct CoreRust {
    revision: i32,
    demo: bool,
    has_database: bool,
    today: QString,
    format: Format,
}

impl Default for CoreRust {
    fn default() -> Self {
        let cfg = crate::config();
        let format = Format::load(&cfg.language)
            .or_else(|_| Format::load("en"))
            .expect("the English format is embedded");
        Self {
            revision: 0,
            demo: factum_core::paths::is_demo(&cfg.db),
            has_database: cfg.db.exists(),
            today: QString::from(factum_core::today().as_str()),
            format,
        }
    }
}

impl cxx_qt::Initialize for qobject::Core {
    fn initialize(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        let path = crate::config().db.clone();
        std::thread::Builder::new()
            .name("core-watch".into())
            .spawn(move || {
                let mut conn: Option<rusqlite::Connection> = None;
                let mut last: Option<i64> = None;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    if conn.is_none() && path.exists() {
                        conn = Db::open_read_only(&path).ok();
                        if conn.is_some() && thread.queue(|c| c.poke()).is_err() {
                            break;
                        }
                    }
                    let Some(c) = &conn else { continue };
                    let v: Option<i64> = c.pragma_query_value(None, "data_version", |r| r.get(0)).ok();
                    if v.is_some() && last.is_some() && v != last && thread.queue(|c| c.poke()).is_err() {
                        break;
                    }
                    last = v.or(last);
                }
            })
            .ok();
    }
}

impl qobject::Core {
    pub fn run(mut self: Pin<&mut Self>, args: &QString) -> QString {
        let args: Vec<String> = match serde_json::from_str(&args.to_string()) {
            Ok(a) => a,
            Err(e) => {
                let env = serde_json::json!({"ok": false, "exit": 2,
                    "error": {"code": "bad_call", "message": format!("The window sent a bad call: {e}")}});
                return QString::from(env.to_string());
            }
        };
        let db = crate::config().db.clone();
        let env = factum_cli::call(&db, &args);
        // What the window just did shows up now, without waiting for the watcher.
        if env["exit"] == 0 && factum_cli::writes(&args) {
            self.as_mut().poke();
        }
        QString::from(env.to_string())
    }

    pub fn ensure_database(mut self: Pin<&mut Self>) {
        let db = crate::config().db.clone();
        if !db.exists() && factum_core::Db::open(&db, factum_core::Actor::Human).is_ok() {
            self.as_mut().poke();
        }
    }

    pub fn poke(mut self: Pin<&mut Self>) {
        let exists = crate::config().db.exists();
        if exists != self.has_database {
            self.as_mut().rust_mut().has_database = exists;
            self.as_mut().has_database_changed();
        }
        let n = self.revision + 1;
        self.as_mut().rust_mut().revision = n;
        self.as_mut().revision_changed();
    }

    pub fn t(&self, english: &QString) -> QString {
        QString::from(crate::strings().t(&english.to_string()).as_str())
    }

    pub fn every_language(&self, english: &QString) -> QString {
        QString::from(crate::i18n::in_every_language(&english.to_string()).as_str())
    }

    pub fn msg(&self, english: &QString) -> QString {
        QString::from(crate::strings().msg(&english.to_string()).as_str())
    }

    pub fn tn(&self, n: i32, one: &QString, many: &QString) -> QString {
        QString::from(
            crate::strings()
                .tn(n as i64, &one.to_string(), &many.to_string())
                .as_str(),
        )
    }

    pub fn money(&self, decimal: &QString, currency: &QString) -> QString {
        match money::parse_cents(&decimal.to_string()) {
            Some(c) => QString::from(self.format.money(c, &currency.to_string()).as_str()),
            None => decimal.clone(),
        }
    }

    pub fn amount(&self, decimal: &QString) -> QString {
        match money::parse_cents(&decimal.to_string()) {
            Some(c) => QString::from(self.format.amount(c).as_str()),
            None => decimal.clone(),
        }
    }

    pub fn decimal(&self, decimal: &QString) -> QString {
        QString::from(self.format.decimal(&decimal.to_string()).as_str())
    }

    pub fn read_number(&self, typed: &QString) -> QString {
        QString::from(self.format.read_typed(&typed.to_string()).as_str())
    }

    pub fn open_external(&self, url: &QString) -> bool {
        // Not in screenshot mode: nothing may open on the desktop there.
        if crate::shots_mode() {
            return true;
        }
        match std::process::Command::new("xdg-open").arg(url.to_string()).spawn() {
            Ok(mut child) => {
                // Reaped in the background so it doesn't linger as a zombie.
                std::thread::spawn(move || child.wait());
                true
            }
            Err(_) => false,
        }
    }

    pub fn date(&self, iso: &QString) -> QString {
        let s = iso.to_string();
        if s.is_empty() {
            return QString::default();
        }
        QString::from(self.format.date(&s).as_str())
    }

    pub fn percent(&self, rate: &QString) -> QString {
        QString::from(self.format.percent(&rate.to_string()).as_str())
    }
}

#[cfg(test)]
mod tests {
    /// The arguments of a call starting at `open` (right after the parenthesis): for each
    /// argument, the string literals it contains (`c ? "a" : "b"` yields both).
    fn call_args(src: &str, open: usize) -> Vec<Vec<String>> {
        let (mut args, mut cur, mut depth) = (vec![], vec![], 0);
        let mut chars = src[open..].chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    let mut lit = String::new();
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => lit.push(chars.next().unwrap_or('\\')),
                            '"' => break,
                            c => lit.push(c),
                        }
                    }
                    if depth == 0 {
                        cur.push(lit);
                    }
                }
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => args.push(std::mem::take(&mut cur)),
                _ => {}
            }
        }
        args.push(cur);
        args
    }

    /// The QML phrases: those in `F.t(…)`, `F.tf(…)`, `Core.t(…)`, and separately the pairs in
    /// `F.tn(n, "one", "many")`.
    type Keys = (Vec<(String, String)>, Vec<(String, String, String)>);

    fn qml_keys() -> Keys {
        let (mut plain, mut plural) = (vec![], vec![]);
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/qml")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|x| x != "qml") {
                continue;
            }
            let file = path.file_name().unwrap().to_string_lossy().to_string();
            let src = std::fs::read_to_string(&path).unwrap();
            for (i, o) in src.match_indices("F.tn(") {
                let args = call_args(&src, i + o.len());
                if let (Some([one]), Some([many])) = (args.get(1).map(Vec::as_slice), args.get(2).map(Vec::as_slice)) {
                    plural.push((file.clone(), one.clone(), many.clone()));
                }
            }
            for opener in ["F.t(", "F.tf(", "Core.t("] {
                for (i, _) in src.match_indices(opener) {
                    // `F.tn(` and `F.tf(` also start with `F.t`: only a parenthesis right after counts.
                    for key in call_args(&src, i + opener.len()).into_iter().next().unwrap_or_default() {
                        plain.push((file.clone(), key));
                    }
                }
            }
        }
        (plain, plural)
    }

    /// Every interface text is in every language factum ships, and plurals have the forms the
    /// language needs: a new screen can't ship half-translated.
    #[test]
    fn every_interface_text_is_in_every_language() {
        let (plain, plural) = qml_keys();
        assert!(plain.len() > 300 && !plural.is_empty(), "phrase extraction works");
        let mut missing = vec![];
        for (lang, src) in crate::i18n::EMBEDDED {
            let table: toml::Table = src.parse().unwrap_or_else(|e| panic!("{lang}.toml: {e}"));
            for (file, key) in &plain {
                if !table.contains_key(key) {
                    missing.push(format!("{lang} · {file}: {key}"));
                }
            }
            for (file, one, many) in &plural {
                let needs: &[&str] = match *lang {
                    "pl" => &["one", "few", "many"],
                    _ => &["one", "other"],
                };
                let ok = match table.get(many) {
                    Some(toml::Value::Table(t)) => needs.iter().all(|f| t.contains_key(*f)),
                    Some(toml::Value::String(_)) => *lang != "pl" && table.get(one).is_some_and(|v| v.is_str()),
                    _ => false,
                };
                if !ok {
                    missing.push(format!("{lang} · {file}: plural {many} ({})", needs.join(", ")));
                }
            }
            // Nothing extra: a key the QML no longer uses is text nobody will see.
            let used: std::collections::HashSet<&str> = plain
                .iter()
                .map(|(_, k)| k.as_str())
                .chain(plural.iter().flat_map(|(_, o, m)| [o.as_str(), m.as_str()]))
                .chain(crate::i18n::CODE_KEYS.iter().copied())
                .collect();
            for k in table.keys() {
                if !used.contains(k.as_str()) && k != "messages" {
                    missing.push(format!("{lang}: unused `{k}`"));
                }
            }
        }
        assert!(missing.is_empty(), "share/app/i18n:\n{}", missing.join("\n"));
    }
}
