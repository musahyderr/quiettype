//! Developer tool: does a word list change what mello writes?
//! Transcribes each WAV twice, without and with the words, through mello's real engines.
//!
//!   cargo run --release --example word_check -- <model id> "Priya Raman,NEET,Aisha -> Ayesha" a.wav b.wav
//!
//! Words are separated by commas; `heard -> wanted` makes a fix, as in words.txt.
//! WAVs must be 16 kHz mono (16-bit or float). The model must already be downloaded.

use std::path::Path;
use std::time::Instant;

use mello::{catalog, paths, words};

fn read_wav(path: &Path) -> anyhow::Result<Vec<f32>> {
    let mut r = hound::WavReader::open(path)?;
    let spec = r.spec();
    anyhow::ensure!(spec.sample_rate == 16_000 && spec.channels == 1, "{} must be 16 kHz mono", path.display());
    let mut audio: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => r.samples::<i16>().map(|s| s.map(|v| v as f32 / 32768.0)).collect::<Result<_, _>>()?,
    };
    // Same loudness for every clip (as in language_check): quiet recordings aren't skipped.
    let peak = audio.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        audio.iter_mut().for_each(|s| *s *= 0.5 / peak);
    }
    Ok(audio)
}

fn main() -> anyhow::Result<()> {
    mello::console::use_utf8();
    let args: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(args.len() >= 3, "usage: word_check <model id> <words> <wav>...");
    let info = catalog::find(&args[0]).ok_or_else(|| anyhow::anyhow!("no model called {}", args[0]))?;
    let list = words::parse(&args[1].replace(',', "\n"));
    let language = if info.serves("en") { "en" } else { info.languages[0] };
    let mut engine = mello::stt::load_engine(info, &paths::models_dir().join(info.id), language)?;

    let clips = args[2..].iter().map(|w| read_wav(Path::new(w))).collect::<anyhow::Result<Vec<_>>>()?;
    // All clips without words, then all with: switching an engine's word list can take a moment.
    let mut run = |list: &words::WordList| -> anyhow::Result<(Vec<String>, u128)> {
        engine.use_words(&list.words);
        let t = Instant::now();
        let texts = clips.iter().map(|a| Ok(words::apply(&engine.transcribe(a)?, list))).collect::<anyhow::Result<Vec<_>>>()?;
        Ok((texts, t.elapsed().as_millis()))
    };
    let (plain, plain_ms) = run(&words::WordList::default())?;
    let (hinted, hinted_ms) = run(&list)?;
    for (p, h) in plain.iter().zip(&hinted) {
        println!("without: {p}\n   with: {h}\n");
    }
    println!("time without words {plain_ms} ms, with words {hinted_ms} ms ({} clips)", clips.len());
    Ok(())
}
