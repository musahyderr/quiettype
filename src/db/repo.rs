//! Reading and writing mello's tables. Every SQL statement lives in this one file.

use rusqlite::{OptionalExtension, params};

pub use super::Connection;

/// A model as stored in `models`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRow {
    pub id: String,
    pub family: String,
    pub language: String,
    pub display_name: String,
    pub licence: String,
    pub source_url: String,
    pub recommended: bool,
}

/// One file belonging to a model, as stored in `model_files`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFileRow {
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// A dictation about to be saved.
#[derive(Debug, Clone)]
pub struct NewTranscript {
    pub duration_ms: u64,
    pub language: String,
    pub model_id: Option<String>,
    pub text: String,
    pub latency_ms: u64,
    pub app_name: Option<String>,
}

/// A saved dictation.
#[derive(Debug, Clone)]
pub struct Transcript {
    pub id: i64,
    pub created_at: String,
    pub duration_ms: u64,
    pub language: String,
    pub model_id: Option<String>,
    pub text: String,
    pub latency_ms: u64,
    pub app_name: Option<String>,
}

/// Saves one dictation and returns its id.
pub fn insert_transcript(conn: &Connection, t: &NewTranscript) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO transcripts (duration_ms, language, model_id, text, latency_ms, app_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![t.duration_ms as i64, t.language, t.model_id, t.text, t.latency_ms as i64, t.app_name],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The newest dictations first.
pub fn recent_transcripts(conn: &Connection, limit: u32) -> anyhow::Result<Vec<Transcript>> {
    let mut stmt = conn.prepare(
        "SELECT id, created_at, duration_ms, language, model_id, text, latency_ms, app_name
         FROM transcripts ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(Transcript {
            id: r.get(0)?,
            created_at: r.get(1)?,
            duration_ms: r.get::<_, i64>(2)? as u64,
            language: r.get(3)?,
            model_id: r.get(4)?,
            text: r.get(5)?,
            latency_ms: r.get::<_, i64>(6)? as u64,
            app_name: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Writes one line to the privacy receipt: every time mello itself uses the internet.
pub fn record_privacy(conn: &Connection, host: &str, purpose: &str, detail: &str) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO privacy_log (host, purpose, detail) VALUES (?1, ?2, ?3)",
        params![host, purpose, detail],
    )?;
    Ok(())
}

/// A setting, or `None` if it was never set.
pub fn get_setting(conn: &Connection, key: &str) -> anyhow::Result<Option<serde_json::Value>> {
    let raw: Option<String> = conn
        .query_row("SELECT value_json FROM settings WHERE key = ?1", [key], |r| r.get(0))
        .optional()?;
    Ok(match raw {
        Some(text) => Some(serde_json::from_str(&text)?),
        None => None,
    })
}

/// Sets (or replaces) a setting.
pub fn set_setting(conn: &Connection, key: &str, value: &serde_json::Value) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
        params![key, value.to_string()],
    )?;
    Ok(())
}

/// Removes a setting, so the app asks for it again.
pub fn forget_setting(conn: &Connection, key: &str) -> anyhow::Result<()> {
    conn.execute("DELETE FROM settings WHERE key = ?1", [key])?;
    Ok(())
}

/// Records an installed model and its files. Installing again replaces the file list.
pub fn upsert_model(conn: &Connection, m: &ModelRow, files: &[ModelFileRow]) -> anyhow::Result<()> {
    let tx = conn.unchecked_transaction()?; // all or nothing
    tx.execute(
        "INSERT INTO models (id, family, language, display_name, licence, source_url, recommended)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET family = excluded.family, language = excluded.language,
             display_name = excluded.display_name, licence = excluded.licence,
             source_url = excluded.source_url, recommended = excluded.recommended",
        params![m.id, m.family, m.language, m.display_name, m.licence, m.source_url, m.recommended],
    )?;
    tx.execute("DELETE FROM model_files WHERE model_id = ?1", [&m.id])?;
    for f in files {
        tx.execute(
            "INSERT INTO model_files (model_id, file_name, size_bytes, sha256) VALUES (?1, ?2, ?3, ?4)",
            params![m.id, f.file_name, f.size_bytes as i64, f.sha256],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Installed models for one language, recommended first.
pub fn installed_models(conn: &Connection, language: &str) -> anyhow::Result<Vec<ModelRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, family, language, display_name, licence, source_url, recommended
         FROM models WHERE language = ?1 ORDER BY recommended DESC, id",
    )?;
    let rows = stmt.query_map([language], |r| {
        Ok(ModelRow {
            id: r.get(0)?,
            family: r.get(1)?,
            language: r.get(2)?,
            display_name: r.get(3)?,
            licence: r.get(4)?,
            source_url: r.get(5)?,
            recommended: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = super::super::open(&dir.path().join("mello.db")).unwrap();
        (dir, conn)
    }

    fn base_en() -> (ModelRow, Vec<ModelFileRow>) {
        (
            ModelRow {
                id: "whisper-base-en".into(),
                family: "whisper".into(),
                language: "en".into(),
                display_name: "Whisper base (English)".into(),
                licence: "MIT".into(),
                source_url: "https://huggingface.co/ggerganov/whisper.cpp".into(),
                recommended: false,
            },
            vec![
                ModelFileRow { file_name: "ggml-base.en.bin".into(), size_bytes: 147_964_211, sha256: "a".repeat(64) },
                ModelFileRow { file_name: "extra.txt".into(), size_bytes: 10, sha256: "b".repeat(64) },
            ],
        )
    }

    #[test]
    fn transcript_round_trip() {
        let (_d, conn) = db();
        let (m, f) = base_en();
        upsert_model(&conn, &m, &f).unwrap();
        let id = insert_transcript(
            &conn,
            &NewTranscript {
                duration_ms: 3_200,
                language: "en".into(),
                model_id: Some("whisper-base-en".into()),
                text: "hello world".into(),
                latency_ms: 1_800,
                app_name: Some("notepad.exe".into()),
            },
        )
        .unwrap();
        let rows = recent_transcripts(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].text, "hello world");
        assert_eq!(rows[0].app_name.as_deref(), Some("notepad.exe"));
        assert!(rows[0].created_at.ends_with('Z'), "UTC time, got {}", rows[0].created_at);
    }

    #[test]
    fn setting_round_trip() {
        let (_d, conn) = db();
        assert_eq!(get_setting(&conn, "language").unwrap(), None);
        set_setting(&conn, "language", &json!("en")).unwrap();
        assert_eq!(get_setting(&conn, "language").unwrap(), Some(json!("en")));
        set_setting(&conn, "language", &json!("ur")).unwrap(); // overwrite, not duplicate
        assert_eq!(get_setting(&conn, "language").unwrap(), Some(json!("ur")));
        forget_setting(&conn, "language").unwrap();
        assert_eq!(get_setting(&conn, "language").unwrap(), None);
    }

    #[test]
    fn deleting_a_model_removes_its_files_rows_and_keeps_history() {
        let (_d, conn) = db();
        let (m, f) = base_en();
        upsert_model(&conn, &m, &f).unwrap();
        insert_transcript(&conn, &NewTranscript {
            duration_ms: 1, language: "en".into(), model_id: Some(m.id.clone()),
            text: "kept".into(), latency_ms: 1, app_name: None,
        }).unwrap();
        conn.execute("DELETE FROM models WHERE id = ?1", [&m.id]).unwrap();
        let files: i64 = conn.query_row("SELECT count(*) FROM model_files", [], |r| r.get(0)).unwrap();
        assert_eq!(files, 0, "file rows go with their model");
        let rows = recent_transcripts(&conn, 10).unwrap();
        assert_eq!(rows[0].text, "kept", "history stays");
        assert_eq!(rows[0].model_id, None, "but no longer points at the deleted model");
    }

    #[test]
    fn installed_models_filters_by_language() {
        let (_d, conn) = db();
        let (m, f) = base_en();
        upsert_model(&conn, &m, &f).unwrap();
        upsert_model(&conn, &m, &f).unwrap(); // installing twice is harmless
        assert_eq!(installed_models(&conn, "en").unwrap().len(), 1);
        assert!(installed_models(&conn, "ur").unwrap().is_empty());
    }

    #[test]
    fn privacy_log_records_downloads() {
        let (_d, conn) = db();
        record_privacy(&conn, "huggingface.co", "model download", "whisper-base-en").unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM privacy_log", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }
}
