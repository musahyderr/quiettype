//! Developer tool: what does the pill show while you speak, how far behind is it, and does
//! it match the text that gets typed?
//!
//!   cargo run --release --example preview_check -- <old|new> [recording.wav] [said.txt]
//!
//! With said.txt (exactly what was said), it also scores the typed text and a single pass
//! over the whole recording (no pieces), as word error rates.
//!
//! It replays a recording the way mello hears it, once a second: cut a finished piece at a
//! pause if one is due, then make the pill's preview. "old" is how previews worked before
//! (only the last 4 s of what isn't in a piece yet); "new" is how they work now (all of it,
//! with extra cuts between words for the pill only, so that stays short). It prints each preview with how long it
//! took, then the final text.

use std::path::PathBuf;
use std::time::Instant;

use mello::audio::capture::Recording;
use mello::audio::{pieces, prep};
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
    let mode = args.next().unwrap_or_else(|| "new".into());
    let wav = args.next().map(PathBuf::from).unwrap_or_else(|| paths::data_dir().join("debug").join("last.wav"));
    let said = args.next().map(std::fs::read_to_string).transpose()?;
    let quiet = said.is_some();
    // MELLO_VOICE picks the voice (a catalog id); Parakeet English if it isn't set.
    let id = std::env::var("MELLO_VOICE").unwrap_or_else(|_| "parakeet-tdt-0.6b-v2-en".into());
    let info = catalog::find(&id).ok_or_else(|| anyhow::anyhow!("no voice called {id}"))?;
    // Loaded the way the app loads it (device choice and warm-up included).
    let conn = mello::db::open(&paths::db_path())?;
    let (mut engine, _) = mello::setup::load_fastest(info, &paths::models_dir().join(info.id), "en", &conn)?;
    let rec = read_wav(&wav)?;
    let ch = rec.channels as usize;
    let per_sec = rec.sample_rate as usize * ch;
    println!("{mode}: {:.1} s from {}\n", rec.seconds(), wav.display());

    let mut text_of = |r: &Recording| -> anyhow::Result<String> {
        Ok(match prep::prepare(r)? {
            Some(audio) => mello::typing::clean_text(&engine.transcribe(&audio)?),
            None => String::new(),
        })
    };
    let part = |from: usize, to: usize| Recording { samples: rec.samples[from..to].to_vec(), ..rec.clone() };

    let new = mode == "new";
    let after = (mello::control::PIECE_AFTER_SECS * per_sec as f32) as usize;
    let mut done_upto = 0;
    let mut done: Vec<String> = Vec::new();
    // "new": glimpses, cut between words, for the pill only.
    let mut glimpsed_upto = 0;
    let mut glimpses: Vec<String> = Vec::new();
    let mut tick = per_sec;
    let mut worst_ms = 0;
    while tick <= rec.samples.len() {
        if tick - done_upto >= after {
            let mono = prep::to_mono(&rec.samples[done_upto..tick], rec.channels);
            if let Some(cut) = pieces::find_cut(&mono, rec.sample_rate) {
                let end = done_upto + cut * ch;
                done.push(text_of(&part(done_upto, end))?);
                done_upto = end;
                glimpsed_upto = end;
                glimpses.clear();
            }
        }
        if new {
            glimpsed_upto = glimpsed_upto.max(done_upto);
            if tick - glimpsed_upto >= after {
                let mono = prep::to_mono(&rec.samples[glimpsed_upto..tick], rec.channels);
                if let Some(cut) = pieces::find_cut_within(&mono, rec.sample_rate, mello::control::PREVIEW_MAX_SECS) {
                    let end = glimpsed_upto + cut * ch;
                    glimpses.push(text_of(&part(glimpsed_upto, end))?);
                    glimpsed_upto = end;
                }
            }
        }
        let from = if new { glimpsed_upto } else { done_upto.max(tick.saturating_sub(4 * per_sec)) };
        let t = Instant::now();
        let tail = text_of(&part(from, tick))?;
        let ms = t.elapsed().as_millis();
        worst_ms = worst_ms.max(ms);
        let mut all = [done.clone(), glimpses.clone()].concat();
        all.push(tail);
        if !quiet {
            println!("{:>4.0} s  {:>4} ms  {}", tick as f32 / per_sec as f32, ms, pieces::join(&all));
        }
        tick += per_sec;
    }
    let t = Instant::now();
    done.push(text_of(&part(done_upto, rec.samples.len()))?);
    let typed = pieces::join(&done);
    println!("\ntyped:  {}\n(the last bit took {} ms; the slowest preview {} ms; {} pieces)", typed, t.elapsed().as_millis(), worst_ms, done.len());
    if let Some(said) = said {
        let whole = text_of(&rec)?;
        println!("typed:      {:.1}% words wrong", mello::score::word_error_rate(&said, &typed) * 100.0);
        println!("one pass:   {:.1}% words wrong", mello::score::word_error_rate(&said, &whole) * 100.0);
    }
    Ok(())
}
