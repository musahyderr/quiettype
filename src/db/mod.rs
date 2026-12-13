//! Block 7: the database. One SQLite file (`mello.db`) in the data folder, never in git.
//!
//! The tables are created and upgraded only by numbered migrations, appended to the end of
//! `MIGRATIONS`. Never edit or reorder an old one: every user's file must be able to upgrade
//! from whatever version it is at.

pub mod repo;

use std::path::Path;

use anyhow::Context;
pub use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

/// Every schema change, oldest first. Append only.
fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        // 1. The first schema (design doc, 2026-12-13).
        M::up(
            "CREATE TABLE meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE settings (
                key        TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            CREATE TABLE models (
                id           TEXT PRIMARY KEY,
                family       TEXT NOT NULL,
                language     TEXT NOT NULL,
                display_name TEXT NOT NULL,
                licence      TEXT NOT NULL,
                source_url   TEXT NOT NULL,
                recommended  INTEGER NOT NULL DEFAULT 0,
                installed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
            );
            CREATE TABLE model_files (
                model_id   TEXT NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                file_name  TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                sha256     TEXT NOT NULL,
                PRIMARY KEY (model_id, file_name)
            );
            CREATE TABLE transcripts (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
                duration_ms INTEGER NOT NULL,
                language    TEXT NOT NULL,
                model_id    TEXT REFERENCES models(id) ON DELETE SET NULL,
                text        TEXT NOT NULL,
                latency_ms  INTEGER NOT NULL,
                app_name    TEXT
            );
            CREATE INDEX transcripts_by_time ON transcripts(created_at);
            CREATE TABLE privacy_log (
                id      INTEGER PRIMARY KEY AUTOINCREMENT,
                at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
                host    TEXT NOT NULL,
                purpose TEXT NOT NULL,
                detail  TEXT NOT NULL DEFAULT ''
            );",
        ),
    ])
}

/// Opens (or creates) the database at `path` and brings it up to the latest schema.
pub fn open(path: &Path) -> anyhow::Result<Connection> {
    let mut conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    // Foreign keys are off by default in SQLite; switch them on for every connection.
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // WAL: writing history never blocks reading it.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    migrations().to_latest(&mut conn).context("upgrading mello.db")?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn migrations_are_valid() {
        assert!(migrations().validate().is_ok());
    }

    #[test]
    fn fresh_db_has_every_table_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mello.db");
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap(); // second open: nothing left to apply
        assert_eq!(
            tables(&conn),
            vec!["meta", "model_files", "models", "privacy_log", "settings", "transcripts"]
        );
    }

    #[test]
    fn foreign_keys_are_switched_on() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mello.db")).unwrap();
        let on: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(on, 1);
    }
}
