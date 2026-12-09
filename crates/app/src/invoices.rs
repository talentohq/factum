//! `Invoices`: the core's invoice list as a `QAbstractListModel`.
//!
//! - Rows come from `factum_core::invoices::list`, same as `factum invoice list`.
//! - Updates itself when another process (the CLI, the agent) writes to the database: a thread
//!   watches `PRAGMA data_version` on its own connection and requests `refresh` on the Qt thread.
//! - `refresh` changes as little as possible: if it's the same invoices in the same order, it only
//!   signals the rows that changed (`dataChanged`) and the view keeps its cursor and scroll. If
//!   the set or the order changes, it does a full reload (`modelReset`) and the QML restores the cursor.

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant, QVector};
use factum_core::invoices::{self, ListQuery};
use factum_core::{Actor, Db, money};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qvector.h");
        type QVector_i32 = cxx_qt_lib::QVector<i32>;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY)]
        /// All invoices, whatever the filter (the sidebar counts them).
        #[qproperty(i32, total, READ, NOTIFY)]
        /// Text that filters the list ("/" in the window): number, client, amount, status.
        #[qproperty(QString, filter, READ, NOTIFY)]
        #[qproperty(QString, error_code, READ, NOTIFY)]
        #[qproperty(QString, error, READ, NOTIFY)]
        #[qproperty(i32, resets, READ, NOTIFY)]
        #[qproperty(i32, updates, READ, NOTIFY)]
        type Invoices = super::InvoicesRust;

        #[qinvokable]
        fn refresh(self: Pin<&mut Invoices>);
        #[qinvokable]
        fn set_filter_text(self: Pin<&mut Invoices>, text: &QString);
        /// Row of an invoice (`2026-045`, `D-52`) or -1.
        #[qinvokable]
        fn row_of(self: &Invoices, ident: &QString) -> i32;
        #[qinvokable]
        fn ident_at(self: &Invoices, row: i32) -> QString;
        /// Screenshot mode only: records full payment of an invoice from another connection, as the CLI would.
        #[qinvokable]
        fn test_external_payment(self: &Invoices, ident: &QString) -> bool;
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut Invoices>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut Invoices>);
        #[inherit]
        fn index(self: &Invoices, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[qsignal]
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut Invoices>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QVector_i32,
        );
    }

    extern "RustQt" {
        #[cxx_override]
        #[cxx_name = "data"]
        fn data(self: &Invoices, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &Invoices, parent: &QModelIndex) -> i32;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &Invoices) -> QHash_i32_QByteArray;
    }

    impl cxx_qt::Threading for Invoices {}
    impl cxx_qt::Initialize for Invoices {}
}

const ROLES: [&str; 7] = ["ident", "client", "country", "rel", "status", "amount", "currency"];
const USER_ROLE: i32 = 0x0100;

/// A row as it is drawn. Comparing two rows tells whether it needs repainting.
#[derive(Clone, PartialEq, Eq)]
struct Row {
    ident: String,
    client: String,
    country: String,
    rel: String,
    status: String,
    amount: String,
    currency: String,
}

impl Row {
    fn field(&self, i: usize) -> &str {
        [
            &self.ident,
            &self.client,
            &self.country,
            &self.rel,
            &self.status,
            &self.amount,
            &self.currency,
        ][i]
    }
}

/// `error_code` is the code of the last error ("no_database"…) or "". `resets` and `updates`
/// count full reloads and single-row changes (checked by the screenshot test).
#[derive(Default)]
pub struct InvoicesRust {
    count: i32,
    total: i32,
    filter: QString,
    error_code: QString,
    error: QString,
    resets: i32,
    updates: i32,
    rows: Vec<Row>,
}

/// Lowercase without accents, to search ("Gómez" is found with "gomez").
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            x => x,
        })
        .collect()
}

fn load() -> factum_core::Result<Vec<Row>> {
    let cfg = crate::config();
    let db = Db::open_existing(&cfg.db, Actor::Human)?;
    let today = factum_core::today();
    let page = invoices::list(&db.conn, &ListQuery::default(), &today)?;
    let lang = cfg.language.as_str();
    let format = factum_core::formats::Format::load(lang).or_else(|_| factum_core::formats::Format::load("en"))?;
    let strings = crate::strings();
    let rel = |r: &invoices::InvoiceRow| {
        let x = invoices::relative(r, &today);
        match &x.date {
            Some(d) => strings.t(x.one).replace("%1", &format.short_date(d)),
            None if x.one == x.many => strings.t(x.one),
            None => strings.tn(x.n, x.one, x.many),
        }
    };
    Ok(page
        .items
        .iter()
        .map(|r| Row {
            ident: r.id.clone(),
            client: r.client.name.clone(),
            country: r.client.country.clone(),
            rel: rel(r),
            status: r.status.as_str().into(),
            // What the client pays (total − withholding); if partly paid, what's left.
            amount: invoices::people_amount(
                if r.paid_cents > 0 && r.outstanding_cents > 0 {
                    r.outstanding_cents
                } else {
                    r.payable_cents
                },
                lang,
            ),
            currency: money::currency_symbol(&r.currency).into(),
        })
        .collect())
}

impl cxx_qt::Initialize for qobject::Invoices {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().refresh();
        let thread = self.qt_thread();
        let path = crate::config().db.clone();
        std::thread::Builder::new()
            .name("db-watch".into())
            .spawn(move || {
                // `data_version` changes when ANOTHER connection commits: exactly what we want
                // to see (the CLI, the agent). If the database doesn't exist yet, wait for it.
                let mut conn: Option<rusqlite::Connection> = None;
                let mut last: Option<i64> = None;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    if conn.is_none() && path.exists() {
                        conn = Db::open_read_only(&path).ok();
                        if conn.is_some() && thread.queue(|m| m.refresh()).is_err() {
                            break;
                        }
                    }
                    let Some(c) = &conn else { continue };
                    let v: Option<i64> = c.pragma_query_value(None, "data_version", |r| r.get(0)).ok();
                    if v.is_some() && last.is_some() && v != last && thread.queue(|m| m.refresh()).is_err() {
                        break;
                    }
                    last = v.or(last);
                }
            })
            .ok();
    }
}

impl qobject::Invoices {
    pub fn set_filter_text(mut self: Pin<&mut Self>, text: &QString) {
        if self.filter == *text {
            return;
        }
        self.as_mut().rust_mut().filter = text.clone();
        self.as_mut().filter_changed();
        self.as_mut().refresh();
    }

    pub fn refresh(mut self: Pin<&mut Self>) {
        let new = match load() {
            Ok(rows) => {
                self.as_mut().set_error("", "");
                let all = rows.len() as i32;
                if all != self.total {
                    self.as_mut().rust_mut().total = all;
                    self.as_mut().total_changed();
                }
                // Every word typed must appear in the row (accents and case aside).
                let words: Vec<String> = fold(&self.filter.to_string())
                    .split_whitespace()
                    .map(str::to_string)
                    .collect();
                rows.into_iter()
                    .filter(|r| {
                        let hay = fold(&format!(
                            "{} {} {} {} {}",
                            r.ident, r.client, r.country, r.rel, r.amount
                        ));
                        words.iter().all(|w| hay.contains(w.as_str()))
                    })
                    .collect()
            }
            Err(e) => {
                let hint = e.hint.clone().map(|h| format!("\n{h}")).unwrap_or_default();
                self.as_mut().set_error(&e.code, &format!("{}{hint}", e.message));
                vec![]
            }
        };
        let same_shape = new.len() == self.rows.len() && new.iter().zip(&self.rows).all(|(a, b)| a.ident == b.ident);
        if same_shape {
            let changed: Vec<usize> = (0..new.len()).filter(|&i| new[i] != self.rows[i]).collect();
            if changed.is_empty() {
                return;
            }
            self.as_mut().rust_mut().rows = new;
            let roles = QVector::<i32>::default();
            for i in changed {
                let idx = self.index(i as i32, 0, &QModelIndex::default());
                self.as_mut().data_changed(&idx, &idx, &roles);
            }
            let n = self.updates + 1;
            self.as_mut().rust_mut().updates = n;
            self.as_mut().updates_changed();
        } else {
            self.as_mut().begin_reset_model();
            self.as_mut().rust_mut().rows = new;
            self.as_mut().end_reset_model();
            let n = self.resets + 1;
            self.as_mut().rust_mut().resets = n;
            self.as_mut().resets_changed();
        }
        let n = self.rows.len() as i32;
        if n != self.count {
            self.as_mut().rust_mut().count = n;
            self.as_mut().count_changed();
        }
    }

    fn set_error(mut self: Pin<&mut Self>, code: &str, msg: &str) {
        if self.error_code.to_string() == code && self.error.to_string() == msg {
            return;
        }
        self.as_mut().rust_mut().error_code = QString::from(code);
        self.as_mut().rust_mut().error = QString::from(msg);
        self.as_mut().error_code_changed();
        self.as_mut().error_changed();
    }

    pub fn row_of(&self, ident: &QString) -> i32 {
        let s = ident.to_string();
        self.rows.iter().position(|r| r.ident == s).map_or(-1, |i| i as i32)
    }

    pub fn ident_at(&self, row: i32) -> QString {
        self.rows
            .get(row as usize)
            .map(|r| QString::from(r.ident.as_str()))
            .unwrap_or_default()
    }

    pub fn test_external_payment(&self, ident: &QString) -> bool {
        if !crate::shots_mode() {
            return false;
        }
        let run = || -> factum_core::Result<()> {
            // A fresh connection, like another process. Writes the payment row directly: this only
            // tests that the window sees the change.
            let db = Db::open_existing(&crate::config().db, Actor::Agent)?;
            let id = invoices::resolve(&db.conn, &ident.to_string())?;
            let doc = invoices::show(&db.conn, id, &factum_core::today())?;
            let due = money::parse_cents(&doc.totals.due).unwrap_or(0);
            db.conn.execute(
                "INSERT INTO payments (invoice_id, date, amount, reference, created_at) VALUES (?1, ?2, ?3, 'harness', ?4)",
                rusqlite::params![id, factum_core::today(), due, factum_core::db::now_utc()],
            )?;
            factum_core::audit::record(
                &db.conn,
                Actor::Agent,
                "payment.test",
                "invoice",
                Some(id),
                "Test payment (screenshot harness)",
                None,
            )
        };
        run().is_ok()
    }

    pub fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(r) = self.rows.get(index.row() as usize) else {
            return QVariant::default();
        };
        let i = (role - USER_ROLE) as usize;
        if i >= ROLES.len() {
            return QVariant::default();
        }
        QVariant::from(&QString::from(r.field(i)))
    }

    pub fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    pub fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut h = QHash::<QHashPair_i32_QByteArray>::default();
        for (i, name) in ROLES.iter().enumerate() {
            h.insert(USER_ROLE + i as i32, QByteArray::from(*name));
        }
        h
    }
}
