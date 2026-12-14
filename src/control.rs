//! The control thread: turns Right Ctrl presses into recordings.
//!
//! Key down → start the microphone. Key up → stop it and hand the recording to the worker.
//! It used to be mello's main loop; it moved to its own thread so the main thread is free
//! for the windows and the tray (see `docs/learn/14-the-app.md`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::app::{AppEvent, Notify, Status};
use crate::audio::capture::{Recorder, needs_reopen};
use crate::audio::mute::default_mic_muted;
use crate::foreground::foreground_app;
use crate::hotkey::KeyEvent;
use crate::pipeline::Job;

/// The word list is switched off until it is finished (owner's decision, 2026-12-15).
pub const WORD_LIST_ON: bool = false;

/// How often the pill's preview is refreshed while you speak.
const PREVIEW_EVERY: Duration = Duration::from_millis(1000);
/// How much of the end of your speech each preview transcribes. The pill only shows the last
/// line or two, and a short piece keeps each preview quick however long you talk.
/// (4 s: a preview still running when you let go delays your text by up to its own length,
/// about half a second here, where 6 s cost about 0.8 s.)
const PREVIEW_SECS: f32 = 4.0;

/// What the control thread needs.
pub struct Control {
    pub keys: Receiver<KeyEvent>,
    pub jobs: Sender<Job>,
    pub words_file: PathBuf,
    /// Set from the tray menu: while true, the key does nothing.
    pub paused: Arc<AtomicBool>,
    /// Set by the pill's ×; cleared when you next press the key.
    pub cancelled: Arc<AtomicBool>,
    pub notify: Notify,
}

impl Control {
    /// Runs until the hotkey listener stops. One turn per key event.
    pub fn run(self) {
        let mut recorder = open_microphone(&self.notify);
        let mut pressed_at = Instant::now();
        let mut recording_now = false;
        let mut last_preview = Instant::now();
        loop {
            // While recording, wake every 50 ms to send your voice level to the pill.
            let event = if recording_now {
                match self.keys.recv_timeout(Duration::from_millis(50)) {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout) => {
                        if self.cancelled.load(Ordering::Relaxed) {
                            // The × while speaking: stop and throw the recording away.
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = false;
                            println!("  cancelled");
                            (self.notify)(AppEvent::Status(Status::Idle));
                            continue;
                        }
                        if let Some(rec) = &recorder {
                            (self.notify)(AppEvent::Level(rec.level()));
                            // About once a second, ask for a preview of the last few seconds.
                            if last_preview.elapsed() >= PREVIEW_EVERY {
                                last_preview = Instant::now();
                                let _ = self.jobs.send(Job {
                                    recording: rec.snapshot(PREVIEW_SECS),
                                    released_at: Instant::now(),
                                    app_name: None,
                                    words: Default::default(),
                                    preview: true,
                                });
                            }
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match self.keys.recv() {
                    Ok(event) => event,
                    Err(_) => return,
                }
            };
            match event {
                KeyEvent::Down => {
                    if self.paused.load(Ordering::Relaxed) {
                        continue;
                    }
                    pressed_at = Instant::now();
                    self.cancelled.store(false, Ordering::Relaxed);
                    if recorder.as_ref().is_some_and(Recorder::failed) {
                        println!("The microphone was disconnected. Reopening it...");
                        recorder = None;
                    }
                    if recorder.is_none() {
                        recorder = open_microphone(&self.notify);
                    }
                    if let Some(rec) = recorder.as_mut() {
                        rec.start();
                        recording_now = true;
                        last_preview = Instant::now();
                        (self.notify)(AppEvent::Status(Status::Listening));
                        println!("Listening...");
                    }
                }
                KeyEvent::Up => {
                    // A key-up without a matching key-down (pressed while paused) is ignored.
                    if !std::mem::take(&mut recording_now) {
                        continue;
                    }
                    let Some(rec) = recorder.as_mut() else { continue };
                    let recording = rec.stop();
                    if needs_reopen(&recording, pressed_at.elapsed(), rec.failed()) {
                        // Nothing usable arrived: muted, unplugged, or a dead stream. Say which, and reopen.
                        drop(recorder.take()); // close the old stream before opening a new one
                        explain_silence(&self.notify);
                        recorder = open_microphone(&self.notify);
                        (self.notify)(AppEvent::Status(Status::Idle));
                        continue;
                    }
                    (self.notify)(AppEvent::Status(Status::Working));
                    let job = Job {
                        recording,
                        released_at: Instant::now(),
                        app_name: foreground_app(),
                        // The word list is parked (it slowed Parakeet and wasn't reliable yet;
                        // see docs/learn/13-word-list.md), so no words are passed on for now.
                        preview: false,
                        words: if WORD_LIST_ON { crate::words::load(&self.words_file) } else { Default::default() },
                    };
                    if self.jobs.send(job).is_err() {
                        return; // the worker has stopped: mello is closing
                    }
                }
            }
        }
    }
}

/// Opens the default microphone, warning if Windows has it muted.
fn open_microphone(notify: &Notify) -> Option<Recorder> {
    match Recorder::open_default() {
        Ok(rec) => {
            if matches!(default_mic_muted(), Ok(true)) {
                tell(notify, "Your microphone is muted in Windows. Unmute it, or mello will hear nothing.");
            }
            Some(rec)
        }
        Err(e) => {
            tell(notify, &format!("Microphone problem: {e:#}. I'll try again when you press Right Ctrl."));
            None
        }
    }
}

fn explain_silence(notify: &Notify) {
    match default_mic_muted() {
        Ok(true) => tell(notify, "Heard nothing: your microphone is muted in Windows. Unmute it and try again."),
        _ => tell(notify, "Heard nothing at all: the microphone stopped sending sound. Reopening it..."),
    }
}

/// Prints a message and shows it in the app.
fn tell(notify: &Notify, message: &str) {
    println!("  {message}");
    notify(AppEvent::Problem(message.to_string()));
}
