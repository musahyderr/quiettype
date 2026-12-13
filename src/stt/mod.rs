//! Block 4: speech to text. Every engine (Whisper now, Parakeet later) fits the same
//! `Transcriber` shape, so the rest of mello never needs to know which one is running.

pub mod parakeet;
pub mod whisper;

/// Anything that can turn 16 kHz mono audio into text.
pub trait Transcriber: Send {
    /// `audio_16k`: mono samples at 16 000 per second (what `audio::prep::prepare` gives).
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String>;
    /// Which model is loaded, e.g. "whisper-base-en". Saved with each transcript.
    fn model_id(&self) -> &str;
}

use std::path::Path;

use crate::catalog::ModelInfo;
use crate::download::verify;

/// How many CPU threads an engine uses: most of the cores, leaving one free so the laptop
/// stays responsive while it works.
pub fn thread_count() -> i32 {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    cores.saturating_sub(1).clamp(1, 8) as i32
}

/// Whether this version of mello has an engine for a model family.
pub fn can_run(family: &str) -> bool {
    matches!(family, "whisper" | "parakeet")
}

/// Loads the right engine for a catalog model from `dir` (its folder under `models\`).
/// Every file's fingerprint is checked first: a damaged or changed file is never loaded.
pub fn load_engine(info: &ModelInfo, dir: &Path, language: &str) -> anyhow::Result<Box<dyn Transcriber>> {
    // Checked first: an English-only model given Hindi would quietly type English instead.
    anyhow::ensure!(
        info.serves(language),
        "{} can't transcribe the language '{language}'. Pick another model with --choose-model.",
        info.display_name
    );
    for f in info.files {
        verify(&dir.join(f.name), f.sha256)?;
    }
    match info.family {
        "whisper" => {
            let file = info.files[0].name;
            Ok(Box::new(whisper::WhisperEngine::load(info.id, &dir.join(file), language)?))
        }
        "parakeet" => Ok(Box::new(parakeet::ParakeetEngine::load(info.id, dir)?)),
        other => anyhow::bail!("mello can't run {other} models yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_families_can_run() {
        assert!(can_run("whisper") && can_run("parakeet"));
        assert!(!can_run("something-else"));
    }

    #[test]
    #[ignore = "needs whisper-base-en and parakeet-tdt-0.6b-v2-en downloaded"]
    fn load_engine_picks_by_family() {
        for id in ["whisper-base-en", "parakeet-tdt-0.6b-v2-en"] {
            let info = crate::catalog::find(id).unwrap();
            let engine = load_engine(info, &crate::paths::models_dir().join(id), "en").unwrap();
            assert_eq!(engine.model_id(), id);
        }
    }

    #[test]
    fn english_model_refuses_other_language() {
        let dir = tempfile::tempdir().unwrap(); // empty: the language check comes before any file
        let info = crate::catalog::find("whisper-base-en").unwrap();
        let err = load_engine(info, dir.path(), "hi").err().unwrap();
        assert!(err.to_string().contains("hi"), "{err}");
    }

    #[test]
    fn damaged_model_is_refused_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        std::fs::write(dir.path().join(info.files[0].name), b"not a model").unwrap();
        let err = load_engine(info, dir.path(), "en").err().unwrap();
        assert!(err.to_string().contains("fingerprint"), "{err}");
    }

    #[test]
    fn missing_model_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        let err = load_engine(info, dir.path(), "en").err().unwrap();
        assert!(err.to_string().contains("missing"), "{err}");
    }
}
