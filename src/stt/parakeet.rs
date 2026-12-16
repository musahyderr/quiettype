//! Block 9: Parakeet, NVIDIA's English speech model, run through sherpa-onnx.
//! Needs four files in one folder: encoder, decoder, joiner (the model) and tokens.txt (its word pieces).

use std::path::Path;

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};

use super::Transcriber;

/// The four files Parakeet needs, all in the model's folder.
const FILES: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

pub struct ParakeetEngine {
    model_id: String,
    dir: std::path::PathBuf,
    recognizer: OfflineRecognizer,
    /// Is `recognizer` the decoder that can take your word list?
    with_words: bool,
    /// Your words in sherpa-onnx's form ("Priya Raman/NEET"), or empty for none.
    hotwords: String,
}

/// How strongly Parakeet leans towards your words. Measured on test sentences: 1.5 fixed
/// fewer names than 3; 5 was no better. See docs/learn/13-word-list.md.
const HOTWORD_BOOST: f32 = 3.0;

/// Writes `bpe.vocab` next to `tokens.txt`. sherpa-onnx uses it to split your words into the
/// same word pieces Parakeet knows. It's made from `tokens.txt` itself (each piece with a
/// score, earlier pieces first), so nothing extra is downloaded.
fn write_vocab(dir: &Path) -> anyhow::Result<std::path::PathBuf> {
    let tokens = std::fs::read_to_string(dir.join("tokens.txt"))?;
    let vocab = vocab_from_tokens(&tokens);
    let path = dir.join("bpe.vocab");
    std::fs::write(&path, vocab)?;
    Ok(path)
}

/// `"▁t 1"` → `"▁t\t-1"`: the piece, a tab, and a score that is higher for earlier pieces.
fn vocab_from_tokens(tokens: &str) -> String {
    tokens
        .lines()
        .filter_map(|l| l.rsplit_once(' '))
        .map(|(piece, id)| format!("{piece}\t-{id}\n"))
        .collect()
}

/// The sherpa-onnx DLL every Parakeet call goes through.
#[cfg(windows)]
const RUNTIME_DLL: &str = "sherpa-onnx-c-api.dll";

/// Tells Windows where to load the sherpa-onnx DLLs from: next to mello.exe when they're
/// there (an installed mello), otherwise the build folder (tests while developing).
/// Must run before the first sherpa-onnx call (see build.rs).
#[cfg(windows)]
pub(super) fn point_windows_at_runtime() -> anyhow::Result<()> {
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

/// On a Mac and Linux the program itself says where its sherpa-onnx libraries are (beside it,
/// or the build folder while developing), so there is nothing to do.
#[cfg(not(windows))]
pub(super) fn point_windows_at_runtime() -> anyhow::Result<()> {
    Ok(())
}

impl ParakeetEngine {
    /// Loads Parakeet from `dir`. Takes a second or two: the model is read into memory once.
    pub fn load(model_id: &str, dir: &Path) -> anyhow::Result<Self> {
        for f in FILES {
            anyhow::ensure!(dir.join(f).is_file(), "Model file not found: {}", dir.join(f).display());
        }
        point_windows_at_runtime()?;
        let recognizer = build(dir, false)?;
        Ok(Self { model_id: model_id.to_string(), dir: dir.to_path_buf(), recognizer, with_words: false, hotwords: String::new() })
    }
}

/// Starts a Parakeet recognizer. `with_words`: use the decoder that can take your word list.
///
/// The plain decoder ("greedy") keeps only its single best guess as it goes. The word-list
/// decoder ("modified beam search") keeps a few guesses open, which is what lets your words
/// tip the balance, but it is about 0.4 s slower per sentence. So it is used only while your
/// list has words in it.
fn build(dir: &Path, with_words: bool) -> anyhow::Result<OfflineRecognizer> {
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
    if with_words {
        config.decoding_method = Some("modified_beam_search".into());
        config.max_active_paths = 2;
        config.hotwords_score = HOTWORD_BOOST;
        // Your words are split into Parakeet's word pieces using bpe.vocab.
        config.model_config.modeling_unit = Some("bpe".into());
        config.model_config.bpe_vocab = Some(write_vocab(dir)?.to_string_lossy().into_owned());
    }
    OfflineRecognizer::create(&config).ok_or_else(|| anyhow::anyhow!("Couldn't start Parakeet from {}", dir.display()))
}

impl Transcriber for ParakeetEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        // A fresh stream per clip, so one clip never leaks into the next.
        let stream = if self.hotwords.is_empty() {
            self.recognizer.create_stream()
        } else {
            self.recognizer.create_stream_with_hotwords(&self.hotwords)
        };
        stream.accept_waveform(crate::audio::prep::TARGET_RATE as i32, audio_16k);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| anyhow::anyhow!("Parakeet returned no result"))?;
        Ok(result.text.trim().to_string())
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn use_words(&mut self, words: &[String]) {
        // The list went from empty to filled (or back): switch decoder. Takes a second or
        // two, once. If it fails, the current decoder keeps working.
        let want = !words.is_empty();
        if want != self.with_words {
            match build(&self.dir, want) {
                Ok(r) => (self.recognizer, self.with_words) = (r, want),
                Err(e) => eprintln!("  (couldn't switch Parakeet's decoder for your word list: {e:#})"),
            }
        }
        self.hotwords = if self.with_words { hotwords_text(words) } else { String::new() };
    }
}

/// sherpa-onnx takes several hotwords in one string, separated by "/". A "/" inside a
/// word would split it, so it becomes a space.
fn hotwords_text(words: &[String]) -> String {
    words.iter().map(|w| w.replace('/', " ")).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocab_scores_earlier_pieces_higher() {
        assert_eq!(vocab_from_tokens("<unk> 0\n▁t 1\nin 4\n"), "<unk>\t-0\n▁t\t-1\nin\t-4\n");
    }

    #[test]
    fn hotwords_are_joined_with_slashes() {
        let words = vec!["Priya Raman".to_string(), "TCP/IP".to_string()];
        assert_eq!(hotwords_text(&words), "Priya Raman/TCP IP");
        assert_eq!(hotwords_text(&[]), "");
    }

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
