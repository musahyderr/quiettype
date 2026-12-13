//! Block 9: Parakeet, NVIDIA's English speech model, run through sherpa-onnx.
//! Needs four files in one folder: encoder, decoder, joiner (the model) and tokens.txt (its word pieces).

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};

use super::Transcriber;

/// The four files Parakeet needs, all in the model's folder.
const FILES: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

pub struct ParakeetEngine {
    model_id: String,
    recognizer: OfflineRecognizer,
}

/// The sherpa-onnx DLL every Parakeet call goes through.
const RUNTIME_DLL: &str = "sherpa-onnx-c-api.dll";

/// Tells Windows where to load the sherpa-onnx DLLs from: next to mello.exe when they're
/// there (an installed mello), otherwise the build folder (tests while developing).
/// Must run before the first sherpa-onnx call (see build.rs).
fn point_windows_at_runtime() -> anyhow::Result<()> {
    use windows::Win32::System::LibraryLoader::SetDllDirectoryW;
    use windows::core::HSTRING;

    let beside_exe = std::env::current_exe()?.parent().map(Path::to_path_buf);
    let build_dir = Some(std::path::PathBuf::from(env!("MELLO_BUILD_PROFILE_DIR")));
    let dir = [beside_exe, build_dir]
        .into_iter()
        .flatten()
        .find(|d| d.join(RUNTIME_DLL).is_file())
        .ok_or_else(|| anyhow::anyhow!("{RUNTIME_DLL} not found next to mello.exe; Parakeet can't start"))?;
    // SAFETY: plain Win32 call with a valid, owned string.
    unsafe { SetDllDirectoryW(&HSTRING::from(dir.as_os_str()))? };
    Ok(())
}

impl ParakeetEngine {
    /// Loads Parakeet from `dir`. Takes a second or two: the model is read into memory once.
    pub fn load(model_id: &str, dir: &Path) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        point_windows_at_runtime()?;
        let path = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());

        let mut config = OfflineRecognizerConfig::default();
        config.model_config.transducer = OfflineTransducerModelConfig {
            encoder: path(FILES[0]),
            decoder: path(FILES[1]),
            joiner: path(FILES[2]),
        };
        config.model_config.tokens = path(FILES[3]);
        // "nemo_transducer": Parakeet was made with NVIDIA's NeMo toolkit, and is a transducer.
        config.model_config.model_type = Some("nemo_transducer".into());
        config.model_config.num_threads = super::thread_count();
        config.model_config.debug = false;

        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow::anyhow!("Couldn't start Parakeet from {}", dir.display()))?;
        Ok(Self { model_id: model_id.to_string(), recognizer })
    }
}

impl Transcriber for ParakeetEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        // A fresh stream per clip, so one clip never leaks into the next.
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, audio_16k);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("Parakeet returned no result"))?;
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
    fn parakeet_missing_file_is_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = ParakeetEngine::load("parakeet-tdt-0.6b-v2-en", dir.path()).err().unwrap();
        assert!(err.to_string().contains("encoder.int8.onnx"), "{err}");
    }

    #[test]
    #[ignore = "needs models/parakeet-tdt-0.6b-v2-en (download it through mello's first run)"]
    fn silence_gives_no_words() {
        let dir = crate::paths::models_dir().join("parakeet-tdt-0.6b-v2-en");
        let mut engine = ParakeetEngine::load("parakeet-tdt-0.6b-v2-en", &dir).unwrap();
        let text = engine.transcribe(&vec![0.0f32; 16_000 * 2]).unwrap();
        assert_eq!(crate::typing::clean_text(&text), "");
    }
}
