//! Dolphin, a speech model for 40 Asian languages by DataoceanAI and Tsinghua University,
//! run through sherpa-onnx (the same engine as Parakeet and SenseVoice). Two files: the model
//! and tokens.txt. It writes a whole clip in one pass, so it is quick. sherpa-onnx can't be
//! told the language: Dolphin works it out from the speech.

use std::path::Path;

use sherpa_onnx::{OfflineDolphinModelConfig, OfflineRecognizer, OfflineRecognizerConfig};

use super::Transcriber;

const FILES: [&str; 2] = ["model.int8.onnx", "tokens.txt"];

pub struct DolphinEngine {
    model_id: String,
    recognizer: OfflineRecognizer,
}

impl DolphinEngine {
    pub fn load(model_id: &str, dir: &Path) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        super::parakeet::point_windows_at_runtime()?;
        let path = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.dolphin = OfflineDolphinModelConfig { model: path(FILES[0]) };
        config.model_config.tokens = path(FILES[1]);
        config.model_config.num_threads = super::thread_count();
        config.model_config.debug = false;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow::anyhow!("Couldn't start Dolphin from {}", dir.display()))?;
        Ok(Self { model_id: model_id.to_string(), recognizer })
    }
}

impl Transcriber for DolphinEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, audio_16k);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("Dolphin returned no result"))?;
        Ok(result.text.trim().to_string())
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}
