//! Block 4: speech to text. Every engine (Whisper now, Parakeet later) fits the same
//! `Transcriber` shape, so the rest of mello never needs to know which one is running.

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

/// Whether this version of mello has an engine for a model family.
pub fn can_run(family: &str) -> bool {
    matches!(family, "whisper")
}

/// Loads the right engine for a catalog model from `dir` (its folder under `models\`).
/// Every file's fingerprint is checked first: a damaged or changed file is never loaded.
pub fn load_engine(info: &ModelInfo, dir: &Path) -> anyhow::Result<Box<dyn Transcriber>> {
    for f in info.files {
        verify(&dir.join(f.name), f.sha256)?;
    }
    match info.family {
        "whisper" => {
            let file = info.files[0].name;
            Ok(Box::new(whisper::WhisperEngine::load(info.id, &dir.join(file))?))
        }
        other => anyhow::bail!("mello can't run {other} models yet"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_model_is_refused_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        std::fs::write(dir.path().join(info.files[0].name), b"not a model").unwrap();
        let err = load_engine(info, dir.path()).err().unwrap();
        assert!(err.to_string().contains("fingerprint"), "{err}");
    }

    #[test]
    fn missing_model_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        let err = load_engine(info, dir.path()).err().unwrap();
        assert!(err.to_string().contains("missing"), "{err}");
    }
}
