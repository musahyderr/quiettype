//! Reading and writing mello's tables. Every SQL statement lives in this one file.

use rusqlite::{OptionalExtension, params};

pub use super::Connection;

/// A model as stored in `models`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRow {
    pub id: String,
    pub family: String,
    pub display_name: String,
    pub licence: String,
    pub source_url: String,
    /// Every language this model serves (stored in `model_languages`).
    pub languages: Vec<String>,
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
    /// Your exact words, when `text` is what you meant.
    pub said: Option<String>,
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
    /// Your exact words, when `text` is what you meant.
    pub said: Option<String>,
}

/// Saves one dictation and returns its id.
pub fn insert_transcript(conn: &Connection, t: &NewTranscript) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO transcripts (duration_ms, language, model_id, text, latency_ms, app_name, said)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![t.duration_ms as i64, t.language, t.model_id, t.text, t.latency_ms as i64, t.app_name, t.said],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The newest dictations first.
pub fn recent_transcripts(conn: &Connection, limit: u32) -> anyhow::Result<Vec<Transcript>> {
    let mut stmt = conn.prepare(
        "SELECT id, created_at, duration_ms, language, model_id, text, latency_ms, app_name, said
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
            said: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Deletes every dictation except the newest `keep`. Returns how many were deleted.
pub fn delete_all_but_newest(conn: &Connection, keep: usize) -> anyhow::Result<usize> {
    let n = conn.execute(
        "DELETE FROM transcripts WHERE id NOT IN (SELECT id FROM transcripts ORDER BY id DESC LIMIT ?1)",
        [keep as i64],
    )?;
    Ok(n)
}

/// Deletes one dictation. Returns whether it was there.
pub fn delete_transcript(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.execute("DELETE FROM transcripts WHERE id = ?1", [id])? > 0)
}

/// One dictation, by id.
pub fn transcript(conn: &Connection, id: i64) -> anyhow::Result<Option<Transcript>> {
    Ok(recent_transcripts(conn, u32::MAX)?.into_iter().find(|t| t.id == id))
}

/// How many dictations your history holds.
pub fn transcript_count(conn: &Connection) -> anyhow::Result<u64> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM transcripts", [], |r| r.get(0))?;
    Ok(n as u64)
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
        "INSERT INTO models (id, family, display_name, licence, source_url)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET family = excluded.family,
             display_name = excluded.display_name, licence = excluded.licence,
             source_url = excluded.source_url",
        params![m.id, m.family, m.display_name, m.licence, m.source_url],
    )?;
    tx.execute("DELETE FROM model_languages WHERE model_id = ?1", [&m.id])?;
    for lang in &m.languages {
        tx.execute("INSERT INTO model_languages (model_id, language) VALUES (?1, ?2)", params![m.id, lang])?;
    }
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

/// Forgets an installed model. Its files and languages go with it, and dictations it wrote
/// are kept without its name (the tables' ON DELETE rules; foreign keys are on in `open`).
pub fn delete_model(conn: &Connection, id: &str) -> anyhow::Result<()> {
    conn.execute("DELETE FROM models WHERE id = ?1", [id])?;
    Ok(())
}

/// Installed models that serve one language.
pub fn installed_models(conn: &Connection, language: &str) -> anyhow::Result<Vec<ModelRow>> {
    let mut stmt = conn.prepare(
        "SELECT m.id, m.family, m.display_name, m.licence, m.source_url
         FROM models m JOIN model_languages l ON l.model_id = m.id
         WHERE l.language = ?1 ORDER BY m.id",
    )?;
    let rows = stmt
        .query_map([language], |r| {
            Ok(ModelRow {
                id: r.get(0)?,
                family: r.get(1)?,
                display_name: r.get(2)?,
                licence: r.get(3)?,
                source_url: r.get(4)?,
                languages: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|mut row| {
            row.languages = model_languages(conn, &row.id)?;
            Ok(row)
        })
        .collect()
}

/// The languages an installed model serves.
fn model_languages(conn: &Connection, model_id: &str) -> anyhow::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT language FROM model_languages WHERE model_id = ?1 ORDER BY language")?;
    let langs = stmt.query_map([model_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(langs)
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
                display_name: "Whisper base (English)".into(),
                licence: "MIT".into(),
                source_url: "https://huggingface.co/ggerganov/whisper.cpp".into(),
                languages: vec!["en".into()],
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
                said: Some("um hello".into()),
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
    fn only_the_newest_dictations_are_kept() {
        let (_d, conn) = db();
        for i in 0..10 {
            let t = NewTranscript { duration_ms: 1, language: "en".into(), model_id: None, text: format!("n{i}"), latency_ms: 1, app_name: None, said: None };
            insert_transcript(&conn, &t).unwrap();
        }
        assert_eq!(delete_all_but_newest(&conn, 7).unwrap(), 3);
        let left: Vec<String> = recent_transcripts(&conn, 100).unwrap().into_iter().map(|t| t.text).collect();
        assert_eq!(left, ["n9", "n8", "n7", "n6", "n5", "n4", "n3"]);
        assert_eq!(delete_all_but_newest(&conn, 7).unwrap(), 0);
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
            text: "kept".into(), latency_ms: 1, app_name: None, said: None,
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
    fn a_deleted_model_is_forgotten_but_its_dictations_stay() {
        let (_d, conn) = db();
        let (m, f) = base_en();
        upsert_model(&conn, &m, &f).unwrap();
        conn.execute(
            "INSERT INTO transcripts (duration_ms, language, model_id, text, latency_ms) VALUES (1000, 'en', ?1, 'hello', 5)",
            [&m.id],
        )
        .unwrap();
        delete_model(&conn, &m.id).unwrap();
        assert!(installed_models(&conn, "en").unwrap().is_empty());
        let files: i64 = conn.query_row("SELECT COUNT(*) FROM model_files", [], |r| r.get(0)).unwrap();
        assert_eq!(files, 0, "its file list goes too");
        let kept: (String, Option<String>) =
            conn.query_row("SELECT text, model_id FROM transcripts", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(kept, ("hello".into(), None), "the dictation stays, without the voice's name");
        delete_model(&conn, &m.id).unwrap(); // deleting twice is harmless
    }

    #[test]
    fn installed_v3_serves_every_v3_language() {
        let (_d, conn) = db();
        let v3 = ModelRow {
            id: "parakeet-tdt-0.6b-v3".into(),
            family: "parakeet".into(),
            display_name: "Parakeet v3".into(),
            licence: "CC BY 4.0".into(),
            source_url: "u".into(),
            languages: crate::catalog::PARAKEET_V3_LANGS.iter().map(|l| l.to_string()).collect(),
        };
        upsert_model(&conn, &v3, &[]).unwrap();
        for lang in ["de", "uk", "mt"] {
            assert_eq!(installed_models(&conn, lang).unwrap().len(), 1, "{lang}: no second download needed");
        }
        assert!(installed_models(&conn, "hi").unwrap().is_empty());
        upsert_model(&conn, &v3, &[]).unwrap(); // installing again doesn't duplicate languages
        assert_eq!(installed_models(&conn, "de").unwrap().len(), 1);
    }

    #[test]
    fn privacy_log_records_downloads() {
        let (_d, conn) = db();
        record_privacy(&conn, "huggingface.co", "model download", "whisper-base-en").unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM privacy_log", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }
}
