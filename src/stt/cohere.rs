//! Cohere Transcribe 2, Cohere's speech model, in two sizes (full and nano), run by the
//! llama.cpp helper (`crate::llama`). Two files each: the speech part (`mmproj-…`, which does
//! the listening) and a small text part.
//!
//! Two things about it, both found by testing on real dictations:
//! - it takes about 30 seconds of sound at most, so longer recordings are cut at a quiet spot;
//! - now and then it answered nothing at all for a clip full of speech. Half a second of
//!   silence on each side cured that, so every clip gets it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{Device, Transcriber};
use crate::audio::prep::TARGET_RATE;
use crate::llama::Server;

/// Where the helper takes requests.
const ASK: &str = "/v1/chat/completions";

const RATE: usize = TARGET_RATE as usize;
/// Recordings longer than this are cut (the model's limit is about 30 s).
const LONGEST: usize = 27 * RATE;
/// Where the cut may fall, counted from the start of what's left.
const CUT_FROM: usize = 12 * RATE;
const CUT_TO: usize = 26 * RATE;
/// The cut goes in the middle of the quietest stretch of this length.
const QUIET: usize = RATE * 2 / 5;
/// Silence added on each side of a clip; the second is for another try if nothing came back.
const SILENCE: [usize; 2] = [RATE / 2, RATE];

pub struct CohereEngine {
    model_id: String,
    args: Vec<OsString>,
    language: String,
    server: Server,
}

impl CohereEngine {
    /// `text_file` and `speech_file`: the model's two files.
    pub fn load(model_id: &str, text_file: &Path, speech_file: &Path, language: &str, device: Device) -> anyhow::Result<Self> {
        for f in [text_file, speech_file] {
            anyhow::ensure!(f.is_file(), "Model file not found: {}", f.display());
        }
        let args = arguments(text_file, speech_file, device);
        let server = Server::start(&args)?;
        let mut engine = Self { model_id: model_id.into(), args, language: language.into(), server };
        if device == Device::Gpu {
            // The graphics card prepares its programs the first time they're used, which took
            // 10 to 27 seconds here. Better now, while "getting ready", than on your first words.
            engine.transcribe(&crate::setup::timing_clip())?;
        }
        Ok(engine)
    }

    fn ask(&mut self, clip: &[f32]) -> anyhow::Result<String> {
        let body = request(&wav(clip), &self.language);
        let answer = match self.server.post(ASK, "application/json", &body) {
            // The helper died (a graphics driver restart, say): start it again, once.
            Err(_) if !self.server.alive() => {
                self.server = Server::start(&self.args)?;
                self.server.post(ASK, "application/json", &body)?
            }
            other => other?,
        };
        Ok(answer["choices"][0]["message"]["content"].as_str().context("Cohere Transcribe returned no text")?.trim().to_string())
    }
}

impl Transcriber for CohereEngine {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
        let mut texts = Vec::new();
        for part in split(audio_16k) {
            for silence in SILENCE {
                let text = self.ask(&with_silence(part, silence))?;
                if !text.is_empty() {
                    texts.push(text);
                    break;
                }
            }
        }
        Ok(texts.join(" "))
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    /// Cut into pieces, "I wanna go" became "I don't want to go".
    fn hears_better_together(&self) -> bool {
        true
    }
}

fn arguments(text_file: &Path, speech_file: &Path, device: Device) -> Vec<OsString> {
    let file = |p: &Path| PathBuf::from(p).into_os_string();
    let mut args: Vec<OsString> = vec!["--model".into(), file(text_file), "--mmproj".into(), file(speech_file)];
    // With the card doing the work, more threads only spin while they wait for it: six of them
    // kept a quarter of the processor busy (and the fans running) and were no faster than one.
    let threads = if device == Device::Gpu { 1 } else { super::thread_count() };
    args.extend(["--threads".into(), threads.to_string().into(), "--poll".into(), "0".into()]);
    // 27 seconds of speech is about 150 pieces of words: this only stops a runaway answer.
    args.extend(["--predict".into(), "448".into()]);
    if device == Device::Cpu {
        args.extend(["--device".into(), "none".into(), "--no-mmproj-offload".into()]);
    }
    args
}

/// Cuts a long recording into clips the model can take, each cut in the quietest spot.
fn split(audio: &[f32]) -> Vec<&[f32]> {
    let mut rest = audio;
    let mut parts = Vec::new();
    while rest.len() > LONGEST {
        let step = RATE / 50; // look every 20 ms
        let loudness = |at: usize| rest[at..at + QUIET].iter().map(|s| s.abs()).sum::<f32>();
        let quietest = (CUT_FROM..CUT_TO)
            .step_by(step)
            .min_by(|&a, &b| loudness(a).total_cmp(&loudness(b)))
            .expect("the range is never empty");
        let (part, after) = rest.split_at(quietest + QUIET / 2);
        parts.push(part);
        rest = after;
    }
    parts.push(rest);
    parts
}

fn with_silence(clip: &[f32], each_side: usize) -> Vec<f32> {
    let mut out = vec![0.0; each_side];
    out.extend_from_slice(clip);
    out.resize(out.len() + each_side, 0.0);
    out
}

/// A 16 kHz mono 16-bit WAV file, in memory.
fn wav(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // plain samples
    out.extend(1u16.to_le_bytes()); // one channel
    out.extend(TARGET_RATE.to_le_bytes());
    out.extend((TARGET_RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// The request: the sound, the language, and "no guessing" (temperature 0).
///
/// Cohere can write every "uh", or leave hesitations out ("clean"). Clean is asked for: the
/// other way puts each "uh" between commas, and removing it later left "be sure to, make".
fn request(wav: &[u8], language: &str) -> Vec<u8> {
    serde_json::json!({
        "temperature": 0,
        "messages": [
            { "role": "system", "content": format!("<|clean|><|{language}|>") },
            { "role": "user", "content": [
                { "type": "input_audio", "input_audio": { "data": base64(wav), "format": "wav" } }
            ] }
        ]
    })
    .to_string()
    .into_bytes()
}

/// Bytes as plain letters (base64), which is how JSON can carry sound.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= three.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_recordings_are_left_whole() {
        assert_eq!(split(&vec![0.1; LONGEST]).len(), 1);
        assert_eq!(split(&[]).len(), 1);
    }

    #[test]
    fn long_recordings_are_cut_in_the_pause_and_lose_nothing() {
        // 60 s of "speech" with pauses at 20 s and 41 s.
        let mut audio = vec![0.3; 60 * RATE];
        for pause in [20, 41] {
            audio[pause * RATE..pause * RATE + RATE / 2].fill(0.0);
        }
        let parts = split(&audio);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts.concat(), audio, "every sample is still there, in order");
        for (part, start) in [(1, 20), (2, 41)] {
            let cut = parts[..part].iter().map(|p| p.len()).sum::<usize>();
            assert!((start * RATE..start * RATE + RATE / 2).contains(&cut), "cut {part} is in the pause");
        }
        assert!(parts.iter().all(|p| p.len() <= LONGEST));
    }

    #[test]
    fn talking_without_a_pause_is_still_cut_to_size() {
        let parts_len: Vec<_> = split(&vec![0.3; 100 * RATE]).iter().map(|p| p.len()).collect();
        assert!(parts_len.iter().all(|&n| n > 0 && n <= LONGEST), "{parts_len:?}");
    }

    #[test]
    fn the_wav_reads_back_the_same() {
        let bytes = wav(&with_silence(&[0.5, -0.5, 2.0], 2));
        let mut reader = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!((reader.spec().sample_rate, reader.spec().channels), (16_000, 1));
        let samples: Vec<i16> = reader.samples().map(Result::unwrap).collect();
        assert_eq!(samples, [0, 0, 16383, -16383, 32767, 0, 0], "too-loud samples are capped");
    }

    #[test]
    fn base64_matches_the_standard() {
        // The examples from the standard itself (RFC 4648).
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn the_processor_is_used_only_when_asked() {
        let has = |device| arguments(Path::new("a"), Path::new("b"), device).contains(&"--no-mmproj-offload".into());
        assert!(has(Device::Cpu) && !has(Device::Gpu));
    }

    #[test]
    fn threads_do_not_spin_while_the_card_works() {
        let args = arguments(Path::new("a"), Path::new("b"), Device::Gpu);
        let after = |name: &str| args[args.iter().position(|a| a == name).unwrap() + 1].to_str().unwrap().to_string();
        assert_eq!((after("--threads"), after("--poll")), ("1".into(), "0".into()));
    }

    fn load_nano() -> CohereEngine {
        let info = crate::catalog::find("cohere-transcribe-2.0-nano-q8").unwrap();
        let dir = crate::paths::models_dir().join(info.id);
        CohereEngine::load(info.id, &dir.join(info.files[0].name), &dir.join(info.files[1].name), "en", Device::Gpu).unwrap()
    }

    #[test]
    #[ignore = "needs the engine folder and cohere-transcribe-2.0-nano-q8 downloaded"]
    fn a_resting_helper_wakes_up() {
        use std::time::{Duration, Instant};
        let mut engine = load_nano();
        let clip = crate::setup::timing_clip();
        let before = engine.transcribe(&clip).unwrap();
        assert_eq!(crate::llama::rest(Duration::from_secs(60)), 0, "just used: it stays awake");
        for press_the_key_first in [true, false] {
            let (_, process) = engine.server.address_and_process();
            assert_eq!(crate::llama::rest(Duration::ZERO), 1);
            assert!(engine.server.alive(), "resting is not broken");
            let list = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {process}")]).output().unwrap();
            assert!(!String::from_utf8_lossy(&list.stdout).contains("llama-server"), "the program is gone");
            if press_the_key_first {
                let t = Instant::now();
                crate::llama::wake();
                assert!(t.elapsed() < Duration::from_millis(50), "the key never waits");
                std::thread::sleep(Duration::from_secs(5)); // you speak
            }
            let t = Instant::now();
            assert_eq!(engine.transcribe(&clip).unwrap(), before);
            println!("woken by the key: {press_the_key_first}, then waited {} ms", t.elapsed().as_millis());
        }
    }

    #[test]
    #[ignore = "needs the engine folder and cohere-transcribe-2.0-nano-q8 downloaded"]
    fn strangers_are_refused_and_a_dead_helper_comes_back() {
        let mut engine = load_nano();
        let clip = crate::setup::timing_clip();
        let before = engine.transcribe(&clip).unwrap();
        assert!(before.split_whitespace().count() > 5, "{before}");

        let (address, _) = engine.server.address_and_process();
        let body = request(&wav(&clip), "en");
        let refused = ureq::post(format!("{address}{ASK}")).header("Content-Type", "application/json").send(&body[..]);
        assert!(matches!(refused, Err(ureq::Error::StatusCode(401))), "no password, no answer");

        let (_, process) = engine.server.address_and_process();
        std::process::Command::new("taskkill").args(["/F", "/PID", &process.to_string()]).output().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(engine.transcribe(&clip).unwrap(), before, "it starts again by itself");
    }
}
