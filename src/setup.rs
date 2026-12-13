//! First run: which language you'll speak, and which model to use for it.
//! Afterwards both are remembered in the `settings` table, so it only asks once.

use std::io::{BufRead, Write};

use serde_json::json;

use crate::catalog::{self, ModelInfo};
use crate::db::repo::{self, Connection};
use crate::download;

/// Languages mello can offer right now: (code, name).
pub const LANGUAGES: &[(&str, &str)] = &[("en", "English")];

/// Turns what you typed into a list position. Empty (just Enter) means the first, recommended one.
pub fn parse_choice(input: &str, count: usize) -> Option<usize> {
    let t = input.trim();
    if t.is_empty() {
        return Some(0);
    }
    let n: usize = t.parse().ok()?;
    (1..=count).contains(&n).then(|| n - 1)
}

/// The models to offer for a language: only ones this version can actually run.
pub fn offered(lang: &str) -> Vec<&'static ModelInfo> {
    catalog::for_language(lang).into_iter().filter(|m| crate::stt::can_run(m.family)).collect()
}

/// True if every file is already in place at the right size (a quick look; the full
/// fingerprint check still runs before the model is used).
fn looks_downloaded(info: &ModelInfo) -> bool {
    let dir = crate::paths::models_dir().join(info.id);
    info.files.iter().all(|f| std::fs::metadata(dir.join(f.name)).map(|m| m.len() == f.size_bytes).unwrap_or(false))
}

fn ask(question: &str) -> anyhow::Result<String> {
    print!("{question} ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line)
}

fn size_text(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round())
}

/// Returns the language and model to use, asking (and downloading) only when needed.
pub fn choose(conn: &Connection) -> anyhow::Result<(String, &'static ModelInfo)> {
    // 1. Language.
    let language = match repo::get_setting(conn, "language")?.and_then(|v| v.as_str().map(String::from)) {
        Some(lang) => lang,
        None => {
            println!("\nWhich language will you speak?");
            for (i, (_, name)) in LANGUAGES.iter().enumerate() {
                println!("  {}. {name}", i + 1);
            }
            let pick = loop {
                if let Some(i) = parse_choice(&ask("Choose a number [1]:")?, LANGUAGES.len()) {
                    break i;
                }
                println!("Please type one of the numbers above.");
            };
            let code = LANGUAGES[pick].0.to_string();
            repo::set_setting(conn, "language", &json!(code))?;
            code
        }
    };

    // 2. Model: the saved one if it's still installed, otherwise ask.
    let saved = repo::get_setting(conn, "model_id")?.and_then(|v| v.as_str().map(String::from));
    let installed = repo::installed_models(conn, &language)?;
    if let Some(info) = saved
        .as_deref()
        .filter(|id| installed.iter().any(|m| m.id == *id))
        .and_then(catalog::find)
    {
        return Ok((language, info));
    }

    let options = offered(&language);
    anyhow::ensure!(!options.is_empty(), "No models are available for language {language}");
    println!("\nChoose a speech model (downloaded once, then mello works offline):");
    for (i, m) in options.iter().enumerate() {
        let tag = if m.recommended { "  (recommended)" } else { "" };
        let size = if looks_downloaded(m) { "already downloaded".to_string() } else { size_text(m.total_bytes()) };
        println!("  {}. {}, {size}{tag}\n     {}", i + 1, m.display_name, m.blurb);
    }
    let pick = loop {
        if let Some(i) = parse_choice(&ask("Choose a number [1]:")?, options.len()) {
            break i;
        }
        println!("Please type one of the numbers above.");
    };
    let info = options[pick];

    if looks_downloaded(info) {
        println!("Checking the {} files already on this laptop (no internet needed)...", info.display_name);
    } else {
        println!("Downloading {} ({}) from {}", info.display_name, size_text(info.total_bytes()), info.source_url);
    }
    let mut last_shown = u64::MAX;
    download::download(info, &crate::paths::models_dir(), conn, &mut |done, total| {
        let pct = done * 100 / total.max(1);
        if pct != last_shown && (pct % 5 == 0) {
            print!("\r  {pct:>3}%  ({} of {})", size_text(done), size_text(total));
            let _ = std::io::stdout().flush();
            last_shown = pct;
        }
    })?;
    println!("\n  Done. Fingerprint checked.\n  Credit: {}", info.credit);
    repo::set_setting(conn, "model_id", &json!(info.id))?;
    Ok((language, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_models_mello_can_run_are_offered() {
        let offered = offered("en");
        assert!(!offered.is_empty());
        assert!(offered.iter().all(|m| crate::stt::can_run(m.family)), "never offer a download that can't be used");
    }

    #[test]
    fn english_offers_three_with_parakeet_recommended_first() {
        let offered = offered("en");
        assert_eq!(offered.len(), 3);
        assert_eq!(offered[0].id, "parakeet-tdt-0.6b-v2-en");
        assert!(offered[0].recommended);
    }

    #[test]
    fn enter_alone_picks_the_recommended_first_option() {
        assert_eq!(parse_choice("\r\n", 3), Some(0));
    }

    #[test]
    fn numbers_are_one_based_and_checked() {
        assert_eq!(parse_choice("2\n", 3), Some(1));
        assert_eq!(parse_choice("3", 3), Some(2));
        assert_eq!(parse_choice("0", 3), None);
        assert_eq!(parse_choice("4", 3), None);
        assert_eq!(parse_choice("two", 3), None);
    }

    #[test]
    fn saved_installed_model_is_used_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("mello.db")).unwrap();
        let info = catalog::find("whisper-base-en").unwrap();
        repo::set_setting(&conn, "language", &json!("en")).unwrap();
        repo::set_setting(&conn, "model_id", &json!(info.id)).unwrap();
        repo::upsert_model(
            &conn,
            &repo::ModelRow {
                id: info.id.into(), family: info.family.into(), language: "en".into(),
                display_name: info.display_name.into(), licence: info.licence.into(),
                source_url: info.source_url.into(), recommended: false,
            },
            &[],
        )
        .unwrap();
        // If this tried to ask a question, the test would hang on stdin; it must return at once.
        let (lang, chosen) = choose(&conn).unwrap();
        assert_eq!(lang, "en");
        assert_eq!(chosen.id, "whisper-base-en");
    }
}
