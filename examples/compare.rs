//! Compare your models on your own voice:  cargo run --release --example compare
//!
//! Hold Right Ctrl, speak, let go: every downloaded model for your language transcribes the
//! same clip, and you see each one's text and time side by side. Nothing is typed or saved.
//! Close mello first (both listen for Right Ctrl).
//!
//! Or compare WAV files:  cargo run --release --example compare -- a.wav b.wav

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use mello::audio::capture::{Recorder, Recording};
use mello::audio::prep;
use mello::db::{self, repo};
use mello::hotkey::{self, KeyEvent};
use mello::stt::{Transcriber, load_engine};
use mello::{catalog, paths, typing};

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

fn compare(engines: &mut [Box<dyn Transcriber>], rec: &Recording) -> anyhow::Result<()> {
    let Some(audio) = prep::prepare(rec)? else {
        println!("  too short or silent\n");
        return Ok(());
    };
    println!("  {:.1} s of speech", audio.len() as f32 / prep::TARGET_RATE as f32);
    for engine in engines.iter_mut() {
        let t = Instant::now();
        let text = typing::clean_text(&engine.transcribe(&audio)?);
        println!("  {:>24}  {:>5} ms  {text}", engine.model_id(), t.elapsed().as_millis());
    }
    println!();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    mello::console::use_utf8();
    let conn = db::open(&paths::db_path())?;
    let language = repo::get_setting(&conn, "language")?
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "en".into());

    let mut engines = Vec::new();
    for row in repo::installed_models(&conn, &language)? {
        let Some(info) = catalog::find(&row.id) else { continue };
        let t = Instant::now();
        match load_engine(info, &paths::models_dir().join(info.id), &language) {
            Ok(engine) => {
                println!("Loaded {} in {} ms", info.display_name, t.elapsed().as_millis());
                engines.push(engine);
            }
            Err(e) => println!("Skipping {}: {e:#}", info.display_name),
        }
    }
    anyhow::ensure!(!engines.is_empty(), "No models downloaded yet. Run mello once and pick one.");
    if engines.len() == 1 {
        println!("Only one model is downloaded, so there's nothing to compare it with yet.");
    }

    let files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if !files.is_empty() {
        for f in files {
            println!("\n{}", f.display());
            compare(&mut engines, &read_wav(&f)?)?;
        }
        return Ok(());
    }

    let mut recorder = Recorder::open_default()?;
    let (tx, rx) = mpsc::channel();
    let _listener = hotkey::spawn_listener(hotkey::VK_RCONTROL, tx)?;
    println!("\nReady. Hold Right Ctrl, speak, let go. (Ctrl+C here to stop.)\n");
    for event in rx {
        match event {
            KeyEvent::Down => recorder.start(),
            KeyEvent::Escape | KeyEvent::Chord => {}
            KeyEvent::Up => compare(&mut engines, &recorder.stop())?,
        }
    }
    Ok(())
}
