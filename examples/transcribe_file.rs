//! Try block 4:  cargo run --release --example transcribe_file -- <path to a .wav>
//! With no path, it uses your last recording: %LOCALAPPDATA%\mello\debug\last.wav

use std::path::PathBuf;
use std::time::Instant;

use mello::audio::capture::Recording;
use mello::audio::prep;
use mello::stt::Transcriber;
use mello::stt::whisper::WhisperEngine;

fn read_wav(path: &PathBuf) -> anyhow::Result<Recording> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|v| v as f32 / max)).collect::<Result<_, _>>()?
        }
    };
    Ok(Recording { samples, sample_rate: spec.sample_rate, channels: spec.channels })
}

fn main() -> anyhow::Result<()> {
    let wav = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| mello::paths::data_dir().join("debug").join("last.wav"));
    let model = mello::paths::models_dir().join("whisper-base-en").join("ggml-base.en.bin");

    let t = Instant::now();
    let mut engine = WhisperEngine::load("whisper-base-en", &model, "en", false)?;
    println!("Model loaded in {} ms", t.elapsed().as_millis());

    let rec = read_wav(&wav)?;
    println!("Audio: {:.1} s from {}", rec.seconds(), wav.display());

    let Some(audio) = prep::prepare(&rec)? else {
        println!("Too short or silent: nothing to transcribe.");
        return Ok(());
    };
    let t = Instant::now();
    let text = engine.transcribe(&audio)?;
    println!("Took {} ms", t.elapsed().as_millis());
    println!("Text: {text}");
    Ok(())
}
