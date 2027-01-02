//! mello: hold Right Ctrl, speak, let go, and your words are typed where the cursor is.
//!
//! Three threads work together (see docs/learn/06-wiring.md):
//!   hotkey thread  → tells us when Right Ctrl goes down / up
//!   main thread    → starts / stops the microphone, hands finished recordings on
//!   worker thread  → audio prep → Whisper → clean text → paste at the cursor

// A windowed program: opening it never shows a black terminal window (see console.rs).
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use anyhow::Context;
use mello::app::pill::Pill;
use mello::app::sound::{self, Cue};
use mello::app::tray::Tray;
use mello::app::window::{AppWindow, Request};
use mello::app::{AppEvent, MenuChoice, Notify, Status};
use mello::catalog::ModelInfo;
use serde_json::json;
use mello::control::Control;
use mello::hotkey;
use mello::pipeline::{self, Job, Outcome};
use mello::db::{self, repo};
use tao::event::{Event, StartCause, WindowEvent};
use wry::WebContext;
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use mello::{instance, paths, setup, typing};

fn main() {
    // A windowed program has no terminal to show a problem in, so a problem that stops
    // Quiet Type from starting (or a crash on the main thread) is shown in a message box.
    std::panic::set_hook(Box::new(|info| {
        eprintln!("{info}");
        if std::thread::current().name() == Some("main") {
            mello::console::show_problem(&format!("Quiet Type stopped unexpectedly.\n\n{info}"));
        }
    }));
    use_own_folder();
    if let Err(e) = run() {
        eprintln!("Error: {e:#}");
        mello::console::show_problem(&format!("Quiet Type couldn't start.\n\n{e:#}"));
        std::process::exit(1);
    }
}

/// A private test copy keeps its data in the folder it was unzipped to, however it is opened:
/// the program itself has `private-copy.txt` beside it. Without that, opening the program
/// instead of its start file would use (and change) the real Quiet Type's data.
fn use_own_folder() {
    let Some((app, home)) = std::env::current_exe().ok().and_then(|exe| {
        let app = exe.parent()?.to_path_buf();
        let home = app.parent()?.to_path_buf();
        Some((app, home))
    }) else { return };
    if !app.join("private-copy.txt").is_file() || std::env::var_os("MELLO_DATA_DIR").is_some() {
        return;
    }
    let tidy = std::fs::read_dir(home.join("tidy up")).ok().and_then(|files| {
        files.flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|e| e == "gguf"))
    });
    // SAFETY: the first thing the program does; no other thread is running yet.
    unsafe {
        std::env::set_var("MELLO_DATA_DIR", home.join("data"));
        if let Some(tidy) = tidy {
            std::env::set_var("MELLO_TIDY_FILE", tidy);
        }
    }
}

fn run() -> anyhow::Result<()> {
    // 0. Started from a terminal? Print there, in UTF-8 so every script shows (Hindi, Arabic, Chinese…).
    mello::console::attach();
    mello::console::use_utf8();

    // `mello --words` opens your word list in Notepad and stops. It works while mello is
    // running too: the list is read again for every dictation.
    if std::env::args().any(|a| a == "--words") {
        let path = mello::words::open_in_editor().context("Couldn't open your word list")?;
        println!("Your word list is open in Notepad ({}). Save it, and your next dictation uses it.", path.display());
        return Ok(());
    }

    // 1. Only one copy at a time.
    let Some(_guard) = instance::claim(&instance::name())? else {
        // Opened again (say, from the Start menu) while it waits by the clock: show that copy.
        if instance::ask_to_open(&instance::name()) {
            println!("Quiet Type is already running; its window is opening.");
        } else {
            println!("Quiet Type is already running. Use that window, or close it first.");
        }
        return Ok(());
    };

    // 2. The database: settings, installed models and your history, kept only on this laptop.
    let conn = db::open(&paths::db_path()).context("Couldn't open Quiet Type's database (your settings and history)")?;

    // 3. Language and model: asked on first run (with a download), remembered after that.
    //    `-- --choose-language` asks for both again; `-- --choose-model` only the model.
    //    Your history is always kept.
    //    With nothing saved yet, the welcome in the window asks instead (and mello starts with
    //    no voice until you've chosen one).
    let flag = |name: &str| std::env::args().any(|a| a == name);
    if flag("--choose-language") {
        repo::forget_setting(&conn, "language")?;
        repo::forget_setting(&conn, "model_id")?;
    } else if flag("--choose-model") {
        repo::forget_setting(&conn, "model_id")?;
    }
    let in_console = flag("--choose-language") || flag("--choose-model");
    if in_console {
        mello::console::open_own();
        mello::console::use_utf8();
    }
    let chosen = if in_console { Some(setup::choose(&conn)?) } else { setup::saved(&conn)? };
    let welcome = chosen.is_none();
    // The saved voice is checked and loaded in the background (below, once the window can be
    // told), so the tray and window appear at once instead of after ten seconds or so.
    let to_load = chosen.as_ref().map(|(language, info)| (language.clone(), *info));
    let (engine, mut about): (Box<dyn mello::stt::Transcriber>, About) = match chosen {
        Some((language, info)) => (Box::new(mello::stt::VoiceLoading), About { language, model: Some(info), device: "processor" }),
        None => {
            println!("No voice chosen yet: the welcome in Quiet Type's window will ask.");
            (Box::new(mello::stt::NoVoice), About { language: "en".into(), model: None, device: "processor" })
        }
    };
    // The language dictations are saved under; changes when you choose another voice.
    let language = Arc::new(Mutex::new(about.language.clone()));
    mello::typing::set_language(&about.language);
    let laptop = mello::hardware::detect();

    // 4. The window event loop. It must be made on the main thread, before anything that
    //    wants to send it events. Other threads talk to it through `notify`.
    #[allow(unused_mut)] // changed only on a Mac
    let mut event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    // A Mac: Quiet Type lives in the menu bar, like a tray app, with no Dock icon.
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();
    let notify: Notify = Arc::new(move |event| {
        let _ = proxy.send_event(event);
    });
    let open_notify = notify.clone();
    if let Err(e) = instance::listen_for_open(&instance::name(), move || open_notify(AppEvent::Menu(MenuChoice::Open))) {
        eprintln!("Opening Quiet Type again won't show this window: {e:#}");
    }
    let paused = Arc::new(AtomicBool::new(false));

    // 5. The worker: turns each recording into text, pastes it, and saves it.
    //    It gets its own database connection, since it runs on its own thread.
    let history = db::open(&paths::db_path())?;
    // Only your last seven dictations are kept (block 20): older ones go, text and sound.
    match mello::history::prune(&history) {
        Ok(0) => {}
        Ok(n) => println!("Deleted {n} older dictations: mello keeps your last {}.", mello::history::KEEP),
        Err(e) => println!("Couldn't tidy your history: {e:#}"),
    }
    // Dictations deleted before deletes were overwritten on disk: overwrite their space now.
    if let Err(e) = mello::history::wipe_leftovers(&history) {
        println!("Couldn't wipe deleted dictations from the disk: {e:#}");
    }
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    // A newly chosen voice, loaded on another thread, goes to the worker this way.
    let (swap_tx, swap_rx) = mpsc::channel::<Box<dyn mello::stt::Transcriber>>();
    let switching = Arc::new(AtomicBool::new(false));
    if let Some((lang, info)) = to_load {
        // Counts as setting up a voice, so another can't be chosen until this one is in.
        switching.store(true, Ordering::SeqCst);
        let (swap_tx, switching, notify) = (swap_tx.clone(), switching.clone(), notify.clone());
        std::thread::Builder::new().name("load-voice".into()).spawn(move || {
            let started = Instant::now();
            let loaded = db::open(&paths::db_path()).and_then(|conn| {
                let dir = paths::models_dir().join(info.id);
                // The fingerprint check runs before the load, every start (never trusted from before).
                setup::load_with_repair(
                    || mello::stt::verify_files(info, &dir, &mut |_, _| {}),
                    || setup::load_fastest_checked(info, &dir, &lang, &conn),
                    || setup::fetch(info, &conn),
                )
            });
            match loaded {
                Ok((engine, device)) => {
                    let on = device_name(device);
                    println!("{} loaded on the {on} in {} ms (fingerprint checked).", info.display_name, started.elapsed().as_millis());
                    if swap_tx.send(engine).is_ok() {
                        notify(AppEvent::VoiceReady { language: lang, model: info.id, device: on });
                    }
                }
                Err(e) => {
                    // Never leave the "still getting ready" stand-in in place: say what went
                    // wrong now, and every time the key is used, until another voice is set up.
                    let why = format!("Couldn't load {}. This computer may be short of memory: close other apps and try again, or pick another voice.", info.display_name);
                    eprintln!("{why} ({e:#})");
                    set_voice_trouble(Some(why.clone()));
                    let _ = swap_tx.send(Box::new(mello::stt::VoiceUnavailable(why.clone())));
                    notify(AppEvent::Voice { stage: "error", done: 0, total: 0, detail: format!("{e:#}") });
                    notify(AppEvent::Problem(why));
                    // Nothing can be typed until this is put right: the window opens to say so.
                    switching.store(false, Ordering::SeqCst);
                    notify(AppEvent::Menu(MenuChoice::Open));
                }
            }
            switching.store(false, Ordering::SeqCst);
        })?;
    }
    let worker_language = language.clone();
    let worker_notify = notify.clone();
    let worker_paused = paused.clone();
    let worker_switching = switching.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_cancelled = cancelled.clone();
    // Start/stop sounds: on unless you switched them off in the tray (remembered).
    let settings = db::open(&paths::db_path())?;
    if mello::autostart::settled() && repo::get_setting(&settings, LOGIN_LATER).ok().flatten().and_then(|v| v.as_bool()) == Some(true) {
        if let Err(e) = start_at_login(true, &settings) {
            eprintln!("Couldn't turn on starting at sign-in: {e:#}");
        }
    }
    let sounds_on = repo::get_setting(&settings, sound::SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false);
    sound::set_on(sounds_on);
    let words_on = repo::get_setting(&settings, mello::control::LIVE_WORDS_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
    mello::control::set_live_words(words_on);
    let cross_out = repo::get_setting(&settings, mello::control::CROSS_OUT_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false);
    mello::control::set_cross_out(cross_out);
    let mic = repo::get_setting(&settings, mello::control::MIC_SETTING).ok().flatten().and_then(|v| v.as_str().map(str::to_string));
    mello::control::set_mic_choice(mic);
    let tip_given = repo::get_setting(&settings, mello::control::QUIET_TIP_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false);
    mello::control::set_quiet_tip_given(tip_given);
    let _worker = pipeline::run_worker(job_rx, swap_rx, engine, move |outcome| {
        // Until this is typed and saved, an update waits.
        let _settling = (!matches!(outcome, Outcome::Preview(_))).then(mello::control::finished);
        if worker_cancelled.load(Ordering::Relaxed) {
            // You clicked the × or pressed Escape: nothing is typed or saved.
            if !matches!(outcome, Outcome::Preview(_)) {
                println!("  cancelled: nothing typed");
                mello::history::drop_audio();
                let after = if worker_paused.load(Ordering::Relaxed) { Status::Paused } else { Status::Idle };
                worker_notify(AppEvent::Status(after));
            }
            return;
        }
        if let Outcome::Typed { session, .. } = &outcome
            && mello::control::was_dropped(*session)
        {
            // Cancelled, and you're already speaking again: that new dictation owns the pill.
            println!("  cancelled: nothing typed");
            mello::history::take_audio(*session);
            return;
        }
        if let Outcome::Preview(text) = &outcome {
            // Not once the recording was called off (you paused): the pill is gone by then.
            let wanted = mello::control::is_speaking() || mello::control::finishing();
            if wanted && mello::control::live_words() && !text.is_empty() {
                worker_notify(AppEvent::Partial(text.clone()));
            }
            return; // still recording: the status stays "listening"
        }
        match outcome {
            Outcome::Typed { text, duration_ms, latency_ms, model_id, app_name, session, meant } => {
                let said = meant.as_ref().filter(|m| m.said != text).map(|m| m.said.clone());
                let failed = meant.and_then(|m| m.failed).filter(|why| *why != mello::meant::NOT_SURE);
                let (audio, window) = mello::history::take_audio(session).unzip();
                let crossed = match &said {
                    Some(said) if mello::control::live_words() && mello::control::cross_out() => mello::meant::left_out_words(said, &text),
                    _ => Vec::new(),
                };
                if put_text(&text, crossed, latency_ms, window.unwrap_or(0), &worker_notify)
                    && let Some(why) = failed
                {
                    worker_notify(AppEvent::Problem(why.into()));
                } else if let Some(note) = mello::control::take_note() {
                    worker_notify(AppEvent::Problem(mello::i18n::t(note)));
                }
                let row = repo::NewTranscript {
                    duration_ms,
                    language: worker_language.lock().map(|l| l.clone()).unwrap_or_default(),
                    model_id: Some(model_id),
                    text,
                    latency_ms,
                    app_name,
                    said,
                };
                match repo::insert_transcript(&history, &row) {
                    Ok(id) => {
                        // Its sound, kept with it; then only the newest seven stay.
                        if let Some(audio) = audio {
                            if let Err(e) = mello::history::save(id, &audio) {
                                println!("  (couldn't keep the recording: {e:#})");
                            }
                        }
                        let _ = mello::history::prune(&history);
                        worker_notify(AppEvent::Saved);
                    }
                    Err(e) => println!("  (couldn't save it to history: {e:#})"),
                }
            }
            Outcome::Skipped(why) => {
                mello::history::drop_audio();
                println!("  skipped: {why}");
                if why != mello::pipeline::BY_ACCIDENT {
                    worker_notify(AppEvent::Problem(skipped_message(why).to_string()));
                }
            }
            Outcome::Failed(e) => {
                let held = mello::history::drop_audio();
                println!("  failed: {e}");
                // What you said isn't lost: its sound goes to History, unless you cancelled it or
                // there is no voice to blame (then you can simply say it again).
                let ready = !worker_switching.load(Ordering::SeqCst) && voice_trouble().is_none();
                let kept = held.filter(|(s, audio)| ready && audio.len() > 16_000 && !mello::control::was_dropped(*s)).is_some_and(|(_, audio)| {
                    let row = repo::NewTranscript {
                        duration_ms: audio.len() as u64 / 16,
                        language: worker_language.lock().map(|l| l.clone()).unwrap_or_default(),
                        model_id: None,
                        text: NOT_HEARD.into(),
                        latency_ms: 0,
                        app_name: None,
                        said: None,
                    };
                    let saved = repo::insert_transcript(&history, &row).and_then(|id| mello::history::save(id, &audio));
                    let _ = mello::history::prune(&history);
                    worker_notify(AppEvent::Saved);
                    saved.is_ok()
                });
                worker_notify(AppEvent::Problem(if kept { "Part of that couldn't be heard, so nothing was typed. The recording is in History.".into() } else { format!("That didn't work: {e}") }));
            }
            Outcome::Preview(_) => {}
        }
        if mello::control::is_speaking() || mello::control::finishing() {
            return; // you've already spoken again: the pill and the tray show that one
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
    let saved_key = repo::get_setting(&settings, hotkey::TALK_KEY_SETTING).ok().flatten()
        .and_then(|v| v.as_u64()).map(|v| v as u32)
        .filter(|&vk| hotkey::cannot_be_talk_key(vk).is_none());
    hotkey::set_talk_key(saved_key.unwrap_or(hotkey::DEFAULT_KEY));
    if let Some(m) = repo::get_setting(&settings, mello::control::TALK_MODE_SETTING).ok().flatten()
        .and_then(|v| v.as_str().and_then(mello::control::TalkMode::parse))
    {
        mello::control::set_talk_mode(m);
    }
    // Tidying what you say into what you meant: only where its model is on this computer.
    // Without it there is no switch, and your exact words are typed as always.
    if mello::meant::model_file().is_some() {
        let on = repo::get_setting(&settings, mello::meant::SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
        set_tidy(on, &switching, &notify);
    } else {
        check_card(&notify);
    }
    let _listener = hotkey::spawn_listener(key_tx).context("Couldn't listen for the talk key")?;
    let control = Control { keys: key_rx, jobs: job_tx, words_file: words_file.clone(), paused: paused.clone(), cancelled: cancelled.clone(), notify: notify.clone() };
    std::thread::Builder::new().name("control".into()).spawn(move || control.run())?;
    println!("Ready. Hold {} in any app, speak, and let go. (Quit from the tray icon by the clock.)", hotkey::key_name(hotkey::talk_key()));

    // 7. The tray menu's clicks arrive as events too.
    let menu_notify = notify.clone();
    mello::app::tray::on_menu_click(move |choice| menu_notify(AppEvent::Menu(choice)));

    // 8. Updates (block 27): at most one check a day, unless switched off in Settings.
    mello::update::start_daily(notify.clone());

    // 9. The main thread now runs the event loop for good: it draws the tray and (soon) the
    //    pill and the app window, and reacts to events from the other threads.
    let mut tray = None;
    let mut pill = None;
    let mut app_window: Option<AppWindow> = None;
    let mut open_at_update = false; // "Update to …" was chosen while the window was closed
    let mut status_now = Status::Idle;
    // WebView2 keeps its own files (cache, settings) here, inside mello's data folder.
    let mut web_context = WebContext::new(Some(paths::data_dir().join("webview")));
    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait; // sleep until the next event
        match event {
            Event::NewEvents(StartCause::Init) => {
                let saved = repo::get_setting(&settings, mello::i18n::SETTING).ok().flatten()
                    .and_then(|v| v.as_str().map(str::to_string));
                let lang = mello::i18n::set_current(mello::i18n::pick(saved.as_deref()));
                if lang != "en" {
                    println!("Quiet Type's own words: {lang}");
                }
                match Tray::new(sound::is_on()) {
                    Ok(t) => tray = Some(t),
                    Err(e) => println!("Couldn't show the tray icon: {e:#}"),
                }
                // `mello --open` opens the app window straight away; so does a first start,
                // where the window's welcome asks for a language and voice.
                if welcome || std::env::args().any(|a| a == "--open") {
                    notify(AppEvent::Menu(MenuChoice::Open));
                }
                let cancel_notify = notify.clone();
                let theme = repo::get_setting(&settings, mello::app::window::THEME_SETTING).ok().flatten()
                    .and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "prism".into());
                match Pill::new(target, &mut web_context, &theme, old_pill(&settings).as_deref(), move || cancel_notify(AppEvent::Cancel)) {
                    Ok(p) => pill = Some(p),
                    Err(e) => println!("Couldn't show the pill (is Microsoft Edge WebView2 installed?): {e:#}"),
                }
            }
            Event::UserEvent(AppEvent::Status(status)) => {
                status_now = status;
                if let Some(t) = &tray {
                    t.show(status);
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "status": status_name(status) }));
                }
                if let Some(p) = &pill {
                    p.show_status(status);
                }
            }
            Event::UserEvent(AppEvent::Level(level)) => {
                if let Some(p) = &pill {
                    p.show_level(level);
                }
                if let Some(w) = app_window.as_ref().filter(|w| w.is_seen()) {
                    w.send(&json!({ "level": level })); // the silk swells with your voice
                }
            }
            Event::UserEvent(AppEvent::Heard { peak, verdict }) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "heard": { "peak": peak, "verdict": verdict.name() }, "mics": mic_state() }));
                }
            }
            Event::UserEvent(AppEvent::QuietTip) => {
                let _ = repo::set_setting(&settings, mello::control::QUIET_TIP_SETTING, &json!(true));
                let _ = repo::set_setting(&settings, QUIET_TIP_OPEN, &json!(true));
                println!("  tip: the microphone has been quiet for several dictations");
                if let Some(p) = &pill {
                    p.show_problem(if cfg!(windows) {
                        "Your microphone is quiet. Open Quiet Type from the tray to turn it up."
                    } else {
                        "Your microphone is quiet. Turn it up in your computer's sound settings."
                    });
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "quiet_tip": true, "mics": mic_state() }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::DismissQuietTip)) => {
                let _ = repo::set_setting(&settings, QUIET_TIP_OPEN, &json!(false));
            }
            Event::UserEvent(AppEvent::Window(Request::SetMicrophone { name })) => {
                println!("Microphone: {}", name.as_deref().unwrap_or("Windows' default"));
                let _ = repo::set_setting(&settings, mello::control::MIC_SETTING, &json!(name));
                mello::control::set_mic_choice(name);
                if let Some(w) = &app_window {
                    w.send(&json!({ "mics": mic_state() }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::SetMicLevel { level })) => {
                change_mic_level(move |_| level);
                if let Some(w) = &app_window {
                    w.send(&json!({ "mics": mic_state() }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::TurnMicUp)) => {
                change_mic_level(mello::audio::mute::turned_up);
                let _ = repo::set_setting(&settings, QUIET_TIP_OPEN, &json!(false));
                if let Some(w) = &app_window {
                    w.send(&json!({ "mics": mic_state(), "quiet_tip": false }));
                }
            }
            Event::UserEvent(AppEvent::HandsFree) => {
                if let Some(p) = &pill {
                    p.show_hands_free();
                }
            }
            Event::UserEvent(AppEvent::Partial(text)) => {
                if std::env::var_os("MELLO_PILL_STATS").is_some() {
                    println!("  pill words: {text}");
                }
                if let Some(p) = &pill {
                    p.show_partial(&text);
                }
            }
            Event::UserEvent(AppEvent::Typed(said)) => {
                if let Some(p) = pill.as_ref().filter(|_| !mello::control::is_speaking() && !cancelled.load(Ordering::Relaxed)) {
                    p.show_typed(&said);
                }
            }
            Event::UserEvent(AppEvent::TidyState) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "tidy": tidy_state() }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::Tidy { on })) => {
                let _ = repo::set_setting(&settings, mello::meant::SETTING, &json!(on));
                println!("Tidying what you say {}.", if on { "on" } else { "off" });
                set_tidy(on, &switching, &notify);
                if let Some(w) = &app_window {
                    w.send(&json!({ "tidy": tidy_state() }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::GetTidy)) => {
                if (mello::meant::model_file().is_none() || mello::meant::outdated()) && !switching.swap(true, Ordering::SeqCst) {
                    mello::download::clear_voice_stop();
                    get_tidy(&switching, &notify);
                } else {
                    notify(AppEvent::TidyState); // the page asks again if it still wants it
                }
            }
            Event::UserEvent(AppEvent::Window(Request::WhatsNewSeen)) => {
                let _ = repo::set_setting(&settings, WHATS_NEW_SEEN, &json!(true));
            }
            Event::UserEvent(AppEvent::Window(Request::StopTidy)) => {
                if TIDY_PERCENT.load(Ordering::Relaxed) <= 100 {
                    mello::download::stop_voice(); // never a voice's download: only one runs at a time
                }
            }
            Event::UserEvent(AppEvent::Window(Request::DeleteTidy)) => {
                // Not while it is being loaded or fetched.
                if mello::meant::state() != mello::meant::State::Loading && !switching.load(Ordering::SeqCst) {
                    set_tidy(false, &switching, &notify);
                    let id = mello::meant::in_use().map_or(mello::meant::SMALL.id, |info| info.id);
                    match mello::download::delete_voice(id, &paths::models_dir(), &settings) {
                        Ok(()) => {
                            println!("Deleted the model that tidies what you say.");
                            check_card(&notify);
                        }
                        Err(e) => println!("Couldn't delete the model that tidies what you say: {e:#}"),
                    }
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "tidy": tidy_state() }));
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
                if let Some(p) = pill.as_ref().filter(|_| !mello::control::is_speaking()) {
                    p.show_problem(&text);
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "problem": text })); // the pill forgets it; the window keeps it
                }
            }
            Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } => {
                if let Some(p) = &pill {
                    p.reposition();
                }
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::PauseOrResume)) => {
                let on = !paused.load(Ordering::Relaxed);
                status_now = set_paused(on, &paused, tray.as_ref(), app_window.as_ref());
            }
            Event::UserEvent(AppEvent::Window(Request::Pause { on })) => {
                status_now = set_paused(on, &paused, tray.as_ref(), app_window.as_ref());
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Sounds)) => {
                // The tray ticks its own box; the window is told.
                set_sounds(!sound::is_on(), &settings, None, app_window.as_ref());
            }
            Event::UserEvent(AppEvent::Window(Request::Sounds { on })) => {
                set_sounds(on, &settings, tray.as_ref(), None);
            }
            Event::UserEvent(AppEvent::Window(Request::PillWords { on })) => {
                mello::control::set_live_words(on);
                let _ = repo::set_setting(&settings, mello::control::LIVE_WORDS_SETTING, &json!(on));
                println!("Words in the pill {}.", if on { "on" } else { "off" });
            }
            Event::UserEvent(AppEvent::Window(Request::CrossOut { on })) => {
                mello::control::set_cross_out(on);
                let _ = repo::set_setting(&settings, mello::control::CROSS_OUT_SETTING, &json!(on));
            }
            Event::UserEvent(AppEvent::Window(Request::Ready)) => {
                if let Some(w) = &app_window {
                    let mut all = everything(&settings, &about, &words_file, status_now);
                    all["catalog"] = voices_on_offer(&laptop);
                    all["laptop"] = json!(laptop.describe());
                    all["welcome"] = json!(about.model.is_none());
                    // For people who had Quiet Type before the Cohere voices and Tidy Up.
                    all["whats_new"] = json!(about.model.is_some()
                        && !repo::get_setting(&settings, WHATS_NEW_SEEN).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false));
                    all["front"] = json!(w.is_front());
                    all["open_update"] = json!(std::mem::take(&mut open_at_update));
                    // A voice being set up keeps the processor busy; the window shouldn't judge
                    // its own smoothness meanwhile.
                    all["voice_failed"] = json!(voice_trouble());
                    all["voice_busy"] = json!(switching.load(Ordering::SeqCst));
                    w.send(&all);
                    if mello::history::left_behind() {
                        w.send(&json!({ "problem": OLD_RECORDING_STAYS })); // after: `all` clears old troubles
                    }
                    w.show();
                }
            }
            Event::UserEvent(AppEvent::Saved) => {
                if let Some(w) = &app_window {
                    w.send(&recent_history(&settings));
                    if mello::history::left_behind() {
                        w.send(&json!({ "problem": OLD_RECORDING_STAYS }));
                    }
                }
            }
            Event::UserEvent(AppEvent::Window(Request::Copy { text })) => {
                if let Err(e) = typing::copy_on_request(&text) {
                    println!("Couldn't copy it: {e:#}");
                    if let Some(w) = &app_window {
                        w.send(&json!({ "copy_failed": true }));
                    }
                }
            }
            Event::UserEvent(AppEvent::Window(Request::SaveWords { words, fixes })) => {
                let reply = match std::fs::write(&words_file, mello::words::to_text(&words, &fixes)) {
                    Ok(()) => json!({ "saved": true }),
                    Err(e) => json!({ "error": format!("Couldn't save it: {e}") }),
                };
                if let Some(w) = &app_window {
                    w.send(&reply);
                }
            }
            Event::UserEvent(AppEvent::Window(Request::AppLanguage { code })) => {
                let lang = mello::i18n::set_current(&code);
                let _ = repo::set_setting(&settings, mello::i18n::SETTING, &json!(lang));
                println!("Quiet Type's own words: {lang}");
                if let Some(p) = &pill {
                    p.set_language(lang);
                }
                if let Some(t) = &tray {
                    t.relabel();
                }
            }
            Event::UserEvent(AppEvent::Window(Request::PlayRecording { id })) => {
                if let Some(w) = &app_window {
                    match mello::history::data_url(id) {
                        Ok(data) => w.send(&json!({ "play": { "id": id, "data": data } })),
                        Err(e) => w.send(&json!({ "play": { "id": id, "error": format!("{e:#}") } })),
                    }
                }
            }
            Event::UserEvent(AppEvent::Window(Request::SaveRecording { id })) => {
                let saved = repo::transcript(&settings, id).ok().flatten()
                    .ok_or_else(|| anyhow::anyhow!("that dictation is no longer kept"))
                    .and_then(|t| mello::history::save_copy(id, &t.created_at));
                match &saved {
                    Ok((path, _)) => {
                        println!("Saved a recording to {}", path.display());
                        // Show it in File Explorer (Finder, the file manager), selected.
                        let _ = mello::system::open(mello::system::Place::FileInFolder(path));
                    }
                    Err(e) => println!("Couldn't save the recording: {e:#}"),
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "saved_recording": { "id": id, "ok": saved.is_ok(), "downloads": saved.as_ref().is_ok_and(|s| s.1) } }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::DeleteRecording { id })) => {
                if let Err(e) = mello::history::delete(&settings, id) {
                    println!("Couldn't delete a dictation: {e:#}");
                    if let Some(w) = &app_window {
                        w.send(&json!({ "problem": "Couldn't delete that recording: another program is using it. Try again." }));
                    }
                }
                if let Some(w) = &app_window {
                    w.send(&recent_history(&settings));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::TalkMode { mode })) => {
                if let Some(m) = mello::control::TalkMode::parse(&mode) {
                    mello::control::set_talk_mode(m);
                    let _ = repo::set_setting(&settings, mello::control::TALK_MODE_SETTING, &json!(m.name()));
                    println!("Talk mode: {}", m.name());
                }
            }
            Event::UserEvent(AppEvent::Window(Request::Motion { choice })) => {
                if ["auto", "full", "light", "still"].contains(&choice.as_str()) {
                    let _ = repo::set_setting(&settings, MOTION_SETTING, &json!(choice));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::TextSize { size })) => {
                if ["small", "medium", "large"].contains(&size.as_str()) {
                    let _ = repo::set_setting(&settings, TEXT_SIZE_SETTING, &json!(size));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::Theme { name })) => {
                if mello::app::window::THEMES.contains(&name.as_str()) {
                    if let Some(p) = &pill {
                        p.set_look(&name, None);
                    }
                    let _ = repo::set_setting(&settings, OLD_PILL, &serde_json::Value::Null);
                    let _ = repo::set_setting(&settings, mello::app::window::THEME_SETTING, &serde_json::Value::String(name));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::OldPill { name })) => {
                if mello::app::pill::OLD_PILLS.contains(&name.as_str()) {
                    if let Some(p) = &pill {
                        p.set_look("prism", Some(&name));
                    }
                    let _ = repo::set_setting(&settings, OLD_PILL, &json!(name));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::UseVoice { language: lang, model })) => {
                let notify = notify.clone();
                match voice_to_use(&lang, &model) {
                    None => notify(AppEvent::Voice { stage: "error", done: 0, total: 0, detail: "That voice isn't offered for this language.".into() }),
                    Some(_) if switching.swap(true, Ordering::SeqCst) => {
                        notify(AppEvent::Voice { stage: "error", done: 0, total: 0, detail: "Another voice is still being set up.".into() })
                    }
                    Some(info) => {
                        let (swap_tx, switching) = (swap_tx.clone(), switching.clone());
                        mello::download::clear_voice_stop();
                        std::thread::spawn(move || {
                            match switch_voice(&lang, info, &swap_tx, &notify) {
                                Ok(()) => {}
                                Err(e) if e.downcast_ref::<mello::download::Stopped>().is_some() => {
                                    println!("Stopped downloading {}.", info.display_name);
                                    notify(AppEvent::Voice { stage: "stopped", done: 0, total: 0, detail: String::new() });
                                }
                                Err(e) => {
                                    println!("Couldn't switch voice: {e:#}");
                                    notify(AppEvent::Voice { stage: "error", done: 0, total: 0, detail: format!("{e:#}") });
                                }
                            }
                            switching.store(false, Ordering::SeqCst);
                        });
                    }
                }
            }
            Event::UserEvent(AppEvent::Window(Request::StopVoice)) => mello::download::stop_voice(),
            Event::UserEvent(AppEvent::Window(Request::DeleteVoice { model })) => {
                // Only a voice from the catalog, and not while one is being set up.
                match mello::catalog::find(&model) {
                    Some(info) if !switching.swap(true, Ordering::SeqCst) => {
                        let in_use = about.model.is_some_and(|m| m.id == info.id);
                        if in_use {
                            // Put it down first; the window then says "No voice yet" and offers the others.
                            about.model = None;
                            let _ = repo::forget_setting(&settings, "model_id");
                            set_voice_trouble(None);
                            let _ = swap_tx.send(Box::new(mello::stt::NoVoice));
                        }
                        let (switching, notify) = (switching.clone(), notify.clone());
                        std::thread::spawn(move || {
                            let ok = delete_when_free(info, if in_use { 80 } else { 1 });
                            switching.store(false, Ordering::SeqCst);
                            notify(AppEvent::VoiceDeleted { model, ok });
                        });
                    }
                    _ => notify(AppEvent::VoiceDeleted { model, ok: false }),
                }
            }
            Event::UserEvent(AppEvent::VoiceDeleted { model, ok }) => {
                if let Some(w) = &app_window {
                    let mut all = everything(&settings, &about, &words_file, status_now);
                    all["catalog"] = voices_on_offer(&laptop);
                    all["voice_failed"] = json!(voice_trouble());
                    all["voice_deleted"] = json!({ "model": model, "ok": ok });
                    w.send(&all);
                }
            }
            Event::UserEvent(AppEvent::Voice { stage, done, total, detail }) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "voice": { "stage": stage, "done": done, "total": total, "detail": detail } }));
                }
            }
            Event::UserEvent(AppEvent::VoiceReady { language: lang, model, device }) => {
                if let Some(info) = mello::catalog::find(model) {
                    if let Ok(mut l) = language.lock() {
                        *l = lang.clone();
                    }
                    mello::typing::set_language(&lang);
                    set_voice_trouble(None);
                    about = About { language: lang, model: Some(info), device };
                    println!("Now using {} ({}).", info.display_name, about.language);
                }
                if let Some(w) = &app_window {
                    let mut all = everything(&settings, &about, &words_file, status_now);
                    all["catalog"] = voices_on_offer(&laptop);
                    all["voice_failed"] = json!(null);
                    all["voice"] = json!({ "stage": "ready", "done": 0, "total": 0, "detail": "" });
                    w.send(&all);
                }
            }
            Event::UserEvent(AppEvent::Window(Request::WelcomeDone)) => {
                println!("Welcome finished.");
                let _ = repo::set_setting(&settings, WHATS_NEW_SEEN, &json!(true)); // all of it is new to them
                // A voice-typing key is only useful if Quiet Type is already running, so a new
                // install starts with Windows; the switch in Settings turns it off.
                // Not a private copy: it would come up without its own data folder.
                let own = std::env::var_os("MELLO_DATA_DIR").is_none();
                match own.then(|| start_at_login(true, &settings)).unwrap_or(Ok(())) {
                    Ok(()) => println!("Start with Windows: {own}."),
                    Err(e) => eprintln!("Couldn't turn on starting with Windows: {e:#}"),
                }
                if let Some(w) = &app_window { w.send(&json!({ "start_with_windows": mello::autostart::is_on() })); }
            }
            Event::UserEvent(AppEvent::Window(Request::StartWithWindows { on })) => {
                if on && !mello::autostart::settled() {
                    notify(AppEvent::Problem(mello::i18n::t("Move Quiet Type to Applications first. It will then open at login by itself.")));
                }
                match start_at_login(on, &settings) {
                    Ok(()) => println!("Start with Windows {}.", if on { "on" } else { "off" }),
                    Err(e) => eprintln!("Couldn't change starting with Windows: {e:#}"),
                }
                if let Some(w) = &app_window { w.send(&json!({ "start_with_windows": mello::autostart::is_on() })); }
            }
            Event::UserEvent(AppEvent::Window(Request::WindowDrag)) => {
                if let Some(w) = &app_window { w.drag(); }
            }
            Event::UserEvent(AppEvent::Window(Request::WindowMinimize)) => {
                if let Some(w) = &app_window { w.minimize(); }
            }
            Event::UserEvent(AppEvent::Window(Request::WindowMaximize)) => {
                if let Some(w) = &app_window { w.toggle_maximize(); }
            }
            Event::UserEvent(AppEvent::Window(Request::WindowClose)) => {
                app_window = None; // the same as Windows' close button: made again next time
            }
            Event::UserEvent(AppEvent::Window(Request::PickKey)) => {
                // A dictation still listening waits for the old key to stop it; once the key
                // changes nothing could, and the pill would stay. Cancel it first, like the ×.
                if status_now == Status::Listening && !cancelled.swap(true, Ordering::Relaxed) {
                    println!("  cancelled: you're choosing a new talk key");
                    if let Some(p) = &pill {
                        p.cancel();
                    }
                }
                hotkey::pick_next_key();
            }
            Event::UserEvent(AppEvent::Window(Request::DefaultKey)) => {
                hotkey::set_talk_key(hotkey::DEFAULT_KEY);
                let _ = repo::set_setting(&settings, hotkey::TALK_KEY_SETTING, &json!(hotkey::DEFAULT_KEY));
                println!("Talk key: Right Ctrl");
                if let Some(w) = &app_window {
                    w.send(&json!({ "hotkey": talk_key_state(None) }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::SetKey { vk })) => {
                // The window caught the key you pressed after Change (and already shows it).
                hotkey::stop_picking();
                // Esc while picking keeps the key you had.
                let problem = if vk == 0x1B { None } else { hotkey::cannot_be_talk_key(vk) };
                if vk != 0x1B && problem.is_none() {
                    hotkey::set_talk_key(vk);
                    let _ = repo::set_setting(&settings, hotkey::TALK_KEY_SETTING, &json!(vk));
                    println!("Talk key: {}", hotkey::key_name(vk));
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "hotkey": talk_key_state(problem) }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::OpenFolder)) => {
                let _ = mello::system::open(mello::system::Place::Folder(&paths::data_dir()));
            }
            Event::UserEvent(AppEvent::Window(Request::MicCheck)) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "mic_blocked": mello::mic_access::blocked(), "keys_blocked": !hotkey::allowed() }));
                    look_for_mics(&notify);
                }
            }
            Event::UserEvent(AppEvent::Mics(mics)) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "mics": mics }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::OpenMicPrivacy)) => {
                let _ = mello::system::open(mello::system::Place::MicPrivacy);
            }
            Event::UserEvent(AppEvent::Window(Request::OpenAccessibility)) => {
                #[cfg(target_os = "macos")]
                mello::mac::keys::ask_for_access();
                let _ = mello::system::open(mello::system::Place::Accessibility);
            }
            Event::UserEvent(AppEvent::Window(Request::OpenSoundSettings)) => {
                let _ = mello::system::open(mello::system::Place::SoundSettings);
            }
            Event::UserEvent(AppEvent::Update(state)) => {
                if let Some(t) = &tray {
                    let waits = matches!(state["state"].as_str(), Some("available" | "failed"));
                    // A check that is under way, or failed without news, changes nothing here.
                    if waits && state["version"].is_string() || state["state"] == "current" {
                        t.show_update(state["version"].as_str().filter(|_| waits));
                    }
                }
                if let Some(w) = &app_window {
                    w.send(&json!({ "update": state }));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::CheckUpdates)) => {
                let n = notify.clone();
                std::thread::spawn(move || mello::update::check(&n, true));
            }
            Event::UserEvent(AppEvent::Window(Request::InstallUpdate)) => {
                let n = notify.clone();
                std::thread::spawn(move || mello::update::install(&n));
            }
            Event::UserEvent(AppEvent::Window(Request::AutoUpdates { on })) => {
                let _ = repo::set_setting(&settings, mello::update::AUTO_SETTING, &json!(on));
                println!("Checking for updates automatically {}.", if on { "on" } else { "off" });
            }
            Event::UserEvent(AppEvent::Window(Request::OpenLink { url })) => {
                if mello::app::window::safe_link(&url) {
                    let _ = mello::system::open(mello::system::Place::Web(&url));
                }
            }
            Event::UserEvent(AppEvent::Window(Request::Front)) => {
                if let Some(w) = &app_window {
                    w.send(&json!({ "front": w.is_front() }));
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(front), .. }
                if app_window.as_ref().is_some_and(|w| w.id() == window_id) =>
            {
                // The page itself only knows once it was clicked: its pictures move while in front.
                if let Some(w) = &app_window {
                    w.send(&json!({ "front": front }));
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. }
                if app_window.as_ref().is_some_and(|w| w.id() == window_id) =>
            {
                app_window = None; // closed for good; made again next time, so mello stays light
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Quit)) => {
                tray = None; // removes the icon from the tray before leaving
                pill = None;
                app_window = None;
                *control_flow = ControlFlow::Exit;
            }
            // A Mac starts no second copy when you open a running app again (Dock, Launchpad,
            // Finder): it asks this one to "reopen" instead.
            Event::Reopen { .. } => notify(AppEvent::Menu(MenuChoice::Open)),
            Event::UserEvent(AppEvent::Menu(MenuChoice::Update)) => {
                match &app_window {
                    Some(w) => w.send(&json!({ "open_update": true })),
                    None => open_at_update = true, // once the page is ready
                }
                notify(AppEvent::Menu(MenuChoice::Open));
            }
            Event::UserEvent(AppEvent::Menu(MenuChoice::Open)) => match &app_window {
                Some(w) => w.focus(),
                None => {
                    let n = notify.clone();
                    match AppWindow::new(target, &mut web_context, move |r| n(AppEvent::Window(r))) {
                        Ok(w) => app_window = Some(w),
                        Err(e) => println!("Couldn't open the window: {e:#}"),
                    }
                }
            },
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

/// What the app window's Model page describes. `model` is None until a voice is chosen.
struct About {
    language: String,
    model: Option<&'static ModelInfo>,
    device: &'static str,
}

fn device_name(device: mello::stt::Device) -> &'static str {
    if device == mello::stt::Device::Gpu { "graphics card" } else { "processor" }
}

/// A voice from the window, only if it is one the window may list for that language.
fn voice_to_use(language: &str, model: &str) -> Option<&'static ModelInfo> {
    setup::choosable(language).into_iter().find(|m| m.id == model)
}

/// Downloads (if needed), checks and loads a voice, hands it to the worker and remembers the
/// choice. Runs on its own thread; the window hears how it's going.
fn switch_voice(
    language: &str,
    info: &'static ModelInfo,
    swap: &mpsc::Sender<Box<dyn mello::stt::Transcriber>>,
    notify: &Notify,
) -> anyhow::Result<()> {
    let conn = db::open(&paths::db_path())?;
    let total = info.total_bytes();
    println!("Setting up {} for {language}...", info.display_name);
    // Already on this laptop: the files are only re-checked, so don't say "Downloading".
    let already = setup::is_downloaded(info);
    let dir = paths::models_dir().join(info.id);
    // Step 1 of 3: download (or say it's already here). A file is fingerprinted as it arrives.
    if already {
        notify(AppEvent::Voice { stage: "download", done: total, total, detail: "already".into() });
        mello::download::record_model(&conn, info)?;
    } else {
        // About eight times a second, so the window's progress moves instead of jumping.
        let mut told: Option<std::time::Instant> = None;
        let fetched = mello::download::download(info, &paths::models_dir(), &conn, &mut |done, total| {
            if done == total || told.is_none_or(|t| t.elapsed().as_millis() >= 120) {
                told = Some(std::time::Instant::now());
                notify(AppEvent::Voice { stage: "download", done, total, detail: String::new() });
            }
        });
        if let Err(e) = fetched {
            if e.downcast_ref::<mello::download::Stopped>().is_some() {
                // You stopped it with the ×: none of it is kept, not even the files already done.
                mello::download::delete_voice(info.id, &paths::models_dir(), &conn)?;
            }
            return Err(e);
        }
    }
    // Step 2 of 3: re-read every file and check it is exactly the one its maker published,
    // the same check made before every load. A file damaged on disk is fetched again.
    let mut shown = u64::MAX;
    let mut check = |done: u64, total: u64| {
        let pct = done * 100 / total.max(1);
        if pct != shown {
            shown = pct;
            notify(AppEvent::Voice { stage: "verify", done, total, detail: String::new() });
        }
    };
    if mello::stt::verify_files(info, &dir, &mut check).is_err() {
        println!("A file of {} is damaged; fetching it again.", info.display_name);
        mello::download::download(info, &paths::models_dir(), &conn, &mut |done, total| {
            notify(AppEvent::Voice { stage: "download", done, total, detail: String::new() });
        })?;
        mello::stt::verify_files(info, &dir, &mut check)?;
    }
    // Step 3 of 3: load it, on the processor or the graphics card, whichever is faster.
    notify(AppEvent::Voice { stage: "load", done: 0, total, detail: String::new() });
    let (engine, device) = setup::load_fastest_checked(info, &dir, language, &conn)?;
    swap.send(engine).map_err(|_| anyhow::anyhow!("mello's worker has stopped"))?;
    repo::set_setting(&conn, "language", &json!(language))?;
    repo::set_setting(&conn, "model_id", &json!(info.id))?;
    notify(AppEvent::VoiceReady { language: language.to_string(), model: info.id, device: device_name(device) });
    Ok(())
}

/// Every offered language with its voices, the one that suits this laptop first.
fn voices_on_offer(laptop: &mello::hardware::Laptop) -> serde_json::Value {
    let power = laptop.power();
    let langs: Vec<_> = mello::languages::offered()
        .into_iter()
        .map(|l| {
            let best = mello::catalog::recommended_for(l.code, power).map(|m| m.id);
            let smallest = mello::catalog::smallest_for(l.code);
            let voices: Vec<_> = setup::options_for_laptop(l.code, power)
                .into_iter()
                .map(|m| json!({
                    "id": m.id, "name": m.display_name, "blurb": m.blurb,
                    "accuracy": mello::catalog::accuracy_line(l.code, m.id),
                    "size": setup::megabytes(m.total_bytes()),
                    "installed": setup::is_downloaded(m),
                    "recommended": Some(m.id) == best,
                    "heavy": !m.weight.suits(power),
                    "smallest": Some(m.id) == smallest,
                }))
                .collect();
            json!({ "code": l.code, "english": l.english, "native": l.native, "voices": voices })
        })
        .collect();
    json!(langs)
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Idle => "ready",
        Status::Listening => "listening",
        Status::Working => "working",
        Status::Paused => "paused",
    }
}

fn set_paused(on: bool, paused: &AtomicBool, tray: Option<&Tray>, window: Option<&AppWindow>) -> Status {
    paused.store(on, Ordering::Relaxed);
    hotkey::set_paused(on);
    println!("{}", if on { "Paused." } else { "Resumed." });
    let status = if on { Status::Paused } else { Status::Idle };
    if let Some(t) = tray {
        t.show(status);
    }
    if let Some(w) = window {
        w.send(&json!({ "status": status_name(status) }));
    }
    status
}

fn set_sounds(on: bool, settings: &db::Connection, tray: Option<&Tray>, window: Option<&AppWindow>) {
    sound::set_on(on);
    let _ = repo::set_setting(settings, sound::SETTING, &serde_json::Value::Bool(on));
    println!("Sounds {}.", if on { "on" } else { "off" });
    if let Some(t) = tray {
        t.show_sounds(on);
    }
    if let Some(w) = window {
        w.send(&json!({ "sounds": on }));
    }
}

const OLD_RECORDING_STAYS: &str = "Couldn't delete an old recording: another program is using it. Quiet Type will try again.";

/// Your recent dictations (newest first) and how many there are in all.
fn recent_history(conn: &db::Connection) -> serde_json::Value {
    let rows = repo::recent_transcripts(conn, 200).unwrap_or_default();
    let rows: Vec<_> = rows
        .into_iter()
        .map(|t| json!({ "id": t.id, "at": t.created_at, "text": t.text, "app": t.app_name, "secs": t.duration_ms as f64 / 1000.0, "said": t.said,
            "audio": mello::history::wav_path(t.id).exists() }))
        .collect();
    json!({ "history": rows, "count": repo::transcript_count(conn).unwrap_or(0) })
}

/// Everything the app window shows, sent when its page has loaded.
/// The "Buy me a coffee" link on the About page. Empty until there is one; the card then
/// says "Coming soon".
const DONATE_URL: &str = "https://buymeacoffee.com/hydersyed";

/// The quiet-microphone tip waits in the window until you turn the microphone up or close it.
const QUIET_TIP_OPEN: &str = "quiet_tip_open";

/// The microphones for the Settings picker, the one chosen, and its level in Windows.
/// Asked on a thread of its own: Windows' audio calls want their own COM setup, which the
/// window's thread has already set up differently.
fn mic_state() -> serde_json::Value {
    std::thread::spawn(|| {
        let chosen = mello::control::mic_choice();
        let (list, default) = mello::audio::capture::input_devices().unwrap_or_default();
        let names: Vec<String> = list.into_iter().map(|(name, _)| name).collect();
        // A chosen microphone that is unplugged falls back to the default, as recording does.
        let in_use = chosen.clone().filter(|c| names.contains(c));
        let level = mello::audio::mute::mic_level(in_use.as_deref()).ok();
        json!({ "list": names, "chosen": chosen, "default": default, "level": level })
    })
    .join()
    .unwrap_or_else(|_| json!({ "list": [] }))
}

/// Looks, in the background, which microphones are plugged in now, and tells the window. One
/// look at a time, and none while you speak.
fn look_for_mics(notify: &Notify) {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    if mello::control::is_speaking() || LOOKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let notify = notify.clone();
    std::thread::spawn(move || {
        notify(AppEvent::Mics(mic_state())); // the page draws its list again only if it changed
        LOOKING.store(false, Ordering::SeqCst);
    });
}

/// Changes the level, in Windows, of the microphone mello uses. Only when you ask.
fn change_mic_level(to: impl FnOnce(f32) -> f32 + Send + 'static) {
    let _ = std::thread::spawn(move || {
        let names: Vec<String> = mello::audio::capture::input_devices()
            .map(|(list, _)| list.into_iter().map(|(name, _)| name).collect())
            .unwrap_or_default();
        let in_use = mello::control::mic_choice().filter(|c| names.contains(c));
        let result = mello::audio::mute::mic_level(in_use.as_deref()).and_then(|now| {
            let new = to(now);
            mello::audio::mute::set_mic_level(in_use.as_deref(), new)?;
            println!("Microphone level in Windows: {:.0}% -> {:.0}%", now * 100.0, new * 100.0);
            Ok(())
        });
        if let Err(e) = result {
            println!("  couldn't change the microphone level: {e:#}");
        }
    })
    .join();
}

fn everything(conn: &db::Connection, about: &About, words_file: &std::path::Path, status: Status) -> serde_json::Value {
    let mut all = recent_history(conn);
    let text = std::fs::read_to_string(words_file).unwrap_or_default();
    let (plain, fixes) = mello::words::for_editing(&text);
    let lang = mello::languages::find(&about.language);
    let installed: Vec<_> = repo::installed_models(conn, &about.language)
        .unwrap_or_default()
        .into_iter()
        .map(|r| json!({ "id": r.id, "name": r.display_name }))
        .collect();
    let extra = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "hotkey": talk_key_state(None),
        "tidy": tidy_state(),
        "app_language": mello::i18n::current(),
        "talk_mode": mello::control::talk_mode().name(),
        // Names and notes for every key, so the window can show a new key the moment you press it.
        "keys": hotkey::key_table().into_iter()
            .map(|(vk, name, note, problem)| json!({ "vk": vk, "name": name, "note": note, "problem": problem }))
            .collect::<Vec<_>>(),
        "motion": repo::get_setting(conn, MOTION_SETTING).ok().flatten()
            .and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "auto".into()),
        "text_size": repo::get_setting(conn, TEXT_SIZE_SETTING).ok().flatten()
            .and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "small".into()),
        "status": status_name(status),
        "sounds": sound::is_on(),
        "start_with_windows": mello::autostart::is_on(),
        "pill_words": mello::control::live_words(),
        "cross_out": mello::control::cross_out(),
        "update_auto": mello::update::auto_on(conn),
        "update": mello::update::shown(),
        "mics": mic_state(),
        "mic_blocked": mello::mic_access::blocked(),
        // Which system this is (the page hides rows that don't apply and words some lines
        // its way), whether a Mac still has to allow the talk key, and Linux under Wayland.
        "system": mello::keymap::CURRENT.name(),
        "keys_blocked": !hotkey::allowed(),
        "default_key": hotkey::DEFAULT_KEY,
        "wayland": cfg!(target_os = "linux") && on_wayland(),
        "quiet_tip": repo::get_setting(conn, QUIET_TIP_OPEN).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false),
        "old_pill": old_pill(conn),
        "theme": repo::get_setting(conn, mello::app::window::THEME_SETTING).ok().flatten()
            .and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "prism".into()),
        "words": { "plain": plain, "fixes": fixes },
        "language": {
            "code": about.language,
            "english": lang.map_or(about.language.as_str(), |l| l.english),
            "native": lang.map_or(about.language.as_str(), |l| l.native),
        },
        "model": about.model.map(|m| json!({ "id": m.id, "name": m.display_name, "blurb": m.blurb, "credit": m.credit,
                   "accuracy": mello::catalog::accuracy_line(&about.language, m.id),
                   "licence": m.licence, "source": m.source_url, "device": format!("This laptop's {}", about.device) })),
        "installed": installed,
        "donate": DONATE_URL,
        "credits": [
            { "name": "sherpa-onnx", "what": "runs Parakeet, SenseVoice, Dolphin and Omnilingual (Apache-2.0)", "url": "https://github.com/k2-fsa/sherpa-onnx" },
            { "name": "whisper.cpp", "what": "runs Whisper (MIT)", "url": "https://github.com/ggml-org/whisper.cpp" },
            { "name": "llama.cpp", "what": "runs Cohere Transcribe and Tidy Up (MIT)", "url": "https://github.com/ggml-org/llama.cpp" },
            { "name": "Tidy Up", "what": mello::meant::SMALL.credit.to_string() + " (Apache 2.0)", "url": "https://huggingface.co/Qwen" },
            { "name": "Hedvig Letters Serif", "what": "typeface by Kanon Foundry (SIL OFL 1.1)", "url": "https://github.com/KanonFoundry/HedvigLetters" },
            { "name": "Schibsted Grotesk", "what": "typeface by the Schibsted Grotesk authors (SIL OFL 1.1)", "url": "https://github.com/schibsted/schibsted-grotesk" },
            { "name": "tao, wry and tray-icon", "what": "windows, pages and the tray (MIT / Apache-2.0)", "url": "https://github.com/tauri-apps/wry" },
            { "name": "ONNX Runtime", "what": "by Microsoft, under sherpa-onnx's voices (MIT)", "url": "https://github.com/microsoft/onnxruntime" },
            { "name": "OpenCC", "what": "Chinese character tables by Carbo Kuo and contributors (Apache-2.0)", "url": "https://github.com/BYVoid/OpenCC" },
            { "name": "FLEURS", "what": "one English sentence by Google, to time your laptop (CC BY 4.0)", "url": "https://huggingface.co/datasets/google/fleurs" },
        ],
    });
    if let (Some(all), Some(extra)) = (all.as_object_mut(), extra.as_object()) {
        all.extend(extra.clone());
    }
    // Everyone whose voice Quiet Type offers, the one in use first.
    if let Some(list) = all["credits"].as_array_mut() {
        let mut voices: Vec<_> = about.model.into_iter().collect();
        for m in mello::catalog::CATALOG {
            if !voices.iter().any(|v| v.credit == m.credit) {
                voices.push(m);
            }
        }
        let voices = voices.iter().map(|m| json!({ "name": m.display_name, "what": format!("{} ({})", m.credit, m.licence), "url": m.source_url }));
        list.splice(0..0, voices);
    }
    all
}

/// The talk key for the window: its name, a note if it normally types, and why a key you
/// just pressed couldn't be used.
fn talk_key_state(problem: Option<&str>) -> serde_json::Value {
    let vk = hotkey::talk_key();
    json!({ "name": hotkey::key_name(vk), "note": hotkey::talk_key_note(vk), "problem": problem, "default": vk == hotkey::DEFAULT_KEY })
}

/// Finds out beside everything else whether the graphics card suits Tidy Up, for its offer. It
/// takes up to two seconds, and the window stood still that long when it asked by itself.
fn check_card(notify: &Notify) {
    if mello::meant::card_fits_known().is_some() || !mello::meant::can_install() || mello::llama::program().is_none() {
        return;
    }
    let notify = notify.clone();
    std::thread::spawn(move || {
        mello::meant::card_fits();
        notify(AppEvent::TidyState);
    });
}

/// Turns tidying on (its model is loaded in the background) or off (its memory is given back).
fn set_tidy(on: bool, switching: &Arc<AtomicBool>, notify: &Notify) {
    if !mello::meant::turn_on(on) {
        return; // already loading or loaded, or turned off
    }
    let (switching, notify) = (switching.clone(), notify.clone());
    std::thread::spawn(move || {
        // Your voice first: it matters more, and it is timed while it loads.
        while switching.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let started = Instant::now();
        match mello::meant::load() {
            Ok(()) => println!("Ready to tidy what you say, after {} ms.", started.elapsed().as_millis()),
            Err(e) => println!("Couldn't load the model that tidies what you say: {e:#}"),
        }
        notify(AppEvent::TidyState);
    });
}

/// How far the download of the tidying model is; over 100 while there is none.
static TIDY_PERCENT: AtomicU8 = AtomicU8::new(NO_DOWNLOAD);
const NO_DOWNLOAD: u8 = 255;
/// The last download failed (not: was stopped by you).
const DOWNLOAD_FAILED: u8 = 254;

/// Downloads the model that tidies and turns it on. The caller has set `switching`.
fn get_tidy(switching: &Arc<AtomicBool>, notify: &Notify) {
    let (switching, notify) = (switching.clone(), notify.clone());
    TIDY_PERCENT.store(0, Ordering::Relaxed);
    notify(AppEvent::TidyState);
    std::thread::spawn(move || {
        let info = &mello::meant::SMALL;
        let fetched = db::open(&paths::db_path()).and_then(|conn| {
            let mut progress = |done: u64, total: u64| {
                let percent = (done * 100 / total.max(1)) as u8;
                if TIDY_PERCENT.swap(percent, Ordering::Relaxed) != percent {
                    notify(AppEvent::TidyState);
                }
            };
            mello::meant::install_spare(&mut progress)?;
            let fetched = mello::download::fetch_files(info, &paths::models_dir(), &conn, &mut progress);
            match fetched {
                Ok(_) => repo::set_setting(&conn, mello::meant::SETTING, &json!(true)).map(|()| true),
                Err(e) if e.downcast_ref::<mello::download::Stopped>().is_some() && mello::meant::outdated() => {
                    mello::meant::drop_half_download();
                    Ok(false)
                }
                Err(e) if e.downcast_ref::<mello::download::Stopped>().is_some() => {
                    mello::download::delete_voice(info.id, &paths::models_dir(), &conn).map(|()| false)
                }
                Err(e) => Err(e),
            }
        });
        TIDY_PERCENT.store(if fetched.is_err() { DOWNLOAD_FAILED } else { NO_DOWNLOAD }, Ordering::Relaxed);
        switching.store(false, Ordering::SeqCst);
        match fetched {
            Ok(true) => {
                set_tidy(false, &switching, &notify); // lets go of the older one, if it was in use
                set_tidy(true, &switching, &notify)
            }
            Ok(false) => println!("Stopped downloading {}.", info.display_name),
            Err(e) => println!("Couldn't download {}: {e:#}", info.display_name),
        }
        notify(AppEvent::TidyState);
    });
}

/// The tidying row for the window: null where it can't work (the row is then hidden), an offer
/// to download its model where that is missing, else the switch.
fn tidy_state() -> serde_json::Value {
    use mello::meant::State;
    if mello::llama::program().is_none() {
        return serde_json::Value::Null;
    }
    let percent = TIDY_PERCENT.load(Ordering::Relaxed);
    if percent <= 100 || mello::meant::model_file().is_none() {
        if !mello::meant::can_install() {
            return serde_json::Value::Null;
        }
        let info = &mello::meant::SMALL;
        return json!({
            "state": if percent <= 100 { "downloading" } else { "absent" },
            "percent": percent.min(100),
            "failed": percent == DOWNLOAD_FAILED,
            "size": setup::megabytes(info.total_bytes()),
            "slow": mello::meant::card_fits_known() == Some(false),
        });
    }
    let state = match mello::meant::state() {
        State::Off => "off",
        State::Loading => "loading",
        State::Ready => "ready",
        State::Failed => "failed",
    };
    if mello::meant::outdated() {
        let size = setup::megabytes(mello::meant::SMALL.total_bytes());
        return json!({ "state": state, "newer": true, "size": size, "failed": percent == DOWNLOAD_FAILED });
    }
    json!({ "state": state })
}

/// Types the text into the app in front, or leaves it to paste where typing can't work, and
/// tells the pill how it went (`crossed`: see `AppEvent::Typed`). True when the text was typed.
fn put_text(text: &str, crossed: Vec<(String, bool)>, latency_ms: u64, window: isize, notify: &Notify) -> bool {
    // What you dictate is never written to the log, unless you ask for it while testing.
    let shown = if std::env::var_os("MELLO_SHOW_WORDS").is_some() { text.to_string() } else { format!("{} letters", text.chars().count()) };
    // You went to another window while it was working: your words don't belong there.
    if !mello::foreground::still_in_front(window) {
        match typing::copy_for_you(text) {
            Ok(()) => {
                println!("  copied (another window is in front): {shown}");
                let said = mello::i18n::t("You switched to another window, so your words are copied: press Ctrl+V where you want them.");
                notify(AppEvent::Problem(if cfg!(target_os = "macos") { said.replace("Ctrl+V", "Cmd+V") } else { said }));
            }
            Err(e) => notify(AppEvent::Problem(format!("Couldn't copy it: {e:#}"))),
        }
        return false;
    }
    if let Some(why) = mello::foreground::why_you_must_paste() {
        // The system would silently drop our keys: leave the words for you to paste.
        match typing::copy_for_you(text) {
            Ok(()) => {
                println!("  copied ({why}): {shown}");
                notify(AppEvent::Problem(mello::i18n::t(why)));
            }
            Err(e) => notify(AppEvent::Problem(format!("Couldn't copy it: {e:#}"))),
        }
        return false;
    }
    // The pill says Done as soon as your words are in, not after your clipboard is back too.
    match typing::type_text(text, || notify(AppEvent::Typed(crossed))) {
        Ok(()) => {
            println!("  typed in {latency_ms} ms: {shown}");
            true
        }
        Err(e) => {
            println!("  couldn't type it ({e:#}): {shown}");
            notify(AppEvent::Problem(format!("Couldn't type it: {e:#}. Your words are in History.")));
            false
        }
    }
}

/// What History shows for a dictation that couldn't be turned into words.
const NOT_HEARD: &str = "(Not typed: part of this couldn't be heard. Play it to listen again.)";

/// Why the voice you use couldn't be loaded, until it (or another) is.
static VOICE_TROUBLE: Mutex<Option<String>> = Mutex::new(None);
fn voice_trouble() -> Option<String> {
    VOICE_TROUBLE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
fn set_voice_trouble(why: Option<String>) {
    *VOICE_TROUBLE.lock().unwrap_or_else(|e| e.into_inner()) = why;
}

/// Set when Quiet Type should start at sign-in but ran from a Mac's disk image, which won't be
/// there then: it is done the first time it runs from where it is installed.
const LOGIN_LATER: &str = "start_at_login_later";
fn start_at_login(on: bool, settings: &db::Connection) -> anyhow::Result<()> {
    let later = on && !mello::autostart::settled();
    repo::set_setting(settings, LOGIN_LATER, &json!(later))?;
    anyhow::ensure!(!later, "Quiet Type isn't installed yet: it runs from a temporary place");
    mello::autostart::set(on)
}

/// The saved background-motion choice (see FX in ui/app.html).
const MOTION_SETTING: &str = "motion";
/// Set once the What's new card (Cohere Nano and Tidy Up) has been closed.
const WHATS_NEW_SEEN: &str = "whats_new_seen";
/// The older pill you picked, if any.
const OLD_PILL: &str = "old_pill";
fn old_pill(conn: &db::Connection) -> Option<String> {
    let saved = repo::get_setting(conn, OLD_PILL).ok().flatten()?.as_str()?.to_string();
    mello::app::pill::OLD_PILLS.contains(&saved.as_str()).then_some(saved)
}
/// How big the window's text is: "small", "medium" or "large".
const TEXT_SIZE_SETTING: &str = "text_size";

/// Deletes a voice. Windows refuses while its files are open, and the voice in use takes a few
/// seconds to let go of them (it may be finishing a dictation): `tries` times, 250 ms apart.
fn delete_when_free(info: &'static mello::catalog::ModelInfo, tries: u32) -> bool {
    let mut left = tries;
    loop {
        left -= 1;
        match db::open(&paths::db_path()).and_then(|conn| mello::download::delete_voice(info.id, &paths::models_dir(), &conn)) {
            Ok(()) => {
                println!("Deleted {}.", info.display_name);
                return true;
            }
            Err(e) if left == 0 => {
                println!("Couldn't delete {}: {e:#}", info.display_name);
                return false;
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(250)),
        }
    }
}

/// What the pill says when a recording gave nothing to type.
fn skipped_message(why: &str) -> String {
    match why {
        // True for every talk mode (hold, tap, press to start): it says what to change, not how to press.
        "too short" => "I didn't hear speech. Try a little closer to the microphone.".into(),
        "silent" => "Heard nothing: check that your microphone isn't muted.".into(),
        _ => "I didn't catch any words. Try again.".into(),
    }
}

/// Whether this Linux desktop runs Wayland (the talk key then only works in X11 apps).
fn on_wayland() -> bool {
    #[cfg(target_os = "linux")]
    return mello::linux::on_wayland();
    #[cfg(not(target_os = "linux"))]
    false
}
