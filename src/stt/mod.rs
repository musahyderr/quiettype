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
