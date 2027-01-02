//! Block 7: the database. One SQLite file (`quiet-type.db`, `mello.db` up to 1.1.3) in the data folder, never in git.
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
        // 2. One model can serve many languages (languages design, 2026-12-14).
        //    Existing installs keep their language; `recommended` now comes from the catalog.
        M::up(
            "CREATE TABLE model_languages (
                model_id TEXT NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                language TEXT NOT NULL,
                PRIMARY KEY (model_id, language)
            );
            INSERT INTO model_languages (model_id, language) SELECT id, language FROM models;
            ALTER TABLE models DROP COLUMN language;
            ALTER TABLE models DROP COLUMN recommended;",
        ),
        // 3. A dictation tidied into what you meant keeps your exact words too.
        M::up("ALTER TABLE transcripts ADD COLUMN said TEXT;"),
    ])
}

/// Opens (or creates) the database at `path` and brings it up to the latest schema.
pub fn open(path: &Path) -> anyhow::Result<Connection> {
    let mut conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    // Foreign keys are off by default in SQLite; switch them on for every connection.
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // Several threads keep their own connection (the worker, a voice being loaded). When two
    // write at once, wait for the other instead of failing at once with "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // WAL: writing history never blocks reading it.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    // A deleted dictation is overwritten with zeros, not just marked free: it can't be read
    // back out of the file later.
    conn.pragma_update(None, "secure_delete", "ON")?;
    migrations().to_latest(&mut conn).map_err(|e| match e {
        rusqlite_migration::Error::MigrationDefinition(rusqlite_migration::MigrationDefinitionError::DatabaseTooFarAhead) => anyhow::anyhow!(
            "A newer version of Quiet Type has been used on this computer, and this older one can't read its settings and history. Nothing is lost: install the newest version from https://quiet-type.pages.dev and everything is there again."
        ),
        e => anyhow::Error::from(e).context("upgrading the database"),
    })?;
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
    fn data_from_a_newer_version_says_what_to_do_and_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quiet-type.db");
        let conn = open(&path).unwrap();
        let now: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        conn.pragma_update(None, "user_version", now + 1).unwrap();
        drop(conn);
        let said = format!("{:#}", open(&path).unwrap_err());
        assert!(said.contains("newest version"), "{said}");
        let conn = Connection::open(&path).unwrap();
        assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), now + 1);
    }

    #[test]
    fn fresh_db_has_every_table_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mello.db");
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap(); // second open: nothing left to apply
        assert_eq!(
            tables(&conn),
            vec!["meta", "model_files", "model_languages", "models", "privacy_log", "settings", "transcripts"]
        );
    }

    /// The owner's real mello.db was made by migration 1 only. Upgrading must lose nothing.
    #[test]
    fn a_second_connection_waits_for_the_first_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mello.db");
        let first = open(&path).unwrap();
        let second = open(&path).unwrap();
        first.execute_batch("BEGIN IMMEDIATE; INSERT INTO settings (key, value_json) VALUES ('a', '1');").unwrap();
        let writer = std::thread::spawn(move || second.execute("INSERT INTO settings (key, value_json) VALUES ('b', '2')", []));
        std::thread::sleep(std::time::Duration::from_millis(300));
        first.execute_batch("COMMIT;").unwrap();
        writer.join().unwrap().expect("the second write waited and went through");
    }

    #[test]
    fn migration_2_keeps_english_install_and_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mello.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", "ON").unwrap();
            migrations().to_version(&mut conn, 1).unwrap();
            conn.execute_batch(
                "INSERT INTO models (id, family, language, display_name, licence, source_url, recommended)
                     VALUES ('whisper-base-en', 'whisper', 'en', 'Whisper base', 'MIT', 'u', 0);
                 INSERT INTO model_files VALUES ('whisper-base-en', 'ggml-base.en.bin', 1, 'aa');
                 INSERT INTO transcripts (duration_ms, language, model_id, text, latency_ms)
                     VALUES (1, 'en', 'whisper-base-en', 'kept', 1);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let ids: Vec<String> = repo::installed_models(&conn, "en").unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["whisper-base-en"], "the installed English model is still found");
        let history = repo::recent_transcripts(&conn, 10).unwrap();
        assert_eq!(history[0].text, "kept");
        assert_eq!(history[0].model_id.as_deref(), Some("whisper-base-en"));
        let files: i64 = conn.query_row("SELECT count(*) FROM model_files", [], |r| r.get(0)).unwrap();
        assert_eq!(files, 1);
    }

    #[test]
    fn foreign_keys_are_switched_on() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("mello.db")).unwrap();
        let on: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(on, 1);
    }
}
