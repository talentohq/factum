//! The SQLite database: opening it, bringing it up to date with numbered migrations, and backups.
//!
//! - Each migration is a `migrations/NNNN_*.sql` file and runs in a transaction.
//! - The version lives in `PRAGMA user_version`.
//! - Before migrating a database that has data, a copy is made in `backups/` (with `VACUUM INTO`,
//!   which gives a consistent file even if another connection is open).
//! - A database from a newer version than this binary is left untouched: conflict error.

use crate::audit::{self, Actor};
use crate::error::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};

/// Migrations in order. Adding one = adding a line here plus its file; never edit an old one.
const MIGRATIONS: &[(i64, &str, &str)] = &[(1, "init", include_str!("../migrations/0001_init.sql"))];

pub const SCHEMA_VERSION: i64 = MIGRATIONS[MIGRATIONS.len() - 1].0;

pub struct Db {
    pub conn: Connection,
    pub path: PathBuf,
}

/// Current instant in UTC, with seconds: `2026-11-24T10:31:05Z`.
/// With `FACTUM_TODAY` (tests, screenshots, demos), the day is that one and the time is real,
/// so "today" and the timestamps don't contradict each other.
pub fn now_utc() -> String {
    let t = time::OffsetDateTime::now_utc();
    let stamp = t
        .format(&time::macros::format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
        ))
        .unwrap_or_default();
    match std::env::var("FACTUM_TODAY") {
        Ok(d) if d.len() == 10 && crate::invoices::days_between(&d, &d).is_some() => format!("{d}{}", &stamp[10..]),
        _ => stamp,
    }
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // WAL: the window can read while the CLI (or the agent) writes.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    Ok(())
}

impl Db {
    /// Opens (or creates) the database and brings it up to date.
    pub fn open(path: &Path, actor: Actor) -> Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        configure(&conn)?;
        let mut db = Db {
            conn,
            path: path.to_path_buf(),
        };
        db.migrate(actor)?;
        Ok(db)
    }

    /// Opens an existing database without creating it. If it doesn't exist, errors with a hint.
    pub fn open_existing(path: &Path, actor: Actor) -> Result<Db> {
        if !path.exists() {
            return Err(Error::not_found(
                "no_database",
                format!("There is no factum database at {}.", path.display()),
            )
            .hint("Start with your details: open the window (`factum`), or `factum issuer set --name … --country … --vat-id … --address … --city … --iban …`. To look around first: `factum demo`, then `factum --demo invoice list`."));
        }
        Self::open(path, actor)
    }

    /// Read-only connection, for watching changes from the window.
    pub fn open_read_only(path: &Path) -> Result<Connection> {
        let conn =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(conn)
    }

    pub fn version(&self) -> Result<i64> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    fn migrate(&mut self, actor: Actor) -> Result<()> {
        self.migrate_with(MIGRATIONS, actor)
    }

    fn migrate_with(&mut self, migrations: &[(i64, &str, &str)], actor: Actor) -> Result<()> {
        let latest = migrations[migrations.len() - 1].0;
        let current = self.version()?;
        if current > latest {
            return Err(Error::conflict(
                "database_newer",
                format!(
                    "The database is version {current} but this factum only knows up to {latest}. It was left untouched."
                ),
            )
            .hint("Update factum to the latest version."));
        }
        if current == latest {
            return Ok(());
        }
        if current > 0 {
            self.backup(&format!("before-migration-v{current}-to-v{latest}"))?;
        }
        // Foreign keys off while migrating: rebuilding a table (DROP + RENAME) with them on would
        // cascade-delete the rows that depend on it. They are checked at the end.
        self.conn.pragma_update(None, "foreign_keys", "OFF")?;
        let result = self.run_migrations(migrations, current, actor);
        self.conn.pragma_update(None, "foreign_keys", "ON")?;
        result
    }

    fn run_migrations(&mut self, migrations: &[(i64, &str, &str)], current: i64, actor: Actor) -> Result<()> {
        for (version, name, sql) in migrations.iter().filter(|(v, ..)| *v > current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql).map_err(|e| {
                Error::internal("migration_failed", format!("Migration {version} ({name}) failed: {e}"))
            })?;
            let broken: i64 = tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
            if broken > 0 {
                return Err(Error::internal(
                    "migration_failed",
                    format!("Migration {version} ({name}) left {broken} broken references; nothing was changed."),
                ));
            }
            tx.pragma_update(None, "user_version", version)?;
            audit::record(
                &tx,
                actor,
                "database.migrate",
                "database",
                None,
                &format!("Database schema updated to version {version} ({name})"),
                None,
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Full, consistent copy at `backups/YYYYMMDD-HHMMSS-<reason>.db`.
    pub fn backup(&self, reason: &str) -> Result<PathBuf> {
        let dir = crate::paths::backups_dir(&self.path);
        std::fs::create_dir_all(&dir)?;
        let stamp = now_utc()
            .replace(['-', ':'], "")
            .replace('T', "-")
            .trim_end_matches('Z')
            .to_string();
        let safe: String = reason
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
            .collect();
        let mut target = dir.join(format!("{stamp}-{safe}.db"));
        let mut n = 1;
        while target.exists() {
            n += 1;
            target = dir.join(format!("{stamp}-{safe}-{n}.db"));
        }
        self.conn.execute("VACUUM INTO ?1", [target.to_string_lossy()])?;
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_migrates_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.db");
        let db = Db::open(&path, Actor::System).unwrap();
        assert_eq!(db.version().unwrap(), SCHEMA_VERSION);
        let n: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM audit WHERE action = 'database.migrate'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, SCHEMA_VERSION);
        drop(db);
        // Reopening neither migrates again nor makes a backup.
        let db = Db::open(&path, Actor::System).unwrap();
        let n: i64 = db
            .conn
            .query_row("SELECT count(*) FROM audit", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, SCHEMA_VERSION);
        assert!(!crate::paths::backups_dir(&path).exists());
    }

    /// A database with data migrates without losing anything, with a backup first. Checked with a
    /// later migration that rebuilds `invoices` (DROP + RENAME), the risky kind: with foreign keys
    /// on, its lines and payments would be deleted in cascade.
    #[test]
    fn migrates_with_data_and_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(MIGRATIONS[0].2).unwrap();
            c.execute_batch(
                "PRAGMA user_version = 1;
                 INSERT INTO clients (id, slug, name, country, created_at) VALUES (1, 'acme', 'Acme', 'ES', 'x');
                 INSERT INTO invoices (id, status, number, client_id, currency, created_at, updated_at)
                   VALUES (7, 'issued', '2026-001', 1, 'EUR', 'x', 'x');
                 INSERT INTO invoice_lines (invoice_id, position, name, quantity, unit_price, vat_category, vat_rate)
                   VALUES (7, 1, 'Work', '1', 1000, 'S', '21');
                 INSERT INTO payments (invoice_id, date, amount, created_at) VALUES (7, '2026-01-02', 1210, 'x');",
            )
            .unwrap();
        }
        let rebuild = "CREATE TABLE invoices_new (id INTEGER PRIMARY KEY, kind TEXT NOT NULL DEFAULT 'invoice',
                           status TEXT NOT NULL, series TEXT NOT NULL DEFAULT 'invoice', number TEXT,
                           client_id INTEGER NOT NULL REFERENCES clients(id), currency TEXT NOT NULL,
                           created_at TEXT NOT NULL, updated_at TEXT NOT NULL, extra TEXT);
                       INSERT INTO invoices_new SELECT id, kind, status, series, number, client_id, currency,
                           created_at, updated_at, NULL FROM invoices;
                       DROP TABLE invoices;
                       ALTER TABLE invoices_new RENAME TO invoices;";
        let mut db = Db {
            conn: Connection::open(&path).unwrap(),
            path: path.clone(),
        };
        db.conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        db.migrate_with(&[MIGRATIONS[0], (2, "test rebuild", rebuild)], Actor::System)
            .unwrap();
        assert_eq!(db.version().unwrap(), 2);
        let count = |sql: &str| -> i64 { db.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM invoices WHERE id = 7"), 1);
        assert_eq!(
            count("SELECT count(*) FROM invoice_lines WHERE invoice_id = 7"),
            1,
            "no cascade delete"
        );
        assert_eq!(count("SELECT count(*) FROM payments WHERE invoice_id = 7"), 1);
        assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
        let fk: i64 = db.conn.pragma_query_value(None, "foreign_keys", |r| r.get(0)).unwrap();
        assert_eq!(fk, 1, "foreign keys are on again");
        assert_eq!(std::fs::read_dir(crate::paths::backups_dir(&path)).unwrap().count(), 1);
    }

    #[test]
    fn refuses_newer_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.db");
        {
            let c = Connection::open(&path).unwrap();
            c.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
        }
        let e = Db::open(&path, Actor::System).err().unwrap();
        assert_eq!(e.code, "database_newer");
        assert_eq!(e.exit_code(), 4);
    }

    #[test]
    fn backup_is_a_readable_copy() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("f.db"), Actor::System).unwrap();
        let copy = db.backup("test").unwrap();
        let c = Connection::open(&copy).unwrap();
        let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, SCHEMA_VERSION);
    }

    #[test]
    fn audit_cannot_be_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("f.db"), Actor::System).unwrap();
        assert!(db.conn.execute("UPDATE audit SET summary = 'x'", []).is_err());
        assert!(db.conn.execute("DELETE FROM audit", []).is_err());
    }

    #[test]
    fn missing_database_has_a_hint() {
        let e = Db::open_existing(Path::new("/nonexistent/factum.db"), Actor::Human)
            .err()
            .unwrap();
        assert_eq!(e.code, "no_database");
        assert!(e.hint.unwrap().contains("factum demo"));
    }
}
