//! The control thread: turns Right Ctrl presses into recordings.
//!
//! Key down → start the microphone. Key up → stop it and hand the recording to the worker.
//! It used to be mello's main loop; it moved to its own thread so the main thread is free
//! for the windows and the tray (see `docs/learn/14-the-app.md`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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
    /// A tap where the key must be held: say so.
    Tapped,
}

/// You clicked the pill while it listens without the key held: finish, like the second tap.
static FINISH_ASKED: AtomicBool = AtomicBool::new(false);
pub fn finish_now() {
    FINISH_ASKED.store(true, Ordering::Relaxed);
}

/// Whether you're speaking right now. The dictation before may still be finishing: its "Done"
/// (or "I didn't catch any words") must not close the pill you're speaking into.
static SPEAKING: AtomicBool = AtomicBool::new(false);
pub fn is_speaking() -> bool {
    SPEAKING.load(Ordering::SeqCst)
}
fn speaking(on: bool) -> bool {
    SPEAKING.store(on, Ordering::SeqCst);
    on
}

/// Dictations you have let go of whose text isn't there yet. Two can be: you may speak again
/// while the first is still being written out.
static FINISHING: AtomicUsize = AtomicUsize::new(0);
pub fn finishing() -> bool {
    FINISHING.load(Ordering::SeqCst) > 0
}

/// The worker has the text of a dictation (or knows there is none). Keep the answer until it is
/// typed and saved: until then an update must not close Quiet Type.
pub fn finished() -> Settling {
    SETTLING.store(true, Ordering::SeqCst);
    let _ = FINISHING.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
    Settling
}
static SETTLING: AtomicBool = AtomicBool::new(false);
pub struct Settling;
impl Drop for Settling {
    fn drop(&mut self) {
        SETTLING.store(false, Ordering::SeqCst);
    }
}

/// True while the control thread is acting on a key: between "you let go" and "it is with the
/// worker" a dictation is in nobody else's count.
static HANDLING: AtomicBool = AtomicBool::new(false);
/// While true, the talk key starts nothing: an update is about to close Quiet Type.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// Before an update closes Quiet Type: true if nothing you said is still on its way, and from
/// then on nothing new starts. False if you must be waited for; the key then works as always.
pub fn close_for_update() -> bool {
    // First shut, then look: a press that slips in between sees it shut, or is seen here.
    CLOSING.store(true, Ordering::SeqCst);
    let busy = HANDLING.load(Ordering::SeqCst) || SPEAKING.load(Ordering::SeqCst) || finishing() || SETTLING.load(Ordering::SeqCst);
    if busy {
        CLOSING.store(false, Ordering::SeqCst);
    }
    !busy
}

/// The update didn't happen after all: the talk key works again.
pub fn stay_open() {
    CLOSING.store(false, Ordering::SeqCst);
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

/// A tap that nobody meant would otherwise listen for ever: when the voice model has heard no
/// word in this long, the pill goes away by itself.
const FORGET_AFTER: Duration = Duration::from_secs(15);

/// Your list for one dictation. Your fixes and spellings always count: tidying sees to them
/// itself, and without it they are made here.
fn words_for(file: &std::path::Path, tidying: bool) -> crate::words::WordList {
    if tidying && !WORD_LIST_ON { Default::default() } else { crate::words::load(file) }
}

/// Counts looks that found the held key up; four in a row (0.2 s) mean its release was missed.
fn missed_release(found_up: &mut u32) -> bool {
    *found_up = if crate::hotkey::is_up() { *found_up + 1 } else { 0 };
    *found_up >= 4
}

/// What letting go of the talk key does.
pub fn on_release(held: Duration, chord: bool, mode: TalkMode) -> Release {
    match (mode, held < TAP, chord) {
        // Ctrl+C and friends are never a dictation when quick; in Toggle mode never at all.
        (TalkMode::Toggle, _, true) | (_, true, true) => Release::Shortcut,
        (TalkMode::Toggle, _, false) => Release::KeepListening,
        (TalkMode::Either, true, false) => Release::KeepListening,
        (TalkMode::Hold, true, false) => Release::Tapped,
        (_, false, _) => Release::Finish,
    }
}

/// How often the pill's preview is refreshed while you speak: each one wakes the graphics card,
/// and at 0.6 s it never rested. A little less often when the processor
/// was told to do all the work (`MELLO_DEVICE=cpu`): each one costs it a third of a second.
fn preview_every() -> Duration {
    static EVERY: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| Duration::from_millis(if crate::stt::device_override() == Some(crate::stt::Device::Cpu) { 1200 } else { 1000 }))
}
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

/// Cross out, in the pill, the words Tidy Up left out (a switch in Settings, off until you turn
/// it on). Only while the pill shows your words at all.
static CROSS_OUT: AtomicBool = AtomicBool::new(false);
/// The settings key remembering the switch.
pub const CROSS_OUT_SETTING: &str = "pill_cross_out";

pub fn cross_out() -> bool {
    CROSS_OUT.load(Ordering::Relaxed)
}

pub fn set_cross_out(on: bool) {
    CROSS_OUT.store(on, Ordering::Relaxed);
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
/// The newest dictation you cancelled. Tidying takes seconds: if you cancel and speak again at
/// once, the cancelled one must still never be typed.
static DROPPED: AtomicU64 = AtomicU64::new(0);

pub fn was_dropped(session: u64) -> bool {
    session != 0 && session <= DROPPED.load(Ordering::Relaxed)
}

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
    pub notify: Notify,
}

impl Control {
    /// Runs until the hotkey listener stops. One turn per key event.
    pub fn run(self) {
        let mut recorder = open_microphone(&self.notify);
        let mut mic_tries = 0; // left, to open one that stopped
        let mut told_other_mic = false;
        let (mut looks, mut returns) = (0u32, 0u32); // for the chosen microphone to come back
        let mut pressed_at = Instant::now();
        // When the recording started, and Windows' lost-sound count then: after each dictation
        // mello says if part of what you said never arrived.
        let mut started_at = Instant::now();
        let mut glitches_at_start = 0u32;
        let mut quiet = QuietCount::default();
        let mut recording_now = false;
        // The key this recording was started with: only that one can end it.
        let mut started_with = 0;
        // Hands-free: a tap started it, and the next press finishes it.
        let mut hands_free = false;
        // The microphone went away in the middle of one.
        let mut lost_mic = false;
        // Another key joined this press (a shortcut, not a dictation).
        let mut chord = false;
        // The release after a finishing tap does nothing.
        let mut skip_next_up = false;
        let mut last_preview = Instant::now();
        // Looks in a row that found the held key up (its release never came).
        let mut found_up = 0;
        // The dictation's number, and how much of it has gone off in finished pieces.
        let mut session = 0u64;
        let mut done_upto = 0usize;
        // Where the pill's glimpses reach (never before `done_upto`).
        let mut glimpsed_upto = 0usize;
        loop {
            HANDLING.store(false, Ordering::SeqCst);
            // While recording, wake every 50 ms to send your voice level to the pill.
            let event = if recording_now {
                match self.keys.recv_timeout(Duration::from_millis(50)) {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout)
                        if hands_free && !self.cancelled.load(Ordering::Relaxed) && FINISH_ASKED.swap(false, Ordering::Relaxed) =>
                    {
                        KeyEvent::Down
                    }
                    Err(RecvTimeoutError::Timeout)
                        if hands_free && !self.cancelled.load(Ordering::Relaxed) && !self.called_off(started_with)
                            && recorder.as_ref().is_some_and(Recorder::unplugged) =>
                    {
                        // Unplugged while you talk hands-free: write out what was heard, instead of
                        // going on listening to nothing.
                        println!("  the microphone stopped: finishing with what it heard");
                        lost_mic = true;
                        KeyEvent::Down
                    }
                    Err(RecvTimeoutError::Timeout)
                        if !hands_free && !self.cancelled.load(Ordering::Relaxed) && missed_release(&mut found_up) =>
                    {
                        println!("  the key is up, though its release never came");
                        crate::hotkey::release_unseen();
                        KeyEvent::Up
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        // The × while speaking, or you paused or changed the key: stop and
                        // throw the recording away.
                        if self.cancelled.load(Ordering::Relaxed) || self.called_off(started_with) {
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = speaking(false);
                            hands_free = false;
                            println!("  cancelled");
                            (self.notify)(AppEvent::Status(self.at_rest()));
                            continue;
                        }
                        if hands_free && started_at.elapsed() >= FORGET_AFTER && crate::pipeline::no_words_so_far(session) {
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = speaking(false);
                            hands_free = false;
                            println!("  nobody spoke after the tap: stopped listening");
                            (self.notify)(AppEvent::Status(Status::Idle));
                            continue;
                        }
                        if let Some(rec) = &recorder {
                            (self.notify)(AppEvent::Level(rec.level()));
                            // About once a second: cut off a finished piece if you've paused,
                            // then ask for a preview of what's not in a piece yet.
                            if last_preview.elapsed() >= preview_every() {
                                last_preview = Instant::now();
                                let per_sec = rec.sample_rate() as usize * rec.channels() as usize;
                                let len = rec.len();
                                let after = (PIECE_AFTER_SECS * per_sec as f32) as usize;
                                // A piece (typed): only at a real pause.
                                if len.saturating_sub(done_upto) >= after {
                                    let waiting = rec.copy_range(done_upto, len);
                                    let mono = to_mono(&waiting.samples, waiting.channels);
                                    if let Some(cut) = pieces::find_cut(&mono, waiting.sample_rate) {
                                        let end = done_upto + cut * waiting.channels as usize;
                                        self.send(rec.copy_range(done_upto, end), JobKind::Piece, session);
                                        done_upto = end;
                                        glimpsed_upto = end;
                                    }
                                }
                                // Without live words the model still listens after a tap, until it
                                // hears a word: else a tap nobody meant would listen for ever.
                                if !live_words() && !(hands_free && crate::pipeline::nothing_heard_yet(session)) {
                                    continue;
                                }
                                // A glimpse (pill only): between words, so the preview stays short.
                                glimpsed_upto = glimpsed_upto.max(done_upto);
                                if len.saturating_sub(glimpsed_upto) >= after {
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
                match self.keys.recv_timeout(LOOK_AT_MIC) {
                    Ok(event) => event,
                    // Nothing to do: is the microphone still there? After a sleep it is opened
                    // afresh now, before you speak, not after your words were lost.
                    Err(RecvTimeoutError::Timeout) => {
                        if recorder.as_ref().is_some_and(Recorder::failed) {
                            println!("The microphone stopped (sleep, or unplugged). Opening it again...");
                            recorder = None; // close the old stream first
                            mic_tries = 10;
                        }
                        if recorder.is_none() && mic_tries > 0 {
                            mic_tries -= 1; // just after waking it can take a few seconds to be there
                            recorder = open_quietly().inspect_err(|e| println!("  not yet: {e:#}")).ok();
                        }
                        // The microphone you chose was unplugged and is back: use it again, between
                        // dictations only. One that is listed but won't open gets three tries.
                        looks += 1;
                        if !using_another_mic() {
                            (told_other_mic, returns) = (false, 0);
                        } else if recorder.is_some() && looks % 4 == 0 && returns < 3 && chosen_is_back() {
                            returns += 1;
                            drop(recorder.take()); // close the old one first
                            recorder = open_quietly().ok();
                        }
                        if recorder.as_ref().is_some_and(Recorder::default_moved) {
                            drop(recorder.take());
                            recorder = open_quietly().ok();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            HANDLING.store(true, Ordering::SeqCst);
            if recording_now && self.called_off(started_with) {
                // Paused, or another talk key, a moment before this key: it finishes nothing.
                if let Some(rec) = recorder.as_mut() {
                    drop(rec.stop());
                }
                recording_now = speaking(false);
                hands_free = false;
                println!("  cancelled");
                (self.notify)(AppEvent::Status(self.at_rest()));
                continue;
            }
            // Whether this event finishes the dictation (shared by a release and a finishing tap).
            let mut finish = false;
            let lost_mic = std::mem::take(&mut lost_mic);
            match event {
                KeyEvent::Chord if recording_now && !hands_free && pressed_at.elapsed() < TAP => {
                    // Right Ctrl+C and friends: the pill goes at once, not when you let go.
                    if let Some(rec) = recorder.as_mut() {
                        drop(rec.stop());
                    }
                    recording_now = speaking(false);
                    (self.notify)(AppEvent::Status(Status::Idle));
                }
                KeyEvent::Chord => chord = true,
                KeyEvent::Escape => {
                    // Escape cancels like the pill's ×, but only while there is something to
                    // cancel; otherwise it is just your app's Escape.
                    if recording_now || finishing() {
                        (self.notify)(AppEvent::Cancel);
                    }
                }
                KeyEvent::Down if hands_free && recording_now => {
                    // The tap that ends a hands-free dictation.
                    hands_free = false;
                    skip_next_up = !lost_mic; // nobody pressed the key then
                    finish = true;
                }
                KeyEvent::Down => {
                    if self.paused.load(Ordering::Relaxed) || CLOSING.load(Ordering::SeqCst) {
                        continue;
                    }
                    hands_free = false;
                    chord = false;
                    skip_next_up = false;
                    take_note();
                    found_up = 0;
                    pressed_at = Instant::now();
                    started_with = crate::hotkey::talk_key();
                    if self.cancelled.swap(false, Ordering::Relaxed) {
                        DROPPED.store(session, Ordering::Relaxed);
                    }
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
                        recording_now = speaking(true);
                        session += 1;
                        crate::llama::wake(); // the voice may be resting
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
                        crate::meant::wake(&self.words_file, foreground_app());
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
                            FINISH_ASKED.store(false, Ordering::Relaxed);
                            (self.notify)(AppEvent::HandsFree);
                            println!("  hands-free: tap {} again to finish, Esc to cancel", crate::hotkey::key_name(crate::hotkey::talk_key()));
                        }
                        Release::Tapped => {
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = speaking(false);
                            tell(&self.notify, "Keep holding the key while you speak, then let go.");
                            (self.notify)(AppEvent::Status(Status::Idle));
                        }
                        Release::Shortcut => {
                            // Right Ctrl+C and friends: not a dictation. Drop it quietly.
                            if let Some(rec) = recorder.as_mut() {
                                drop(rec.stop());
                            }
                            recording_now = speaking(false);
                            (self.notify)(AppEvent::Status(Status::Idle));
                        }
                    }
                }
            }
            if finish {
                {
                    recording_now = speaking(false);
                    let Some(rec) = recorder.as_mut() else { continue };
                    let recording = rec.stop();
                    sound::play(Cue::Stop);
                    if needs_reopen(&recording, pressed_at.elapsed()) {
                        // Nothing usable arrived: muted, unplugged, or a dead stream. Say which, and reopen.
                        drop(recorder.take()); // close the old stream before opening a new one
                        explain_silence(&self.notify);
                        recorder = open_microphone(&self.notify);
                        (self.notify)(AppEvent::Status(Status::Idle));
                        continue;
                    }
                    FINISHING.fetch_add(1, Ordering::SeqCst); // before anyone hears of it
                    (self.notify)(AppEvent::Status(Status::Working));
                    let spoken_secs = recording.seconds();
                    if lost_mic || spoken_secs + LOST_SECS < started_at.elapsed().as_secs_f32() {
                        leave_note(PART_MISSED);
                    } else if using_another_mic() && !told_other_mic {
                        told_other_mic = true;
                        leave_note("Your chosen microphone isn't connected, so the default one was used.");
                    }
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
                    let recording = crate::history::hold_audio(session, recording, done_upto);
                    let meant = crate::meant::ask(&self.words_file);
                    let job = Job {
                        recording,
                        released_at: Instant::now(),
                        app_name: foreground_app(),
                        // The word list is parked (it slowed Parakeet and wasn't reliable yet;
                        // see docs/learn/13-word-list.md), so the voice never sees the list.
                        words: words_for(&self.words_file, meant.is_some()),
                        kind: JobKind::Final,
                        session,
                        spoken_secs,
                        meant,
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
        assert_eq!(on_release(Duration::from_millis(150), false, TalkMode::Hold), Release::Tapped);
        assert_eq!(on_release(Duration::from_secs(4), false, TalkMode::Hold), Release::Finish);
        assert_eq!(on_release(Duration::from_millis(150), true, TalkMode::Hold), Release::Shortcut);
    }

    #[test]
    fn press_to_start_keeps_listening_after_any_release() {
        assert_eq!(on_release(Duration::from_millis(150), false, TalkMode::Toggle), Release::KeepListening);
        assert_eq!(on_release(Duration::from_secs(4), false, TalkMode::Toggle), Release::KeepListening, "even a long press");
        assert_eq!(on_release(Duration::from_secs(4), true, TalkMode::Toggle), Release::Shortcut, "Ctrl+C is a shortcut");
    }

    /// Holds, taps, cancels and forgets, with the real microphone and a voice that hears no
    /// words. Nothing is typed or kept. Run it alone: --ignored --nocapture --test-threads=1
    #[test]
    #[ignore = "uses the microphone for about 25 seconds"]
    fn every_way_of_pressing_with_the_real_microphone() {
        use crate::pipeline::{Outcome, run_worker};
        struct NoWords;
        impl crate::stt::Transcriber for NoWords {
            fn transcribe(&mut self, _: &[f32]) -> anyhow::Result<String> {
                Ok(String::new())
            }
            fn model_id(&self) -> &str {
                "none"
            }
        }
        let (keys, key_rx) = std::sync::mpsc::channel();
        let (jobs, job_rx) = std::sync::mpsc::channel();
        let (_swap, swaps) = std::sync::mpsc::channel();
        let (seen_tx, seen) = std::sync::mpsc::channel();
        let finals = Arc::new(AtomicU64::new(0));
        let count = finals.clone();
        let _worker = run_worker(job_rx, swaps, Box::new(NoWords), move |o| {
            if !matches!(o, Outcome::Preview(_)) {
                count.fetch_add(1, Ordering::SeqCst);
            }
        });
        let cancelled = Arc::new(AtomicBool::new(false));
        let on_cancel = cancelled.clone();
        let notify: Notify = Arc::new(move |e| {
            let name = match &e {
                AppEvent::Status(s) => format!("{s:?}"),
                AppEvent::HandsFree => "HandsFree".into(),
                AppEvent::Cancel => {
                    on_cancel.store(true, Ordering::Relaxed); // as the app's window does
                    "Cancel".into()
                }
                AppEvent::Problem(p) => format!("Problem: {p}"),
                _ => return,
            };
            let _ = seen_tx.send((name, Instant::now()));
        });
        let control = Control {
            keys: key_rx, jobs, words_file: PathBuf::from("none"), paused: Default::default(),
            cancelled, notify,
        };
        std::thread::spawn(move || control.run());
        std::thread::sleep(Duration::from_millis(1500)); // the microphone opens
        let wait = |want: &str, within: u64| {
            let from = Instant::now();
            loop {
                let left = Duration::from_millis(within).saturating_sub(from.elapsed());
                let (name, at) = seen.recv_timeout(left).unwrap_or_else(|_| panic!("no {want} within {within} ms"));
                if name == want {
                    println!("  {want} after {} ms", at.duration_since(from).as_millis());
                    return;
                }
                println!("  ({name})");
            }
        };
        let press = |e| keys.send(e).unwrap();
        let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
        crate::hotkey::set_talk_key(0x77); // F8: nobody holds it, and it isn't looked at
        set_talk_mode(TalkMode::Either);

        println!("hold and let go");
        press(KeyEvent::Down); wait("Listening", 300); sleep(1200); press(KeyEvent::Up); wait("Working", 300);
        println!("tap, tap");
        press(KeyEvent::Down); wait("Listening", 300); sleep(100); press(KeyEvent::Up); wait("HandsFree", 300);
        sleep(1200); press(KeyEvent::Down); wait("Working", 300); press(KeyEvent::Up);
        println!("a shortcut");
        press(KeyEvent::Down); wait("Listening", 300); sleep(60); press(KeyEvent::Chord); wait("Idle", 100); press(KeyEvent::Up);
        println!("tap, then Escape");
        press(KeyEvent::Down); wait("Listening", 300); press(KeyEvent::Up); wait("HandsFree", 300);
        sleep(300); press(KeyEvent::Escape); wait("Idle", 300);
        sleep(500);
        assert_eq!(finals.load(Ordering::SeqCst), 2, "only the hold and the finished tap are written out");
        println!("a tap by accident");
        press(KeyEvent::Down); wait("Listening", 300); press(KeyEvent::Up); wait("HandsFree", 300);
        wait("Idle", 18_000);
        println!("a release that never comes");
        crate::hotkey::set_talk_key(crate::hotkey::DEFAULT_KEY);
        press(KeyEvent::Down); wait("Listening", 300);
        // Up within the tap time, so it waits hands-free: one more press must end it.
        wait("HandsFree", 1000); press(KeyEvent::Escape); wait("Idle", 300);
        assert_eq!(finals.load(Ordering::SeqCst), 2, "nothing else was written out");
        assert!(!is_speaking());
    }

    /// Set while a test runs the control thread without a real microphone.
    pub static PRETEND_MIC: AtomicBool = AtomicBool::new(false);

    /// The control thread with a pretend microphone, and what it says and sends. The talk key is
    /// F8, which nobody holds. One at a time: the state it uses is the whole program's.
    struct Desk {
        keys: Sender<KeyEvent>,
        jobs: Receiver<Job>,
        seen: Receiver<String>,
        paused: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
        _alone: std::sync::MutexGuard<'static, ()>,
    }

    impl Desk {
        fn new() -> Self {
            static ALONE: Mutex<()> = Mutex::new(());
            let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
            PRETEND_MIC.store(true, Ordering::SeqCst);
            FINISHING.store(0, Ordering::SeqCst);
            stay_open();
            crate::hotkey::set_talk_key(0x77);
            let (keys, key_rx) = std::sync::mpsc::channel();
            let (job_tx, jobs) = std::sync::mpsc::channel();
            let (seen_tx, seen) = std::sync::mpsc::channel();
            let paused = Arc::new(AtomicBool::new(false));
            let control = Control {
                keys: key_rx, jobs: job_tx, words_file: PathBuf::from("none"), paused: paused.clone(), cancelled: Default::default(),
                notify: Arc::new(move |e| {
                    let _ = seen_tx.send(match e {
                        AppEvent::Status(s) => format!("{s:?}"),
                        AppEvent::HandsFree => "HandsFree".into(),
                        AppEvent::Cancel => "Cancel".into(),
                        _ => return,
                    });
                }),
            };
            let thread = Some(std::thread::spawn(move || control.run()));
            Desk { keys, jobs, seen, paused, thread, _alone: alone }
        }
        fn press(&self, e: KeyEvent) {
            self.keys.send(e).unwrap();
        }
        /// The next thing it says.
        fn says(&self, want: &str) {
            assert_eq!(self.seen.recv_timeout(Duration::from_secs(5)).as_deref(), Ok(want));
        }
        fn quiet(&self) {
            assert_eq!(self.seen.recv_timeout(Duration::from_millis(400)), Err(RecvTimeoutError::Timeout));
        }
        fn hold(&self) {
            self.press(KeyEvent::Down);
            self.says("Listening");
            std::thread::sleep(TAP + Duration::from_millis(100));
            self.press(KeyEvent::Up);
            self.says("Working");
        }
        fn written_out(&self) -> usize {
            self.jobs.try_iter().filter(|j| j.kind == JobKind::Final).count()
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            self.keys = std::sync::mpsc::channel().0; // hangs up, which ends the thread
            let _ = self.thread.take().map(|t| t.join());
            speaking(false);
            FINISHING.store(0, Ordering::SeqCst);
            stay_open();
            crate::hotkey::set_talk_key(crate::hotkey::DEFAULT_KEY);
            PRETEND_MIC.store(false, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_microphone_unplugged_hands_free_writes_out_what_it_heard() {
        let d = Desk::new();
        d.press(KeyEvent::Down);
        d.says("Listening");
        d.press(KeyEvent::Up);
        d.says("HandsFree");
        std::thread::sleep(Duration::from_millis(300));
        crate::audio::capture::UNPLUGGED.store(true, Ordering::SeqCst);
        d.says("Working");
        crate::audio::capture::UNPLUGGED.store(false, Ordering::SeqCst);
        d.quiet(); // it says "Working" a moment before the recording is handed on
        assert_eq!(d.written_out(), 1);
        assert_eq!(take_note(), Some(PART_MISSED));
        // The next press is an ordinary one.
        d.hold();
        d.quiet();
        assert_eq!(d.written_out(), 1);
    }

    #[test]
    fn a_microphone_unplugged_while_you_hold_waits_for_you_to_let_go() {
        let d = Desk::new();
        d.press(KeyEvent::Down);
        d.says("Listening");
        std::thread::sleep(Duration::from_millis(600));
        crate::audio::capture::UNPLUGGED.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(d.written_out(), 0, "the key is still down");
        d.press(KeyEvent::Up);
        d.says("Working");
        crate::audio::capture::UNPLUGGED.store(false, Ordering::SeqCst);
        d.quiet();
        assert_eq!(d.written_out(), 1, "what was heard before is typed");
        d.hold();
        d.quiet();
        assert_eq!(d.written_out(), 1, "and the next one works");
    }

    #[test]
    fn a_preview_cannot_take_the_note_about_the_dictation() {
        let _d = Desk::new(); // alone: the note is the whole program's
        take_note();
        let was = was_cut();
        cut_off(); // a preview is cut short, while you let go
        leave_note("the note");
        forget_cut(was);
        assert_eq!(take_note(), Some("the note"));
        cut_off(); // a part that is typed
        assert_eq!(take_note(), Some(PART_MISSED));
        assert_eq!(take_note(), None);
    }

    #[test]
    fn pausing_ends_a_recording_and_throws_it_away() {
        let d = Desk::new();
        for hands_free in [true, false] {
            d.press(KeyEvent::Down);
            d.says("Listening");
            if hands_free {
                d.press(KeyEvent::Up);
                d.says("HandsFree");
            }
            d.paused.store(true, Ordering::Relaxed);
            d.says("Paused");
            assert!(!is_speaking());
            d.press(KeyEvent::Down); // the tap that would have finished it
            d.press(KeyEvent::Up);
            d.quiet();
            assert_eq!(d.written_out(), 0, "hands-free: {hands_free}");
            d.paused.store(false, Ordering::Relaxed);
        }
        d.hold();
        // "Working" is said a moment before the recording is handed over.
        while d.jobs.recv_timeout(Duration::from_secs(5)).expect("it works again after Resume").kind != JobKind::Final {}
    }

    #[test]
    fn another_talk_key_ends_a_recording_the_old_one_no_longer_can() {
        let d = Desk::new();
        d.press(KeyEvent::Down);
        d.says("Listening");
        crate::hotkey::set_talk_key(crate::hotkey::DEFAULT_KEY);
        d.says("Idle");
        d.quiet();
        assert_eq!(d.written_out(), 0);
    }

    #[test]
    fn escape_still_cancels_the_second_dictation_once_the_first_is_done() {
        let d = Desk::new();
        d.hold();
        d.hold();
        drop(finished()); // the first is typed
        assert!(finishing(), "the second isn't yet");
        d.press(KeyEvent::Escape);
        d.says("Cancel");
        drop(finished());
        d.press(KeyEvent::Escape); // nothing left to cancel: your app's own Escape
        d.quiet();
    }

    #[test]
    fn an_update_waits_for_what_you_are_saying() {
        let d = Desk::new();
        d.press(KeyEvent::Down);
        d.says("Listening");
        assert!(!close_for_update(), "you're speaking");
        std::thread::sleep(TAP + Duration::from_millis(100));
        d.press(KeyEvent::Up);
        d.says("Working");
        assert!(!close_for_update(), "it is being written out");
        let settling = finished();
        assert!(!close_for_update(), "it is being typed and saved");
        drop(settling);
        while HANDLING.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        assert!(close_for_update());
        d.press(KeyEvent::Down);
        d.quiet(); // nothing starts now
        stay_open();
        d.press(KeyEvent::Down);
        d.says("Listening");
    }

    #[test]
    fn your_fixes_count_with_tidying_off_too() {
        let file = std::env::temp_dir().join(format!("quiet-type-fixes-{}.txt", std::process::id()));
        std::fs::write(&file, "Quiet Type\nJon -> John\n").unwrap();
        let list = words_for(&file, false);
        assert_eq!(crate::words::apply("Help Jon now.", &list), "Help John now.");
        assert_eq!(crate::words::apply("I use quiet type.", &list), "I use Quiet Type.");
        assert!(words_for(&file, true).fixes.is_empty(), "tidying makes them itself");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_cancelled_dictation_stays_cancelled_once_you_speak_again() {
        DROPPED.store(4, Ordering::Relaxed);
        assert!(was_dropped(4) && was_dropped(3));
        assert!(!was_dropped(5), "the new one is typed");
        DROPPED.store(0, Ordering::Relaxed);
        assert!(!was_dropped(1));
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
    /// You paused Quiet Type, or picked another talk key: the recording under way can't go on.
    /// Pause means nothing is heard any more, and the old key could no longer stop it.
    fn called_off(&self, started_with: u32) -> bool {
        self.paused.load(Ordering::Relaxed) || crate::hotkey::talk_key() != started_with
    }

    /// What Quiet Type shows when nothing is going on.
    fn at_rest(&self) -> Status {
        if self.paused.load(Ordering::Relaxed) { Status::Paused } else { Status::Idle }
    }

    fn send(&self, recording: crate::audio::capture::Recording, kind: JobKind, session: u64) {
        let _ = self.jobs.send(Job {
            recording,
            released_at: Instant::now(),
            app_name: if kind == JobKind::Piece { foreground_app() } else { None },
            words: Default::default(),
            kind,
            session,
            spoken_secs: 0.0,
            // Finished pieces are tidied while you talk.
            meant: if kind == JobKind::Piece { crate::meant::ask(&self.words_file) } else { None },
        });
    }
}

/// Opens the default microphone, warning if Windows has it muted.
/// The microphone really open (None: Windows' default): not always the one you chose, which may
/// be unplugged. Whether it is muted is asked about this one.
static OPENED: Mutex<Option<String>> = Mutex::new(None);
fn set_opened(name: Option<String>) {
    *OPENED.lock().unwrap_or_else(|e| e.into_inner()) = name;
}
fn opened_name() -> Option<String> {
    OPENED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// How often the microphone is looked at while you don't dictate. Costs next to nothing.
const LOOK_AT_MIC: Duration = Duration::from_secs(3);

/// This much less sound than time means words were lost (the first moments always take a little).
const LOST_SECS: f32 = 0.7;
pub const PART_MISSED: &str = "Part of what you said may be missing. Check the text before you use it.";

/// Something to say about a dictation once its text is there: said earlier, the pill would cover it.
static NOTE: Mutex<Option<&'static str>> = Mutex::new(None);
pub fn leave_note(note: &'static str) {
    *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = Some(note);
}
pub fn take_note() -> Option<&'static str> {
    let cut = CUT_OFF.swap(false, Ordering::SeqCst);
    NOTE.lock().unwrap_or_else(|e| e.into_inner()).take().or(cut.then_some(PART_MISSED))
}
/// The voice stopped before the end of what it was given. Kept apart from `NOTE`: a preview's is
/// forgotten again, and must not take a note about the whole dictation with it.
static CUT_OFF: AtomicBool = AtomicBool::new(false);
pub fn cut_off() {
    CUT_OFF.store(true, Ordering::SeqCst);
}
/// What a preview missed doesn't matter: the same sound is heard again for the text.
pub fn forget_cut(was: bool) {
    CUT_OFF.store(was, Ordering::SeqCst);
}
pub fn was_cut() -> bool {
    CUT_OFF.load(Ordering::SeqCst)
}

/// You chose a microphone, but the default one is open.
fn using_another_mic() -> bool {
    mic_choice().is_some() && opened_name().is_none()
}

fn chosen_is_back() -> bool {
    let Some(chosen) = mic_choice() else { return false };
    crate::audio::capture::input_devices().is_ok_and(|(list, _)| list.iter().any(|(name, _)| *name == chosen))
}

/// Opens your microphone, or the default one if yours isn't there.
fn open_quietly() -> anyhow::Result<Recorder> {
    #[cfg(test)]
    if tap_tests::PRETEND_MIC.load(Ordering::SeqCst) {
        return Ok(Recorder::pretend());
    }
    match &mic_choice() {
        Some(name) => Recorder::open_named(name).inspect(|_| set_opened(Some(name.clone()))).or_else(|e| {
            set_opened(None);
            // Unplugged headset: use Windows' default until it is back.
            println!("  {e:#}; using Windows' default microphone");
            Recorder::open_default()
        }),
        None => {
            set_opened(None);
            Recorder::open_default()
        }
    }
}

fn open_microphone(notify: &Notify) -> Option<Recorder> {
    match open_quietly() {
        Ok(rec) => {
            if matches!(mic_muted(opened_name().as_deref()), Ok(true)) {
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
    match mic_muted(opened_name().as_deref()) {
        Ok(true) => tell(notify, "Heard nothing: your microphone is muted in Windows. Unmute it and try again."),
        _ => tell(notify, "Heard nothing at all: the microphone stopped sending sound. Reopening it..."),
    }
}

/// Prints a message and shows it in the app.
fn tell(notify: &Notify, message: &str) {
    println!("  {message}");
    notify(AppEvent::Problem(message.to_string()));
}
