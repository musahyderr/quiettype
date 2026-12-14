//! mello: hold Right Ctrl, speak, let go, and your words are typed where the cursor is.
//!
//! Three threads work together (see docs/learn/06-wiring.md):
//!   hotkey thread  → tells us when Right Ctrl goes down / up
//!   main thread    → starts / stops the microphone, hands finished recordings on
//!   worker thread  → audio prep → Whisper → clean text → paste at the cursor

use std::sync::mpsc;
use std::time::Instant;

use anyhow::Context;
use mello::audio::capture::{Recorder, needs_reopen};
use mello::audio::mute::default_mic_muted;
use mello::hotkey::{self, KeyEvent};
use mello::pipeline::{self, Job, Outcome};
use mello::db::{self, repo};
use mello::foreground::foreground_app;
use mello::{instance, paths, setup, typing};

fn main() -> anyhow::Result<()> {
    // 0. Let the terminal show every script (Hindi, Arabic, Chinese…).
    mello::console::use_utf8();

    // `mello --words` opens your word list in Notepad and stops. It works while mello is
    // running too: the list is read again for every dictation.
    if std::env::args().any(|a| a == "--words") {
        let path = mello::words::open_in_editor().context("Couldn't open your word list")?;
        println!("Your word list is open in Notepad ({}). Save it, and your next dictation uses it.", path.display());
        return Ok(());
    }

    // 1. Only one copy at a time.
    let Some(_guard) = instance::claim("mello-single-instance")? else {
        println!("mello is already running. Use that window, or close it first.");
        return Ok(());
    };

    // 2. The database: settings, installed models and your history, kept only on this laptop.
    let conn = db::open(&paths::db_path()).context("Couldn't open mello's database")?;

    // 3. Language and model: asked on first run (with a download), remembered after that.
    //    `-- --choose-language` asks for both again; `-- --choose-model` only the model.
    //    Your history is always kept.
    let flag = |name: &str| std::env::args().any(|a| a == name);
    if flag("--choose-language") {
        repo::forget_setting(&conn, "language")?;
        repo::forget_setting(&conn, "model_id")?;
    } else if flag("--choose-model") {
        repo::forget_setting(&conn, "model_id")?;
    }
    let (language, info) = setup::choose(&conn)?;
    let started = Instant::now();
    let dir = paths::models_dir().join(info.id);
    let (engine, device) =
        setup::load_with_repair(|| setup::load_fastest(info, &dir, &language, &conn), || setup::fetch(info, &conn))?;
    let on = if device == mello::stt::Device::Gpu { "graphics card" } else { "processor" };
    println!("{} loaded on the {on} in {} ms (fingerprint checked).", info.display_name, started.elapsed().as_millis());

    // 4. The worker: turns each recording into text, pastes it, and saves it.
    //    It gets its own database connection, since it runs on its own thread.
    let history = db::open(&paths::db_path())?;
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let _worker = pipeline::run_worker(job_rx, engine, move |outcome| match outcome {
        Outcome::Typed { text, duration_ms, latency_ms, model_id, app_name } => {
            match typing::type_text(&text) {
                Ok(()) => println!("  typed in {latency_ms} ms: {text}"),
                Err(e) => println!("  couldn't type it ({e:#}). The text was: {text}"),
            }
            let row = repo::NewTranscript {
                duration_ms,
                language: language.clone(),
                model_id: Some(model_id),
                text,
                latency_ms,
                app_name,
            };
            if let Err(e) = repo::insert_transcript(&history, &row) {
                println!("  (couldn't save it to history: {e:#})");
            }
        }
        Outcome::Skipped(why) => println!("  skipped: {why}"),
        Outcome::Failed(e) => println!("  failed: {e}"),
    });

    // Your word list (`mello --words`), read again each time you let go of the key.
    let words_file = mello::words::path();
    let word_count = mello::words::load(&words_file).words.len();
    if word_count > 0 {
        println!("Your word list has {word_count} words.");
    }

    // 5. The microphone (if it fails now, we try again on the next key press).
    let mut recorder = open_microphone();

    // 6. The hotkey.
    let (key_tx, key_rx) = mpsc::channel();
    let _listener = hotkey::spawn_listener(hotkey::VK_RCONTROL, key_tx)
        .context("Couldn't listen for Right Ctrl")?;
    println!("Ready. Hold Right Ctrl in any app, speak, and let go. (Close this window to quit.)");

    // 7. The main loop: one turn per key event.
    let mut pressed_at = Instant::now();
    for event in key_rx {
        match event {
            KeyEvent::Down => {
                pressed_at = Instant::now();
                if recorder.as_ref().is_some_and(Recorder::failed) {
                    println!("The microphone was disconnected. Reopening it...");
                    recorder = None;
                }
                if recorder.is_none() {
                    recorder = open_microphone();
                }
                if let Some(rec) = recorder.as_mut() {
                    rec.start();
                    println!("Listening...");
                }
            }
            KeyEvent::Up => {
                let Some(rec) = recorder.as_mut() else { continue };
                let recording = rec.stop();
                if needs_reopen(&recording, pressed_at.elapsed(), rec.failed()) {
                    // Nothing usable arrived: muted, unplugged, or a dead stream. Say which, and reopen.
                    drop(recorder.take()); // close the old stream before opening a new one
                    explain_silence();
                    recorder = open_microphone();
                    continue;
                }
                let _ = job_tx.send(Job { recording, released_at: Instant::now(), app_name: foreground_app(), words: mello::words::load(&words_file) });
            }
        }
    }
    Ok(())
}

/// Opens the default microphone, warning if Windows has it muted.
fn open_microphone() -> Option<Recorder> {
    match Recorder::open_default() {
        Ok(rec) => {
            if matches!(default_mic_muted(), Ok(true)) {
                println!("Warning: your microphone is muted in Windows. Unmute it, or mello will hear nothing.");
            }
            Some(rec)
        }
        Err(e) => {
            println!("Microphone problem: {e:#}. I'll try again when you press Right Ctrl.");
            None
        }
    }
}

fn explain_silence() {
    match default_mic_muted() {
        Ok(true) => println!("  heard nothing: your microphone is muted in Windows. Unmute it and try again."),
        _ => println!("  heard nothing at all: the microphone stopped sending sound. Reopening it..."),
    }
}
