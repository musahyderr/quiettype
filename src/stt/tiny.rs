//! TinyASR, Telegram's small voices (32 to 45 MB), in plain Rust. Two files: the voice, and Silero
//! VAD, which finds the speech. The Hindi one writes Hindi words in Hindi letters and English
//! words in English letters, with punctuation.

use std::path::Path;

use super::Transcriber;

const VAD: &str = "silero_vad.onnx";

/// Quiet added before and after the clip (half a second at 16 kHz): 13.3% of words wrong on 40
/// mixed Hindi-English clips, against 16.3% without.
const QUIET: usize = 8_000;

pub struct TinyEngine {
    model_id: String,
    language: String,
    models: tinyasr::Models,
}

impl TinyEngine {
    pub fn load(model_id: &str, voice: &Path, language: &str) -> anyhow::Result<Self> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| anyhow::anyhow!("Couldn't read {}: {e}", p.display()));
        let (asr, vad) = (read(voice)?, read(&voice.with_file_name(VAD))?);
        let mut models = tinyasr::Models::load(tinyasr::Files { asr: &asr, vad: &vad })
            .map_err(|e| anyhow::anyhow!("Couldn't start this voice from {}: {e:?}", voice.display()))?;
        models.set_threads(super::thread_count() as usize);
        Ok(Self { model_id: model_id.to_string(), language: language.to_string(), models })
    }

    fn hear(&self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let mut clip = tinyasr::Transcription::new(&self.models, &self.language, 4)
            .map_err(|e| anyhow::anyhow!("This voice couldn't listen: {e:?}"))?;
        clip.push(audio_16k);
        clip.finish();
        let mut text = String::new();
        for words in clip {
            for w in words {
                if !w.join && !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&w.text);
            }
        }
        Ok(hindi_stops(text.trim()))
    }
}

/// It ends Hindi sentences with a dot; Hindi has its own full stop.
fn hindi_stops(text: &str) -> String {
    const SHORTENED: [&str; 4] = ["डॉ", "मि", "प्रो", "रु"]; // "Dr.", "Mr.", "Prof.", "Rs."
    let words: Vec<String> = text
        .split(' ')
        .map(|w| match w.strip_suffix('.') {
            Some(bare) if bare.ends_with(|c| ('\u{900}'..='\u{97f}').contains(&c)) && !SHORTENED.contains(&bare) => format!("{bare}।"),
            _ => w.to_string(),
        })
        .collect();
    words.join(" ")
}

impl Transcriber for TinyEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let mut padded = vec![0.0; audio_16k.len() + 2 * QUIET];
        padded[QUIET..QUIET + audio_16k.len()].copy_from_slice(audio_16k);
        let text = self.hear(&padded)?;
        // Now and then the quiet makes it miss a short clip altogether.
        if text.is_empty() { self.hear(audio_16k) } else { Ok(text) }
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hindi_sentences_get_their_own_full_stop() {
        assert_eq!(hindi_stops("कल office जाना है. ठीक है."), "कल office जाना है। ठीक है।");
        assert_eq!(hindi_stops("डॉ. राव का fever 3.5 है, see you."), "डॉ. राव का fever 3.5 है, see you.");
    }

    /// Prints what it hears in each .wav (16 kHz, mono) of a folder.
    #[test]
    #[ignore = "set MELLO_TINY_VOICE to the voice's file and MELLO_WAVS to a folder"]
    fn real_recordings() {
        let var = |n: &str| std::path::PathBuf::from(std::env::var(n).unwrap());
        let mut engine = TinyEngine::load("tinyasr-hindi", &var("MELLO_TINY_VOICE"), "hi").unwrap();
        let mut files: Vec<_> = std::fs::read_dir(var("MELLO_WAVS")).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        files.sort();
        for f in files {
            let audio: Vec<f32> = hound::WavReader::open(&f).unwrap().samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
            let started = std::time::Instant::now();
            let text = engine.transcribe(&audio).unwrap();
            println!("{}\t{text}\t{} ms", f.file_name().unwrap().to_string_lossy(), started.elapsed().as_millis());
        }
    }
}
