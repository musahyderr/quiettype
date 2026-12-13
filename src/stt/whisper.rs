//! OpenAI's Whisper, run by whisper.cpp (through the `whisper-rs` crate).

use std::path::Path;

use super::Transcriber;
use anyhow::Context;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Above this "probably nobody spoke" score (0 to 1), a piece of text is thrown away.
const NO_SPEECH_LIMIT: f32 = 0.6;

/// A loaded Whisper model, ready to transcribe.
pub struct WhisperEngine {
    model_id: String,
    ctx: WhisperContext,
    threads: i32,
}

impl WhisperEngine {
    /// Loads the model file into memory (takes a second or two; done once at start-up).
    pub fn load(model_id: &str, path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            anyhow::bail!("Model file not found: {}", path.display());
        }
        // Route whisper.cpp's own chatter into Rust's (silent) logging instead of the console.
        whisper_rs::install_logging_hooks();
        let path_str = path.to_str().context("model path is not valid text")?;
        let ctx = WhisperContext::new_with_params(path_str, WhisperContextParameters::default())
            .with_context(|| format!("Couldn't load the Whisper model at {}", path.display()))?;
        // Use most of the CPU cores, but leave one free so the laptop stays responsive.
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let threads = cores.saturating_sub(1).clamp(1, 8) as i32;
        Ok(Self { model_id: model_id.to_string(), ctx, threads })
    }
}

impl Transcriber for WhisperEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some("en")); // we know the language: don't make Whisper guess
        params.set_n_threads(self.threads);
        params.set_no_context(true); // each clip stands alone
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        // A fresh "state" per clip: the model stays loaded, the scratch work starts clean.
        let mut state = self.ctx.create_state().context("Whisper couldn't start")?;
        state.full(params, audio_16k).context("Whisper failed on this clip")?;

        let mut text = Vec::new();
        for segment in state.as_iter() {
            // Whisper "hears" words like "you" in silence. It also scores each piece for how
            // likely it is that nobody was speaking; drop the pieces it thinks are empty.
            if segment.no_speech_probability() > NO_SPEECH_LIMIT {
                continue;
            }
            text.push(segment.to_str_lossy()?.trim().to_string());
        }
        Ok(text.join(" "))
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_en() -> std::path::PathBuf {
        crate::paths::models_dir().join("whisper-base-en").join("ggml-base.en.bin")
    }

    /// Until lesson 05 adds `clean_text`: drop Whisper's "[BLANK_AUDIO]" style tags.
    fn without_tags(s: &str) -> String {
        s.split_whitespace().filter(|w| !w.starts_with('[') && !w.starts_with('(')).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn missing_model_file_is_a_clear_error() {
        let err = WhisperEngine::load("x", Path::new("nope.bin")).err().unwrap();
        assert!(err.to_string().contains("Model file not found"));
    }

    #[test]
    #[ignore = "needs models/whisper-base-en/ggml-base.en.bin"]
    fn silence_gives_no_words() {
        let mut e = WhisperEngine::load("whisper-base-en", &base_en()).unwrap();
        let text = e.transcribe(&vec![0.0; 16_000]).unwrap();
        assert_eq!(without_tags(&text), "", "got {text:?}");
        assert_eq!(e.model_id(), "whisper-base-en");
    }
}
