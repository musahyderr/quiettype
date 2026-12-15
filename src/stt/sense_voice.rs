//! SenseVoice, Alibaba's speech model for Chinese, Cantonese, Japanese, Korean and English,
//! run through sherpa-onnx (the same engine as Parakeet). Two files in one folder: the model
//! and tokens.txt (its word pieces). Like Parakeet, it writes the whole clip in one pass, so
//! it is quick: far quicker than Whisper for these languages.

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig};

use super::Transcriber;

const FILES: [&str; 2] = ["model.int8.onnx", "tokens.txt"];

pub struct SenseVoiceEngine {
    model_id: String,
    recognizer: OfflineRecognizer,
    /// Cantonese: written in Traditional characters, as in Hong Kong (see `traditional`).
    traditional: bool,
}

impl SenseVoiceEngine {
    /// Loads SenseVoice from `dir`, told which language you speak ("zh", "yue", "ja", "ko",
    /// "en"): telling it beats letting it guess, which can pick a neighbouring language.
    pub fn load(model_id: &str, dir: &Path, language: &str) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        super::parakeet::point_windows_at_runtime()?;
        let path = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
            model: path(FILES[0]),
            language: Some(language.to_string()),
            // "Inverse text normalisation": punctuation, and numbers written as digits.
            use_itn: true,
        };
        config.model_config.tokens = path(FILES[1]);
        config.model_config.num_threads = super::thread_count();
        config.model_config.debug = false;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow::anyhow!("Couldn't start SenseVoice from {}", dir.display()))?;
        Ok(Self { model_id: model_id.to_string(), recognizer, traditional: language == "yue" })
    }
}

impl Transcriber for SenseVoiceEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, audio_16k);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("SenseVoice returned no result"))?;
        let text = result.text.trim();
        Ok(if self.traditional { super::traditional::to_traditional(text) } else { text.to_string() })
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}
