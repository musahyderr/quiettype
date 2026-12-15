//! Cohere Transcribe 2.0 nano, Cohere's speech model for 14 languages, run through
//! sherpa-onnx (the same engine as Parakeet). Three files: an encoder, a decoder and
//! tokens.txt. Unlike Dolphin and Omnilingual it is told which language to expect,
//! and writes punctuation.

use std::path::Path;

use sherpa_onnx::{OfflineCohereTranscribeModelConfig, OfflineRecognizer, OfflineRecognizerConfig};

use super::Transcriber;

const FILES: [&str; 3] = ["cohere-encoder.int8.onnx", "cohere-decoder.int8.onnx", "tokens.txt"];

pub struct CohereEngine {
    model_id: String,
    recognizer: OfflineRecognizer,
}

impl CohereEngine {
    pub fn load(model_id: &str, dir: &Path, language: &str) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        super::parakeet::point_windows_at_runtime()?;
        let path = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.cohere_transcribe = OfflineCohereTranscribeModelConfig {
            encoder: path(FILES[0]),
            decoder: path(FILES[1]),
            language: Some(language.to_string()),
            use_punct: true,
            use_itn: true,
        };
        config.model_config.tokens = path(FILES[2]);
        config.model_config.num_threads = super::thread_count();
        config.model_config.debug = false;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow::anyhow!("Couldn't start Cohere Transcribe from {}", dir.display()))?;
        Ok(Self { model_id: model_id.to_string(), recognizer })
    }
}

impl Transcriber for CohereEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, audio_16k);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("Cohere Transcribe returned no result"))?;
        Ok(result.text.trim().to_string())
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}
