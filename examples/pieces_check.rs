//! Developer tool: does transcribing in pieces (cut at pauses while you speak) give the same
//! words as transcribing everything at the end, and how long is the wait after letting go?
//!
//!   cargo run --release --example pieces_check -- <model id> <recording.wav>
//!
//! It replays the recording the way mello hears it: once a "second", it looks for a pause to
//! cut a finished piece at (the same rule as mello), and transcribes each piece. Then it
//! times only the last bit, which is all that is left to do when you let go.

use std::path::PathBuf;
use std::time::Instant;

use mello::audio::capture::Recording;
use mello::audio::pieces;
use mello::audio::prep;
use mello::{catalog, paths};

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
    let mut args = std::env::args().skip(1);
    let model_id = args.next().unwrap_or_else(|| "parakeet-tdt-0.6b-v2-en".into());
    let wav = args.next().map(PathBuf::from).unwrap_or_else(|| paths::data_dir().join("debug").join("last.wav"));
    let info = catalog::find(&model_id).ok_or_else(|| anyhow::anyhow!("no model called {model_id}"))?;
    let mut engine = mello::stt::load_engine(info, &paths::models_dir().join(info.id), "en")?;
    let rec = read_wav(&wav)?;
    let ch = rec.channels as usize;
    let per_sec = rec.sample_rate as usize * ch;
    println!("{:.1} s of speech from {}", rec.seconds(), wav.display());

    let text_of = |engine: &mut Box<dyn mello::stt::Transcriber>, r: &Recording| -> anyhow::Result<String> {
        Ok(match prep::prepare(r)? {
            Some(audio) => mello::typing::clean_text(&engine.transcribe(&audio)?),
            None => String::new(),
        })
    };
    let part = |from: usize, to: usize| Recording { samples: rec.samples[from..to].to_vec(), ..rec.clone() };

    // All at once, after letting go (the old way).
    let t = Instant::now();
    let whole = text_of(&mut engine, &rec)?;
    let whole_ms = t.elapsed().as_millis();

    // In pieces while speaking, then only the last bit after letting go.
    let mut done_upto = 0;
    let mut texts = Vec::new();
    let mut tick = per_sec;
    while tick <= rec.samples.len() {
        if tick - done_upto >= 6 * per_sec {
            let waiting = part(done_upto, tick);
            let mono = prep::to_mono(&waiting.samples, waiting.channels);
            if let Some(cut) = pieces::find_cut(&mono, rec.sample_rate) {
                let end = done_upto + cut * ch;
                let piece = text_of(&mut engine, &part(done_upto, end))?;
                println!("  piece {:>5.1}–{:>5.1} s: {piece}", done_upto as f32 / per_sec as f32, end as f32 / per_sec as f32);
                texts.push(piece);
                done_upto = end;
            }
        }
        tick += per_sec;
    }
    let t = Instant::now();
    texts.push(text_of(&mut engine, &part(done_upto, rec.samples.len()))?);
    let last_ms = t.elapsed().as_millis();
    let joined = pieces::join(&texts);

    println!("\nall at once:  {whole}\nin pieces:    {joined}");
    println!("\nwait after letting go: {whole_ms} ms all at once, {last_ms} ms in pieces (last {:.1} s)",
        (rec.samples.len() - done_upto) as f32 / per_sec as f32);
    Ok(())
}
