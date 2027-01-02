//! OpenAI's Whisper, run by whisper.cpp (through the `whisper-rs` crate).

use std::path::Path;

use super::Transcriber;
use anyhow::Context;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Above this "probably nobody spoke" score (0 to 1), a piece of text is thrown away.
const NO_SPEECH_LIMIT: f32 = 0.6;

/// How much of Whisper's 30-second window to encode for a clip of `samples` (16 kHz).
/// Whisper normally encodes all 30 s, even for a 3 s clip. Encoding only what was spoken (50
/// frames a second, plus 64 spare) measured 2.5x faster on Hindi and Urdu with the same accuracy.
fn window_for(samples: usize) -> i32 {
    let frames = (samples as f32 / 16_000.0 * 50.0).ceil() as i32 + 64;
    frames.min(FULL_WINDOW)
}

/// Whisper's whole 30-second window.
const FULL_WINDOW: i32 = 1500;

/// Does a long phrase (20 letters, about four words) come twice? With a window cut to the clip,
/// Whisper sometimes writes the whole sentence again. Letters, not words, so it also works for
/// languages without spaces.
fn says_it_twice(text: &str) -> bool {
    const PHRASE: usize = 20;
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let mut first_at = std::collections::HashMap::new();
    letters.windows(PHRASE).enumerate().any(|(i, phrase)| i - *first_at.entry(phrase).or_insert(i) >= PHRASE)
}

/// The most text pieces ("tokens") Whisper may write for a clip of `samples` (16 kHz).
/// Nobody says more than about 5 words a second, about 8 tokens; this allows 12, plus 16.
/// Without a cap, Whisper given half a second of sound can make up text until its limit of
/// 224, then start over up to five times: 12 to 24 s on a laptop, for words nobody said.
fn tokens_for(samples: usize) -> i32 {
    (samples as f32 / 16_000.0 * 12.0).ceil() as i32 + 16
}

/// A loaded Whisper model, ready to transcribe.
pub struct WhisperEngine {
    model_id: String,
    ctx: WhisperContext,
    threads: i32,
    /// The language you speak (ISO code). Whisper is told it, so it never has to guess.
    language: String,
    /// Your words, given to Whisper as a short "earlier text" so it leans towards their spelling.
    prompt: Option<String>,
}

impl WhisperEngine {
    /// Loads the model file into memory (takes a second or two; done once at start-up).
    /// `gpu`: run on the graphics card (only has an effect in builds with the `gpu` feature).
    pub fn load(model_id: &str, path: &Path, language: &str, gpu: bool) -> anyhow::Result<Self> {
        if !path.exists() {
            anyhow::bail!("Model file not found: {}", path.display());
        }
        // Route whisper.cpp's own chatter into Rust's (silent) logging instead of the console.
        whisper_rs::install_logging_hooks();
        let path_str = path.to_str().context("model path is not valid text")?;
        let mut ctx_params = WhisperContextParameters::default();
        ctx_params.use_gpu(gpu);
        let ctx = WhisperContext::new_with_params(path_str, ctx_params)
            .with_context(|| format!("Couldn't load the Whisper model at {}", path.display()))?;
        Ok(Self { model_id: model_id.to_string(), ctx, threads: super::thread_count(), language: language.to_string(), prompt: None })
    }
}

impl WhisperEngine {
    /// One pass over the clip, encoding `window` frames.
    fn listen(&self, audio_16k: &[f32], window: i32) -> anyhow::Result<String> {
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(&self.language)); // we know the language: don't make Whisper guess
        params.set_n_threads(self.threads);
        params.set_no_context(true); // each clip stands alone
        params.set_audio_ctx(window);
        params.set_max_tokens(tokens_for(audio_16k.len()));
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if self.model_id == crate::catalog::HINGLISH {
            // How its makers taught it: no time marks, everything in one piece. With time marks
            // it got the first words of a clip wrong.
            params.set_no_timestamps(true);
            params.set_single_segment(true);
        } else if let Some(prompt) = &self.prompt {
            params.set_initial_prompt(prompt);
        }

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
}

impl Transcriber for WhisperEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let window = window_for(audio_16k.len());
        let text = self.listen(audio_16k, window)?;
        // Said twice, or written twice? The full window is slower but doesn't start over, so it
        // is asked only then, and what you really said twice stays.
        if window < FULL_WINDOW && says_it_twice(&text) { self.listen(audio_16k, FULL_WINDOW) } else { Ok(text) }
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn use_words(&mut self, words: &[String]) {
        self.prompt = whisper_prompt(words);
    }
}

/// Whisper reads a prompt as text that came just before the clip. A plain list of your
/// words is enough to make it spell them your way.
fn whisper_prompt(words: &[String]) -> Option<String> {
    (!words.is_empty()).then(|| format!("{}.", words.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_en() -> std::path::PathBuf {
        crate::paths::models_dir().join("whisper-base-en").join("ggml-base.en.bin")
    }

    #[test]
    fn word_list_becomes_a_short_prompt() {
        assert_eq!(whisper_prompt(&["Priya Raman".into(), "NEET".into()]).as_deref(), Some("Priya Raman, NEET."));
        assert_eq!(whisper_prompt(&[]), None);
    }

    #[test]
    fn text_is_capped_by_how_long_the_clip_is() {
        assert_eq!(tokens_for(8_000), 22); // half a second: a few words at most
        assert_eq!(tokens_for(16_000 * 10), 136); // ten seconds: room for fast speech
        assert!(tokens_for(16_000 * 30) < 448, "under Whisper's own limit for a full window");
    }

    #[test]
    fn a_sentence_written_twice_is_noticed() {
        assert!(says_it_twice("Di kepulauan dan danau, Anda tidak perlu kapal. Di kepulauan dan danau, Anda tidak"));
        assert!(!says_it_twice("Tell Sam the meeting is on Monday, and tell Sam to bring the budget."));
        assert!(!says_it_twice("no no no, wait, wait"));
        assert!(!says_it_twice(""));
    }

    #[test]
    fn window_fits_the_clip() {
        assert_eq!(window_for(10 * 16_000), 564, "10 s: 500 frames + 64 spare");
        assert_eq!(window_for(0), 64);
        assert_eq!(window_for(40 * 16_000), 1500, "never more than Whisper's 30 s");
    }

    #[test]
    fn missing_model_file_is_a_clear_error() {
        let err = WhisperEngine::load("x", Path::new("nope.bin"), "en", false).err().unwrap();
        assert!(err.to_string().contains("Model file not found"));
    }

    #[test]
    #[ignore = "needs models/whisper-base-en/ggml-base.en.bin"]
    fn silence_gives_no_words() {
        let mut e = WhisperEngine::load("whisper-base-en", &base_en(), "en", false).unwrap();
        let text = e.transcribe(&vec![0.0; 16_000]).unwrap();
        assert_eq!(crate::typing::clean_text(&text), "", "got {text:?}");
        assert_eq!(e.model_id(), "whisper-base-en");
    }
}
