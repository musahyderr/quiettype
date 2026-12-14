//! mello: hold Right Ctrl, speak, let go, and your words are typed where the cursor is.
//!
//! Three threads work together (see docs/learn/06-wiring.md):
//!   hotkey thread  → tells us when Right Ctrl goes down / up
//!   main thread    → starts / stops the microphone, hands finished recordings on
//!   worker thread  → audio prep → Whisper → clean text → paste at the cursor

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use anyhow::Context;
use mello::app::pill::Pill;
use mello::app::sound::{self, Cue};
use mello::app::tray::Tray;
use mello::app::{AppEvent, MenuChoice, Notify, Status};
use mello::control::Control;
use mello::hotkey;
use mello::pipeline::{self, Job, Outcome};
use mello::db::{self, repo};
use tao::event::{Event, StartCause, WindowEvent};
use wry::WebContext;
use tao::event_loop::{ControlFlow, EventLoopBuilder};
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

    // 4. The window event loop. It must be made on the main thread, before anything that
    //    wants to send it events. Other threads talk to it through `notify`.
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let notify: Notify = Arc::new(move |event| {
        let _ = proxy.send_event(event);
    });
    let paused = Arc::new(AtomicBool::new(false));

    // 5. The worker: turns each recording into text, pastes it, and saves it.
    //    It gets its own database connection, since it runs on its own thread.
    let history = db::open(&paths::db_path())?;
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let worker_notify = notify.clone();
    let worker_paused = paused.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_cancelled = cancelled.clone();
    let finishing = Arc::new(AtomicBool::new(false));
    let worker_finishing = finishing.clone();
    // Start/stop sounds: on unless you switched them off in the tray (remembered).
    let settings = db::open(&paths::db_path())?;
    let sounds_on = repo::get_setting(&settings, sound::SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
    sound::set_on(sounds_on);
    let _worker = pipeline::run_worker(job_rx, engine, move |outcome| {
        if !matches!(outcome, Outcome::Preview(_)) {
            worker_finishing.store(false, Ordering::Relaxed);
        }
        if worker_cancelled.load(Ordering::Relaxed) {
            // You clicked the × or pressed Escape: nothing is typed or saved.
            if !matches!(outcome, Outcome::Preview(_)) {
                println!("  cancelled: nothing typed");
                let after = if worker_paused.load(Ordering::Relaxed) { Status::Paused } else { Status::Idle };
                worker_notify(AppEvent::Status(after));
            }
            return;
        }
        if let Outcome::Preview(text) = &outcome {
            if !text.is_empty() {
                worker_notify(AppEvent::Partial(text.clone()));
            }
            return; // still recording: the status stays "listening"
        }
        match outcome {
            Outcome::Typed { text, duration_ms, latency_ms, model_id, app_name } => {
                match typing::type_text(&text) {
                    Ok(()) => {
                        println!("  typed in {latency_ms} ms: {text}");
                        worker_notify(AppEvent::Typed(text.clone()));
                    }
                    Err(e) => {
                        println!("  couldn't type it ({e:#}). The text was: {text}");
                        worker_notify(AppEvent::Problem(format!("Couldn't type it: {e:#}")));
                    }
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
            Outcome::Skipped(why) => {
                println!("  skipped: {why}");
                worker_notify(AppEvent::Problem(skipped_message(why).to_string()));
            }
            Outcome::Failed(e) => {
                println!("  failed: {e}");
                worker_notify(AppEvent::Problem(format!("That didn't work: {e}")));
            }
            Outcome::Preview(_) => {}
        }
        let after = if worker_paused.load(Ordering::Relaxed) { Status::Paused } else { Status::Idle };
        worker_notify(AppEvent::Status(after));
    });

    // Your word list (`mello --words`), read again each time you let go of the key.
    let words_file = mello::words::path();
    let word_count = mello::words::load(&words_file).words.len();
    if word_count > 0 && mello::control::WORD_LIST_ON {
        println!("Your word list has {word_count} words.");
    }

    // 6. The hotkey, and the control thread that turns key presses into recordings.
    let (key_tx, key_rx) = mpsc::channel();
    let _listener = hotkey::spawn_listener(hotkey::VK_RCONTROL, key_tx)
        .context("Couldn't listen for Right Ctrl")?;
    let control = Control { keys: key_rx, jobs: job_tx, words_file, paused: paused.clone(), cancelled: cancelled.clone(), finishing, notify: notify.clone() };
    std::thread::Builder::new().name("control".into()).spawn(move || control.run())?;
    println!("Ready. Hold Right Ctrl in any app, speak, and let go. (Quit from the tray icon by the clock.)");

    // 7. The tray menu's clicks arrive as events too.
    let menu_notify = notify.clone();
    mello::app::tray::on_menu_click(move |choice| menu_notify(AppEvent::Menu(choice)));

    // 8. The main thread now runs the event loop for good: it draws the tray and (soon) the
    //    pill and the app window, and reacts to events from the other threads.
    let mut tray = None;
    let mut pill = None;
    // WebView2 keeps its own files (cache, settings) here, inside mello's data folder.
    let mut web_context = WebContext::new(Some(paths::data_dir().join("webview")));
    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait; // sleep until the next event
        match event {
            Event::NewEvents(StartCause::Init) => {
                match Tray::new(sound::is_on()) {
                    Ok(t) => tray = Some(t),
                    Err(e) => println!("Couldn't show the tray icon: {e:#}"),
                }
                let cancel_notify = notify.clone();
                match Pill::new(target, &mut web_context, move || cancel_notify(AppEvent::Cancel)) {
                    Ok(p) => pill = Some(p),
                    Err(e) => println!("Couldn't show the pill (is Microsoft Edge WebView2 installed?): {e:#}"),
                }
            }
            Event::UserEvent(AppEvent::Status(status)) => {
                if let Some(t) = &tray {
                    t.show(status);
                }
                if let Some(p) = &pill {
                    p.show_status(status);
                }
            }
            Event::UserEvent(AppEvent::Level(level)) => {
                if let Some(p) = &pill {
                    p.show_level(level);
                }
            }
            Event::UserEvent(AppEvent::Partial(text)) => {
                if let Some(p) = &pill {
                    p.show_partial(&text);
                }
            }
            Event::UserEvent(AppEvent::Typed(text)) => {
                if let Some(p) = &pill {
                    p.show_typed(&text);
                }
            }
            Event::UserEvent(AppEvent::Cancel) => {
                if !cancelled.swap(true, Ordering::Relaxed) {
                    println!("  cancelled");
                    sound::play(Cue::Cancel);
                }
                if let Some(p) = &pill {
                    p.cancel();
                }
            }
            Event::UserEvent(AppEvent::Problem(text)) => {
                if let Some(p) = &pill {
                    p.show_problem(&text);
                }
            }
            Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } => {
                if let Some(p) = &pill {
                    p.reposition();
                }
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::PauseOrResume)) => {
                let now_paused = !paused.fetch_xor(true, Ordering::Relaxed);
                println!("{}", if now_paused { "Paused." } else { "Resumed." });
                if let Some(t) = &tray {
                    t.show(if now_paused { Status::Paused } else { Status::Idle });
                }
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Sounds)) => {
                let on = !sound::is_on();
                sound::set_on(on);
                let _ = repo::set_setting(&settings, sound::SETTING, &serde_json::Value::Bool(on));
                println!("Sounds {}.", if on { "on" } else { "off" });
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Quit)) => {
                tray = None; // removes the icon from the tray before leaving
                pill = None;
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Open)) => println!("(The app window comes in the next step.)"),
            _ => {}
        }
        // While the pill's card shows, look at the mouse 25 times a second so its × can be
        // clicked; otherwise sleep until something happens.
        if let Some(p) = &pill
            && p.wants_mouse_checks()
            && *control_flow == ControlFlow::Wait
        {
            p.check_mouse();
            *control_flow = ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(40));
        }
    })
}

/// What the pill says when a recording gave nothing to type.
fn skipped_message(why: &str) -> &'static str {
    match why {
        "too short" => "I didn't hear speech. Hold Right Ctrl while you speak, a little closer to the mic.",
        "silent" => "Heard nothing: check that your microphone isn't muted.",
        _ => "I didn't catch any words. Try again.",
    }
}
