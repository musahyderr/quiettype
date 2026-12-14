//! Try block 2:  cargo run --example record_demo
//! Hold Right Ctrl and talk. When you let go, your voice is saved to
//! %LOCALAPPDATA%\mello\debug\last.wav, and the cleaned-up version the model will hear
//! (16 kHz mono, silence trimmed) to last-16k.wav. Play both and compare.

use std::path::Path;
use std::sync::mpsc;

use mello::audio::capture::{Recorder, Recording};
use mello::audio::prep;
use mello::hotkey::{self, KeyEvent};

fn save_wav(rec: &Recording, path: &Path) -> anyhow::Result<()> {
    let spec = hound::WavSpec {
        channels: rec.channels,
        sample_rate: rec.sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for &s in &rec.samples {
        writer.write_sample(s)?;
    }
    writer.finalize()?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mut recorder = Recorder::open_default()?;
    let debug_dir = mello::paths::data_dir().join("debug");
    std::fs::create_dir_all(&debug_dir)?;
    let wav_path = debug_dir.join("last.wav");
    let prepped_path = debug_dir.join("last-16k.wav");

    let (tx, rx) = mpsc::channel();
    let _listener = hotkey::spawn_listener(hotkey::VK_RCONTROL, tx)?;
    println!("Ready. Click into Notepad, hold Right Ctrl and talk. (Close this window to stop.)");

    for event in rx {
        match event {
            KeyEvent::Down => {
                recorder.start();
                println!("Recording...");
            }
            KeyEvent::Escape | KeyEvent::Chord => {}
            KeyEvent::Up => {
                let rec = recorder.stop();
                save_wav(&rec, &wav_path)?;
                println!(
                    "Saved {:.1} s ({} Hz, {} channel(s)) to {}",
                    rec.seconds(),
                    rec.sample_rate,
                    rec.channels,
                    wav_path.display()
                );
                match prep::prepare(&rec)? {
                    None => println!("  Prepared: too short (under {} s of speech), would be skipped", prep::MIN_SPEECH_SECS),
                    Some(samples) => {
                        let cleaned = Recording { samples, sample_rate: prep::TARGET_RATE, channels: 1 };
                        save_wav(&cleaned, &prepped_path)?;
                        println!(
                            "  Prepared: {:.1} s at 16 kHz mono, silence trimmed -> {}",
                            cleaned.seconds(),
                            prepped_path.display()
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
