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

use crate::app::sound::{self, Cue};
use crate::app::{AppEvent, Notify, Status};
use crate::audio::capture::{Recorder, needs_reopen};
use crate::audio::mute::default_mic_muted;
use crate::foreground::foreground_app;
use crate::hotkey::KeyEvent;
use crate::audio::pieces;
use crate::audio::prep::to_mono;
use crate::pipeline::{Job, JobKind};

/// The word list is switched off until it is finished (owner's decision, 2026-12-15).
pub const WORD_LIST_ON: bool = false;

/// How often the pill's preview is refreshed while you speak.
const PREVIEW_EVERY: Duration = Duration::from_millis(1000);
/// Once this much speech is waiting, look for a pause to cut a finished piece off at
/// (see `audio::pieces`). Pieces are transcribed while you speak, so letting go leaves only
/// the last few seconds to do: a 45-second dictation took 5.4 s to finish without them.
const PIECE_AFTER_SECS: f32 = 5.0;
/// A preview transcribes what isn't in a piece yet, but at most this much of its end, so a
/// preview stays quick (a preview still running when you let go delays your text).
const PREVIEW_MAX_SECS: f32 = 4.0;

/// What the control thread needs.
pub struct Control {
    pub keys: Receiver<KeyEvent>,
    pub jobs: Sender<Job>,
    pub words_file: PathBuf,
    /// Set from the tray menu: while true, the key does nothing.
    pub paused: Arc<AtomicBool>,
    /// Set by the pill's × (or Escape); cleared when you next press the key.
    pub cancelled: Arc<AtomicBool>,
    /// True from letting go of the key until the text is typed (so Escape knows it matters).
    pub finishing: Arc<AtomicBool>,
    pub notify: Notify,
}

impl Control {
    /// Runs until the hotkey listener stops. One turn per key event.
    pub fn run(self) {
        let mut recorder = open_microphone(&self.notify);
        let mut pressed_at = Instant::now();
        let mut recording_now = false;
        let mut last_preview = Instant::now();
        // The dictation's number, and how much of it has gone off in finished pieces.
        let mut session = 0u64;
        let mut done_upto = 0usize;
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
                            // About once a second: cut off a finished piece if you've paused,
                            // then ask for a preview of what's not in a piece yet.
                            if last_preview.elapsed() >= PREVIEW_EVERY {
                                last_preview = Instant::now();
                                let per_sec = rec.sample_rate() as usize * rec.channels() as usize;
                                let len = rec.len();
                                if len - done_upto >= (PIECE_AFTER_SECS * per_sec as f32) as usize {
                                    let waiting = rec.copy_range(done_upto, len);
                                    let mono = to_mono(&waiting.samples, waiting.channels);
                                    if let Some(cut) = pieces::find_cut(&mono, waiting.sample_rate) {
                                        let end = done_upto + cut * waiting.channels as usize;
                                        self.send(rec.copy_range(done_upto, end), JobKind::Piece, session);
                                        done_upto = end;
                                    }
                                }
                                let from = done_upto.max(len.saturating_sub((PREVIEW_MAX_SECS * per_sec as f32) as usize));
                                self.send(rec.copy_range(from, len), JobKind::Preview, session);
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
                KeyEvent::Escape => {
                    // Escape cancels like the pill's ×, but only while there is something to
                    // cancel; otherwise it is just your app's Escape.
                    if recording_now || self.finishing.load(Ordering::Relaxed) {
                        (self.notify)(AppEvent::Cancel);
                    }
                }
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
                        session += 1;
                        sound::play(Cue::Start);
                        // Skip the start sound, so the microphone never hears it.
                        done_upto = if sound::is_on() {
                            let ch = rec.channels() as usize;
                            (sound::START_SOUND_SECS * rec.sample_rate() as f32) as usize * ch
                        } else {
                            0
                        };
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
                    sound::play(Cue::Stop);
                    if needs_reopen(&recording, pressed_at.elapsed(), rec.failed()) {
                        // Nothing usable arrived: muted, unplugged, or a dead stream. Say which, and reopen.
                        drop(recorder.take()); // close the old stream before opening a new one
                        explain_silence(&self.notify);
                        recorder = open_microphone(&self.notify);
                        (self.notify)(AppEvent::Status(Status::Idle));
                        continue;
                    }
                    (self.notify)(AppEvent::Status(Status::Working));
                    self.finishing.store(true, Ordering::Relaxed);
                    let spoken_secs = recording.seconds();
                    let ch = recording.channels.max(1) as usize;
                    let start = (done_upto / ch * ch).min(recording.samples.len());
                    let job = Job {
                        // Only what isn't in a finished piece yet.
                        recording: crate::audio::capture::Recording {
                            samples: recording.samples[start..].to_vec(),
                            ..recording
                        },
                        released_at: Instant::now(),
                        app_name: foreground_app(),
                        // The word list is parked (it slowed Parakeet and wasn't reliable yet;
                        // see docs/learn/13-word-list.md), so no words are passed on for now.
                        words: if WORD_LIST_ON { crate::words::load(&self.words_file) } else { Default::default() },
                        kind: JobKind::Final,
                        session,
                        spoken_secs,
                    };
                    if self.jobs.send(job).is_err() {
                        return; // the worker has stopped: mello is closing
                    }
                }
            }
        }
    }
}

impl Control {
    fn send(&self, recording: crate::audio::capture::Recording, kind: JobKind, session: u64) {
        let _ = self.jobs.send(Job {
            recording,
            released_at: Instant::now(),
            app_name: None,
            words: Default::default(),
            kind,
            session,
            spoken_secs: 0.0,
        });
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
