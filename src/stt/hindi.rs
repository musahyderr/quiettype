//! AI4Bharat's IndicConformer for Hindi, run through sherpa-onnx (the same engine as Parakeet).
//! Two files: the model and vocab.txt. It writes a whole clip in one pass, in Hindi letters,
//! with no punctuation and numbers as words.

use std::path::Path;

use sherpa_onnx::{OfflineNemoEncDecCtcModelConfig, OfflineRecognizer, OfflineRecognizerConfig};

use super::Transcriber;

const FILES: [&str; 2] = ["model.int8.onnx", "vocab.txt"];

/// Quiet added before and after the clip (half a second at 16 kHz). Without it, a clip that
/// starts or ends in the middle of speech often came out as a word or two: 48% of words wrong
/// on 40 mixed Hindi-English clips, against 28% with it.
const QUIET: usize = 8_000;

fn with_quiet_around(audio_16k: &[f32]) -> Vec<f32> {
    let mut padded = vec![0.0; audio_16k.len() + 2 * QUIET];
    padded[QUIET..QUIET + audio_16k.len()].copy_from_slice(audio_16k);
    padded
}

pub struct HindiEngine {
    model_id: String,
    recognizer: OfflineRecognizer,
}

impl HindiEngine {
    pub fn load(model_id: &str, dir: &Path) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        super::parakeet::point_windows_at_runtime()?;
        let path = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.nemo_ctc = OfflineNemoEncDecCtcModelConfig { model: path(FILES[0]) };
        config.model_config.tokens = path(FILES[1]);
        config.model_config.num_threads = super::thread_count();
        config.model_config.debug = false;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow::anyhow!("Couldn't start the Hindi voice from {}", dir.display()))?;
        Ok(Self { model_id: model_id.to_string(), recognizer })
    }
}

impl Transcriber for HindiEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, &with_quiet_around(audio_16k));
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("The Hindi voice returned no result"))?;
        Ok(result.text.trim().to_string())
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clip_sits_between_two_quiet_halves() {
        let padded = with_quiet_around(&[0.5, -0.5]);
        assert_eq!(padded.len(), 2 + 2 * QUIET);
        assert_eq!(&padded[QUIET..QUIET + 2], &[0.5, -0.5]);
        assert!(padded[..QUIET].iter().chain(&padded[QUIET + 2..]).all(|&s| s == 0.0));
    }
}
