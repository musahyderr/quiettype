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

/// Downloads (or re-checks) a model's files, showing progress.
/// Files already present with the right fingerprint are kept; only missing or damaged ones are fetched.
pub fn fetch(info: &ModelInfo, conn: &Connection) -> anyhow::Result<()> {
    if looks_downloaded(info) {
        println!("Checking the {} files already on this laptop...", info.display_name);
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
    Ok(())
}

/// Loads a model; if that fails (a file missing or damaged on disk), repairs it once and
/// tries again. Without this, a damaged file would stop mello on every start.
pub fn load_with_repair<T>(
    mut load: impl FnMut() -> anyhow::Result<T>,
    mut repair: impl FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<T> {
    match load() {
        Ok(engine) => Ok(engine),
        Err(first) => {
            println!("The model's files are missing or damaged ({first:#}). Fetching them again...");
            repair().map_err(|e| e.context(format!("Couldn't repair the model ({first:#})")))?;
            load()
        }
    }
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
        let tag = if m.recommended_in(&language) { "  (recommended)" } else { "" };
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

    fetch(info, conn)?;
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
        assert!(offered[0].recommended_in("en"));
    }

    // Review finding: a damaged model used to lock you out until you found --choose-model.
    #[test]
    fn damaged_model_is_repaired_once_then_loads() {
        let mut loads = 0;
        let mut repairs = 0;
        let got = load_with_repair(
            || { loads += 1; if loads == 1 { anyhow::bail!("doesn't match its fingerprint") } else { Ok("engine") } },
            || { repairs += 1; Ok(()) },
        )
        .unwrap();
        assert_eq!((got, loads, repairs), ("engine", 2, 1));
    }

    #[test]
    fn healthy_model_is_not_downloaded_again() {
        let mut repairs = 0;
        let got = load_with_repair(|| Ok(7), || { repairs += 1; Ok(()) }).unwrap();
        assert_eq!((got, repairs), (7, 0));
    }

    #[test]
    fn failed_repair_says_what_happened() {
        let err = load_with_repair::<()>(|| anyhow::bail!("file missing"), || anyhow::bail!("no internet"))
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("file missing") && msg.contains("no internet"), "{msg}");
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
