//! The control thread: turns Right Ctrl presses into recordings.
//!
//! Key down → start the microphone. Key up → stop it and hand the recording to the worker.
//! It used to be mello's main loop; it moved to its own thread so the main thread is free
//! for the windows and the tray (see `docs/learn/14-the-app.md`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::app::sound::{self, Cue};
use crate::app::{AppEvent, Notify, Status};
use crate::audio::capture::{Recorder, needs_reopen};
use crate::audio::capture::MicVerdict;
use crate::audio::mute::mic_muted;
use crate::foreground::foreground_app;
use crate::hotkey::KeyEvent;
use crate::audio::pieces;
use crate::audio::prep::to_mono;
use crate::pipeline::{Job, JobKind};

/// The word list is switched off until it is finished (owner's decision, 2026-12-15).
pub const WORD_LIST_ON: bool = false;

/// A press shorter than this, with no other key, is a tap: mello keeps listening hands-free
/// until the next tap. Longer presses are hold-to-talk, as before.
pub const TAP: Duration = Duration::from_millis(400);

/// What a press or release of the talk key means, given how long it was held, whether
/// another key joined it, and whether mello is already listening hands-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// Finish: type what was said.
    Finish,
    /// A quick tap: keep listening until the next tap.
    KeepListening,
    /// A short shortcut such as Right Ctrl+C: drop the recording quietly.
    Shortcut,
}

/// How you use the talk key, picked in Settings > Talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TalkMode {
    /// Hold it while you speak, or tap it, speak, and tap again (the default).
    Either,
    /// Hold it while you speak. A quick tap does nothing useful.
    Hold,
    /// Press once to start and once more to stop, however long you hold it.
    Toggle,
}

impl TalkMode {
    pub fn name(self) -> &'static str {
        match self {
            TalkMode::Either => "either",
            TalkMode::Hold => "hold",
            TalkMode::Toggle => "toggle",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        [TalkMode::Either, TalkMode::Hold, TalkMode::Toggle].into_iter().find(|m| m.name() == name)
    }
}

/// The saved setting for the talk mode.
pub const TALK_MODE_SETTING: &str = "talk_mode";
static TALK_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn talk_mode() -> TalkMode {
    match TALK_MODE.load(Ordering::Relaxed) {
        1 => TalkMode::Hold,
        2 => TalkMode::Toggle,
        _ => TalkMode::Either,
    }
}

pub fn set_talk_mode(mode: TalkMode) {
    TALK_MODE.store(mode as u8, Ordering::Relaxed);
}

/// What letting go of the talk key does.
pub fn on_release(held: Duration, chord: bool, mode: TalkMode) -> Release {
    match (mode, held < TAP, chord) {
        // Ctrl+C and friends are never a dictation when quick; in Toggle mode never at all.
        (TalkMode::Toggle, _, true) | (_, true, true) => Release::Shortcut,
        (TalkMode::Toggle, _, false) => Release::KeepListening,
        (TalkMode::Either, true, false) => Release::KeepListening,
        // Hold mode: a tap finishes at once (mello then says to hold it while speaking).
        (TalkMode::Hold, true, false) => Release::Finish,
        (_, false, _) => Release::Finish,
    }
}

/// How often the pill's preview is refreshed while you speak.
const PREVIEW_EVERY: Duration = Duration::from_millis(600);
/// Once this much speech is waiting, look for a pause to cut a finished piece off at
/// (see `audio::pieces`). Pieces are transcribed while you speak, so letting go leaves only
/// the last few seconds to do: a 45-second dictation took 5.4 s to finish without them.
pub const PIECE_AFTER_SECS: f32 = 5.0;
/// A preview transcribes everything that isn't in a piece yet. So that stays quick (a
/// preview still running when you let go delays your text), a piece is cut, at a pause or
/// else between two words, before more than about this much (plus a second) is waiting.
/// Previews once covered only the last 4 s, which started mid-word and left out what came
/// before, so the pill showed words you never said.
pub const PREVIEW_MAX_SECS: f32 = 4.0;
/// Show your words in the pill while you speak (a switch in Settings, on unless you turn it
/// off). Off, the pill is just the drop: it listens, then says Done, and the model isn't run
/// on what you're saying until a pause, leaving the processor to the microphone.
static LIVE_WORDS: AtomicBool = AtomicBool::new(true);
/// The settings key remembering the switch.
pub const LIVE_WORDS_SETTING: &str = "pill_words";

pub fn live_words() -> bool {
    LIVE_WORDS.load(Ordering::Relaxed)
}

pub fn set_live_words(on: bool) {
    LIVE_WORDS.store(on, Ordering::Relaxed);
}

/// The microphone you picked (by name); `None` is Windows' default.
static MIC_CHOICE: Mutex<Option<String>> = Mutex::new(None);
/// Set when you pick another microphone: it is opened at your next press.
static MIC_CHANGED: AtomicBool = AtomicBool::new(false);
/// The saved setting for the microphone choice.
pub const MIC_SETTING: &str = "microphone";

pub fn mic_choice() -> Option<String> {
    MIC_CHOICE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_mic_choice(name: Option<String>) {
    *MIC_CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = name;
    MIC_CHANGED.store(true, Ordering::Relaxed);
}

/// Saved once the quiet-microphone tip has been given, so it is never given twice.
pub const QUIET_TIP_SETTING: &str = "quiet_tip_given";
static QUIET_TIP_GIVEN: AtomicBool = AtomicBool::new(false);

pub fn set_quiet_tip_given(given: bool) {
    QUIET_TIP_GIVEN.store(given, Ordering::Relaxed);
}

/// Counts quiet dictations in a row. After `QUIET_IN_A_ROW` of them mello gives one tip,
/// once ever. A loud enough dictation starts the count again; very short ones ("ok",
/// "yes") say little about the microphone and are skipped.
#[derive(Default)]
pub struct QuietCount {
    in_a_row: u32,
}

pub const QUIET_IN_A_ROW: u32 = 5;

impl QuietCount {
    /// Whether to give the tip now.
    pub fn heard(&mut self, verdict: MicVerdict, seconds: f32, already_given: bool) -> bool {
        if seconds < 1.0 {
            return false;
        }
        if matches!(verdict, MicVerdict::Quiet | MicVerdict::VeryQuiet) {
            self.in_a_row += 1;
        } else {
            self.in_a_row = 0;
        }
        !already_given && self.in_a_row >= QUIET_IN_A_ROW
    }
}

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
        // When the recording started, and Windows' lost-sound count then: after each dictation
        // mello says if part of what you said never arrived.
        let mut started_at = Instant::now();
        let mut glitches_at_start = 0u32;
        let mut quiet = QuietCount::default();
        let mut recording_now = false;
        // Hands-free: a tap started it, and the next press finishes it.
        let mut hands_free = false;
        // Another key joined this press (a shortcut, not a dictation).
        let mut chord = false;
        // The release after a finishing tap does nothing.
        let mut skip_next_up = false;
        let mut last_preview = Instant::now();
        // The dictation's number, and how much of it has gone off in finished pieces.
        let mut session = 0u64;
        let mut done_upto = 0usize;
        // Where the pill's glimpses reach (never before `done_upto`).
        let mut glimpsed_upto = 0usize;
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
                            hands_free = false;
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
                                let after = (PIECE_AFTER_SECS * per_sec as f32) as usize;
                                // A piece (typed): only at a real pause.
                                if len - done_upto >= after {
                                    let waiting = rec.copy_range(done_upto, len);
                                    let mono = to_mono(&waiting.samples, waiting.channels);
                                    if let Some(cut) = pieces::find_cut(&mono, waiting.sample_rate) {
                                        let end = done_upto + cut * waiting.channels as usize;
                                        self.send(rec.copy_range(done_upto, end), JobKind::Piece, session);
                                        done_upto = end;
                                        glimpsed_upto = end;
                                    }
                                }
                                if !live_words() {
                                    continue;
                                }
                                // A glimpse (pill only): between words, so the preview stays short.
                                glimpsed_upto = glimpsed_upto.max(done_upto);
                                if len - glimpsed_upto >= after {
                                    let waiting = rec.copy_range(glimpsed_upto, len);
                                    let mono = to_mono(&waiting.samples, waiting.channels);
                                    if let Some(cut) = pieces::find_cut_within(&mono, waiting.sample_rate, PREVIEW_MAX_SECS) {
                                        let end = glimpsed_upto + cut * waiting.channels as usize;
                                        self.send(rec.copy_range(glimpsed_upto, end), JobKind::Glimpse, session);
                                        glimpsed_upto = end;
                                    }
                                }
                                if !crate::pipeline::guessing() {
                                    self.send(rec.copy_range(glimpsed_upto, len), JobKind::Preview, session);
                                }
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
            // Whether this event finishes the dictation (shared by a release and a finishing tap).
            let mut finish = false;
            match event {
                KeyEvent::Chord => chord = true,
                KeyEvent::Escape => {
                    // Escape cancels like the pill's ×, but only while there is something to
                    // cancel; otherwise it is just your app's Escape.
                    if recording_now || self.finishing.load(Ordering::Relaxed) {
                        (self.notify)(AppEvent::Cancel);
                    }
                }
                KeyEvent::Down if hands_free && recording_now => {
                    // The tap that ends a hands-free dictation.
                    hands_free = false;
                    skip_next_up = true;
                    finish = true;
                }
                KeyEvent::Down => {
                    if self.paused.load(Ordering::Relaxed) {
                        continue;
                    }
                    hands_free = false;
                    chord = false;
                    skip_next_up = false;
                    pressed_at = Instant::now();
                    self.cancelled.store(false, Ordering::Relaxed);
                    if MIC_CHANGED.swap(false, Ordering::Relaxed) {
                        recorder = None; // you picked another microphone
                    }
                    if recorder.as_ref().is_some_and(Recorder::failed) {
                        println!("The microphone was disconnected. Reopening it...");
                        recorder = None;
                    }
                    if recorder.is_none() {
                        recorder = open_microphone(&self.notify);
                    }
                    if let Some(rec) = recorder.as_mut() {
                        rec.start();
                        started_at = Instant::now();
                        glitches_at_start = crate::audio::capture::glitches();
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
                        glimpsed_upto = done_upto;
                        last_preview = Instant::now();
                        (self.notify)(AppEvent::Status(Status::Listening));
                        println!("Listening...");
                    }
                }
                KeyEvent::Up => {
                    if std::mem::take(&mut skip_next_up) || !recording_now {
                        // After a finishing tap, or without a matching key-down (pressed
                        // while paused): nothing to do.
                        continue;
                    }
                    match on_release(pressed_at.elapsed(), chord, talk_mode()) {
                        Release::Finish => finish = true,
                        Release::KeepListening => {
                            hands_free = true;
                            println!("  hands-free: tap {} again to finish, Esc to cancel", crate::hotkey::key_name(crate::hotkey::talk_key()));
                        }
                        Release::Shortcut => {
                            // Right Ctrl+C and friends: not a dictation. Drop it quietly.
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = false;
                            (self.notify)(AppEvent::Status(Status::Idle));
                        }
                    }
                }
            }
            if finish {
                {
                    recording_now = false;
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
                    let loudest = crate::audio::capture::peak(&recording.samples);
                    let verdict = MicVerdict::of(loudest);
                    (self.notify)(AppEvent::Heard { peak: loudest, verdict });
                    if quiet.heard(verdict, spoken_secs, QUIET_TIP_GIVEN.load(Ordering::Relaxed)) {
                        QUIET_TIP_GIVEN.store(true, Ordering::Relaxed);
                        (self.notify)(AppEvent::QuietTip);
                    }
                    report_lost_sound(spoken_secs, started_at.elapsed().as_secs_f32(), crate::audio::capture::glitches() - glitches_at_start);
                    keep_for_checking(&recording);
                    // Held in memory until it is typed; only then saved with its text (block 20).
                    crate::history::hold_audio(session, &recording);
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


/// Developer switch, off unless the MELLO_KEEP_LAST environment variable is set: saves your
/// last dictation as debug\last.wav (overwritten each time, never sent anywhere), so a bad
/// result can be replayed with examples/preview_check. (History keeps your last seven: block 20.)
/// Prints how much of the dictation arrived, when Windows reported lost sound during it.
fn report_lost_sound(got_secs: f32, held_secs: f32, glitches: u32) {
    if glitches > 0 && held_secs > 0.0 {
        println!("  microphone: {:.1}% of the sound arrived ({glitches} warnings while recording)", (got_secs / held_secs * 100.0).min(100.0));
    }
}

fn keep_for_checking(rec: &crate::audio::capture::Recording) {
    if std::env::var_os("MELLO_KEEP_LAST").is_none() {
        return;
    }
    let dir = crate::paths::data_dir().join("debug");
    let spec = hound::WavSpec {
        channels: rec.channels,
        sample_rate: rec.sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let saved = std::fs::create_dir_all(&dir).map_err(anyhow::Error::from).and_then(|_| {
        let mut w = hound::WavWriter::create(dir.join("last.wav"), spec)?;
        rec.samples.iter().try_for_each(|&s| w.write_sample(s))?;
        w.finalize()?;
        Ok(())
    });
    match saved {
        Ok(()) => println!("  kept for checking: {}", dir.join("last.wav").display()),
        Err(e) => println!("  couldn't keep the recording: {e:#}"),
    }
}

#[cfg(test)]
mod tap_tests {
    use super::*;

    #[test]
    fn the_quiet_tip_comes_after_five_quiet_dictations_in_a_row() {
        let mut q = QuietCount::default();
        for _ in 0..4 {
            assert!(!q.heard(MicVerdict::Quiet, 3.0, false));
        }
        assert!(q.heard(MicVerdict::VeryQuiet, 3.0, false), "the fifth");
        assert!(!QuietCount { in_a_row: 9 }.heard(MicVerdict::Quiet, 3.0, true), "never twice");
    }

    #[test]
    fn a_good_dictation_starts_the_count_again_and_short_ones_dont_count() {
        let mut q = QuietCount::default();
        for _ in 0..4 {
            q.heard(MicVerdict::Quiet, 3.0, false);
        }
        assert!(!q.heard(MicVerdict::Quiet, 0.5, false), "a short 'ok' says little");
        assert!(!q.heard(MicVerdict::Good, 3.0, false));
        for _ in 0..4 {
            assert!(!q.heard(MicVerdict::Quiet, 3.0, false));
        }
    }

    const EITHER: TalkMode = TalkMode::Either;

    #[test]
    fn a_quick_tap_keeps_listening() {
        assert_eq!(on_release(Duration::from_millis(150), false, EITHER), Release::KeepListening);
    }

    #[test]
    fn holding_finishes_as_before() {
        assert_eq!(on_release(Duration::from_millis(2500), false, EITHER), Release::Finish);
        assert_eq!(on_release(TAP, false, EITHER), Release::Finish);
        assert_eq!(on_release(Duration::from_secs(3), true, EITHER), Release::Finish, "a long hold is speech even if a key joined");
    }

    #[test]
    fn a_quick_shortcut_is_not_a_dictation() {
        assert_eq!(on_release(Duration::from_millis(200), true, EITHER), Release::Shortcut);
    }

    #[test]
    fn hold_only_finishes_on_every_release() {
        assert_eq!(on_release(Duration::from_millis(150), false, TalkMode::Hold), Release::Finish);
        assert_eq!(on_release(Duration::from_secs(4), false, TalkMode::Hold), Release::Finish);
        assert_eq!(on_release(Duration::from_millis(150), true, TalkMode::Hold), Release::Shortcut);
    }

    #[test]
    fn press_to_start_keeps_listening_after_any_release() {
        assert_eq!(on_release(Duration::from_millis(150), false, TalkMode::Toggle), Release::KeepListening);
        assert_eq!(on_release(Duration::from_secs(4), false, TalkMode::Toggle), Release::KeepListening, "even a long press");
        assert_eq!(on_release(Duration::from_secs(4), true, TalkMode::Toggle), Release::Shortcut, "Ctrl+C is a shortcut");
    }

    #[test]
    fn talk_modes_have_stable_names() {
        for m in [TalkMode::Either, TalkMode::Hold, TalkMode::Toggle] {
            assert_eq!(TalkMode::parse(m.name()), Some(m));
        }
        assert_eq!(TalkMode::parse("sideways"), None);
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
    let choice = mic_choice();
    let opened = match &choice {
        Some(name) => Recorder::open_named(name).or_else(|e| {
            // Unplugged headset: use Windows' default until it is back.
            println!("  {e:#}; using Windows' default microphone");
            Recorder::open_default()
        }),
        None => Recorder::open_default(),
    };
    match opened {
        Ok(rec) => {
            if matches!(mic_muted(choice.as_deref()), Ok(true)) {
                tell(notify, "Your microphone is muted in Windows. Unmute it, or Quiet Type will hear nothing.");
            }
            Some(rec)
        }
        Err(e) => {
            tell(notify, &format!("Microphone problem: {e:#}. I'll try again when you press {}.", crate::hotkey::key_name(crate::hotkey::talk_key())));
            None
        }
    }
}

fn explain_silence(notify: &Notify) {
    match mic_muted(mic_choice().as_deref()) {
        Ok(true) => tell(notify, "Heard nothing: your microphone is muted in Windows. Unmute it and try again."),
        _ => tell(notify, "Heard nothing at all: the microphone stopped sending sound. Reopening it..."),
    }
}

/// Prints a message and shows it in the app.
fn tell(notify: &Notify, message: &str) {
    println!("  {message}");
    notify(AppEvent::Problem(message.to_string()));
}
