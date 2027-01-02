//! Block 6: the pipeline. A worker thread takes recordings one at a time and turns each
//! into an `Outcome`: prepare the audio → transcribe → clean the text.
//!
//! A long dictation arrives in parts (see `audio::pieces`): finished pieces while you speak,
//! previews of what's not finished yet, and at the end the last bit. The worker keeps each
//! dictation's piece texts and joins them with the last bit into the text that is typed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::audio::capture::Recording;
use crate::audio::pieces;
use crate::stt::Transcriber;
use crate::audio::prep;
use crate::typing::clean_text;
use crate::meant::{self, Meant};
use crate::words::{self, WordList};

/// One finished recording, waiting to be turned into text.
#[derive(Clone)]
pub struct Job {
    pub recording: Recording,
    /// When you let go of the key: latency is measured from here.
    pub released_at: Instant,
    /// The app in front when you let go (where the text will be typed).
    pub app_name: Option<String>,
    /// Your word list, read when you let go of the key (block 13).
    pub words: WordList,
    /// Which part of a dictation this is.
    pub kind: JobKind,
    /// Which dictation it belongs to (a new number each time you press the key).
    pub session: u64,
    /// How long you spoke in all (for a final job, whose recording is only the last bit).
    pub spoken_secs: f32,
    /// Set while "Tidy Up" is on: turn the text into what you meant.
    pub meant: Option<meant::Ask>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    /// What's not finished yet, while you speak: shown in the pill, never typed or saved.
    Preview,
    /// A finished piece of a long dictation, cut at a pause while you speak.
    Piece,
    /// A stretch cut between two words while you speak with no pause, only so the pill's
    /// preview stays short and quick. Shown in the pill, never typed: the typed text is cut
    /// only at real pauses, because every extra cut leaves the model less context
    /// (80 s of speech: 3.3% words wrong cut at pauses, 4.7–5.2% also cut between words).
    Glimpse,
    /// The rest, after you let go: joined with the pieces and typed.
    Final,
}

/// Started and ended at once with nothing said: two taps too many, not a dictation. Nothing to
/// complain about, so the pill just closes.
pub const BY_ACCIDENT: &str = "started and ended at once";
const ACCIDENT_SECS: f32 = 0.6;

/// What became of one job.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Text ready to type, with how long you spoke and how long you waited.
    Typed { text: String, duration_ms: u64, latency_ms: u64, model_id: String, app_name: Option<String>, session: u64, meant: Option<Meant> },
    /// Nothing to type: "too short", "silent", "no words", or `BY_ACCIDENT`.
    Skipped(&'static str),
    /// Something went wrong with this clip; the next one still works.
    Failed(String),
    /// What you've said so far, while you're still holding the key. Empty if nothing yet.
    Preview(String),
}

/// Starts the worker thread. It handles jobs strictly in the order they arrive and calls
/// `sink` with each outcome. It stops when every sender of `rx` has been dropped.
/// True while the worker is making a guess for the pill. The control thread waits for it to
/// finish before asking for the next one, so the model isn't kept busy back to back while you
/// speak, and is more often free the moment you let go (your text waited behind a guess).
static GUESSING: AtomicBool = AtomicBool::new(false);

/// How the dictation being spoken goes: its number, and how often in a row the voice model
/// listened and heard no words (`HEARD_WORDS` once it has heard any).
static SO_FAR: Mutex<(u64, u32)> = Mutex::new((0, 0));
const HEARD_WORDS: u32 = u32::MAX;

/// Notes one listen. An error (a voice still loading, say) says nothing about your words.
fn noted(session: u64, heard: anyhow::Result<String>) -> anyhow::Result<String> {
    let mut now = SO_FAR.lock().unwrap_or_else(|e| e.into_inner());
    if now.0 != session {
        *now = (session, 0);
    }
    match &heard {
        Ok(text) if !text.is_empty() => now.1 = HEARD_WORDS,
        Ok(_) if now.1 != HEARD_WORDS => now.1 += 1,
        _ => {}
    }
    heard
}

/// The voice model has listened to this dictation several times and never heard a word.
pub fn no_words_so_far(session: u64) -> bool {
    let now = *SO_FAR.lock().unwrap_or_else(|e| e.into_inner());
    now.0 == session && now.1 != HEARD_WORDS && now.1 >= 3
}

/// The voice model hasn't heard a word of this dictation yet.
pub fn nothing_heard_yet(session: u64) -> bool {
    let now = *SO_FAR.lock().unwrap_or_else(|e| e.into_inner());
    now.0 != session || now.1 != HEARD_WORDS
}

pub fn guessing() -> bool {
    GUESSING.load(Ordering::Relaxed)
}

/// How often the waiting worker looks for a newly chosen voice.
const SWAP_CHECK: std::time::Duration = std::time::Duration::from_millis(500);

/// `swaps`: a newly loaded engine (you chose another voice in the window). It is used from
/// the next job on. The old one is dropped within half a second, even if you say nothing:
/// a large voice holds gigabytes, and switching a few times would otherwise pile them up.
pub fn run_worker(
    rx: Receiver<Job>,
    swaps: Receiver<Box<dyn Transcriber>>,
    mut engine: Box<dyn Transcriber>,
    mut sink: impl FnMut(Outcome) + Send + 'static,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("worker".into())
        .spawn(move || {
            let mut dictation = Dictation::default();
            // Take everything that's waiting, keep only what's worth doing, then do it.
            loop {
                let first = rx.recv_timeout(SWAP_CHECK);
                while let Ok(new) = swaps.try_recv() {
                    engine = new;
                }
                let first = match first {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let mut waiting = vec![first];
                waiting.extend(rx.try_iter());
                for job in worth_doing(waiting) {
                    let guess = matches!(job.kind, JobKind::Preview | JobKind::Glimpse);
                    GUESSING.store(guess, Ordering::Relaxed);
                    // A fault in one dictation must not end the worker: nothing would be typed again.
                    let outcome = catch_unwind(AssertUnwindSafe(|| dictation.handle(&mut *engine, &job))).unwrap_or_else(|_| match job.kind {
                        // Only a guess for the pill: nothing that will be typed is lost.
                        JobKind::Preview | JobKind::Glimpse => Outcome::Preview(String::new()),
                        // Part of it is gone. The end of this dictation says so, instead of
                        // typing the rest as if it were everything.
                        JobKind::Piece => {
                            dictation = Dictation { session: job.session, broken: true, ..Default::default() };
                            Outcome::Preview(String::new())
                        }
                        JobKind::Final => {
                            dictation = Dictation::default();
                            Outcome::Failed("something went wrong with this one".into())
                        }
                    });
                    GUESSING.store(false, Ordering::Relaxed);
                    sink(outcome);
                }
            }
        })
        .expect("couldn't start the worker thread")
}

/// Drops previews that are out of date: only the newest preview is kept, and none at all
/// once something else is waiting behind it. A glimpse is dropped once a piece or the end
/// of a dictation waits behind it (a piece replaces glimpses). Pieces and ends are never
/// dropped, and keep their order.
fn worth_doing(jobs: Vec<Job>) -> Vec<Job> {
    let is_preview = |j: &Job| j.kind == JobKind::Preview;
    let typed = |j: &Job| matches!(j.kind, JobKind::Piece | JobKind::Final);
    let last_other = jobs.iter().rposition(|j| !is_preview(j));
    let last_preview = jobs.iter().rposition(is_preview);
    let last_typed = jobs.iter().rposition(typed);
    jobs.into_iter()
        .enumerate()
        .filter(|(i, j)| match j.kind {
            JobKind::Preview => Some(*i) == last_preview && last_other.is_none_or(|f| f < *i),
            JobKind::Glimpse => last_typed.is_none_or(|t| t < *i),
            _ => true,
        })
        .map(|(_, j)| j)
        .collect()
}

/// The dictation in progress: the text of its finished pieces so far.
#[derive(Default)]
struct Dictation {
    session: u64,
    pieces: Vec<String>,
    /// The latest stretch, sound and text: heard again together with what comes next, because
    /// the model understands words better with their neighbours. It comes after `pieces`.
    open: Option<(Recording, String)>,
    /// How long the voice takes for a second of speech here, as last measured.
    pace: Option<f32>,
    /// Text of the glimpses since the last piece: for the pill only.
    glimpses: Vec<String>,
    /// Sound with speech in it that gave no words (or an error): heard again with what follows,
    /// so your words are never dropped in silence.
    unheard: Option<Recording>,
    /// Part of it was lost for good: "Please do not approve" must not become "Please approve".
    broken: bool,
    /// The tidied text, begun while you speak.
    ahead: meant::Ahead,
}

impl Dictation {
    /// One job, start to finish. Never panics: every problem becomes an `Outcome`.
    fn handle(&mut self, engine: &mut dyn Transcriber, job: &Job) -> Outcome {
        if job.session != self.session {
            self.session = job.session;
            self.pieces.clear();
            self.open = None;
            self.glimpses.clear();
            self.unheard = None;
            self.broken = false;
            self.ahead = meant::Ahead::default();
        }
        match job.kind {
            JobKind::Piece => {
                let sound = with_unheard(self.unheard.take(), &job.recording);
                match prep::prepare(&sound) {
                    Ok(Some(audio)) => match noted(job.session, self.timed(engine, &audio, sound.seconds())) {
                        Ok(text) if !text.is_empty() => self.add(engine, sound, text),
                        // Never listened to: all of it is kept, however long, and heard later.
                        Err(e) => {
                            println!("  a part couldn't be heard yet, trying again with the next: {e:#}");
                            self.unheard = Some(sound);
                        }
                        // No words. Room noise can look like this too: only so much is kept.
                        Ok(_) if sound.seconds() <= UNHEARD_SECS => self.unheard = Some(sound),
                        Ok(_) => {}
                    },
                    Ok(None) => {} // a pause
                    Err(_) => self.unheard = Some(sound),
                }
                self.glimpses.clear();
                let so_far = pieces::join(&self.so_far());
                if let Some(ask) = &job.meant {
                    self.ahead.hear(&words::apply(&so_far, &job.words), ask, job.app_name.as_deref());
                }
                Outcome::Preview(so_far)
            }
            JobKind::Glimpse => {
                self.glimpses.push(transcribe_quietly(engine, job));
                Outcome::Preview(pieces::join(&[self.so_far(), self.glimpses.clone()].concat()))
            }
            JobKind::Preview => {
                let tail = transcribe_quietly(engine, job);
                if std::env::var_os("MELLO_PILL_STATS").is_some() {
                    println!(
                        "  preview: {:.1} s of sound, ready {} ms after it was asked for",
                        job.recording.seconds(),
                        job.released_at.elapsed().as_millis()
                    );
                }
                let mut all = [self.so_far(), self.glimpses.clone()].concat();
                all.push(tail);
                Outcome::Preview(pieces::join(&all))
            }
            JobKind::Final => {
                self.glimpses.clear();
                if self.broken {
                    return Outcome::Failed("part of what you said was lost, so nothing was typed".into());
                }
                let unheard = self.unheard.take();
                let mut joined;
                let job = if unheard.is_some() {
                    joined = job.clone();
                    joined.recording = with_unheard(unheard, &job.recording);
                    &joined
                } else {
                    job
                };
                let started = Instant::now();
                let mut heard = false;
                if self.worth_joining(engine, &job.recording)
                    && let Ok(Some(audio)) = prep::prepare(&job.recording)
                    && let Ok(text) = self.timed(engine, &audio, job.recording.seconds())
                    && !text.is_empty()
                {
                    self.add(engine, job.recording.clone(), text);
                    heard = true;
                }
                let done = self.so_far();
                self.pieces.clear();
                self.open = None;
                finish(engine, job, done, heard.then_some(started), &mut std::mem::take(&mut self.ahead))
            }
        }
    }

    /// Everything heard so far.
    fn so_far(&self) -> Vec<String> {
        self.pieces.iter().chain(self.open.iter().map(|(_, text)| text)).cloned().collect()
    }

    /// Listens, and notes how long that took.
    fn timed(&mut self, engine: &mut dyn Transcriber, audio: &[f32], seconds: f32) -> anyhow::Result<String> {
        let started = Instant::now();
        let text = engine.transcribe(audio).map(|raw| tidy(engine.model_id(), &raw));
        self.pace = Some(started.elapsed().as_secs_f32() / seconds.max(1.0));
        text
    }

    /// Is hearing the latest stretch again with `now` after it possible, and quick enough here?
    fn worth_joining(&self, engine: &dyn Transcriber, now: &Recording) -> bool {
        let (Some((before, _)), Some(pace)) = (&self.open, self.pace) else { return false };
        let seconds = before.seconds() + now.seconds();
        engine.hears_better_together() && seconds <= TOGETHER_SECS && seconds * pace <= TOGETHER_WAIT
    }

    /// Adds `now`, heard alone as `alone`. If it can be, it is heard again together with the
    /// stretch before it, and that text is kept unless words went missing: the model now and then
    /// skips a whole sentence.
    fn add(&mut self, engine: &mut dyn Transcriber, now: Recording, alone: String) {
        let joining = self.worth_joining(engine, &now);
        let before = self.open.take();
        if joining && let Some((sound, text)) = &before {
            let both = with_unheard(Some(sound.clone()), &now);
            let count = |t: &str| t.split_whitespace().count();
            let noes = |t: &str| meant::negatives(t);
            if let Ok(Some(audio)) = prep::prepare(&both)
                && let Ok(together) = self.timed(engine, &audio, both.seconds())
                && count(&together) * 10 >= (count(text) + count(&alone)) * 9
                && noes(&together) == noes(text) + noes(&alone)
            {
                self.open = Some((both, together));
                return;
            }
        }
        self.pieces.extend(before.map(|(_, text)| text));
        self.open = Some((now, alone));
    }
}

/// The most speech heard in one go: a little under what the Cohere voices can take.
const TOGETHER_SECS: f32 = 25.0;
/// Never listen again if that would take longer than this many seconds (a slow computer).
const TOGETHER_WAIT: f32 = 1.5;

/// The most sound kept for another try.
const UNHEARD_SECS: f32 = 20.0;

/// `now` with the sound before it that gave no words, if any.
fn with_unheard(before: Option<Recording>, now: &Recording) -> Recording {
    match before {
        Some(mut all) if all.sample_rate == now.sample_rate && all.channels == now.channels => {
            all.samples.extend_from_slice(&now.samples);
            all
        }
        _ => now.clone(),
    }
}

/// The model's text, tidied: tags and hesitation sounds ("uh", "um") removed.
fn tidy(_model_id: &str, raw: &str) -> String {
    without_loops(&crate::typing::drop_fillers(&clean_text(raw)))
}

/// Given a voice too faint to make out, a model can get stuck: "I'm out. I'm out. I'm out..."
/// for a whole screen. Nobody said that. The same one to six words, eight times running, are
/// written once; if they are most of the text, there were no words at all.
fn without_loops(text: &str) -> String {
    const TIMES: usize = 8;
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain: Vec<String> = words.iter().map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()).collect();
    for from in 0..words.len() {
        for size in 1..=6 {
            let same = (from..plain.len().saturating_sub(size)).take_while(|&i| plain[i] == plain[i + size]).count();
            // Counted in whole rounds, the first one included.
            if same / size + 1 >= TIMES {
                let end = from + same + size;
                if (end - from) * 2 >= words.len() {
                    println!("  the voice model got stuck repeating itself: not used");
                    return String::new();
                }
                return without_loops(&[&words[..from + size], &words[end..]].concat().join(" "));
            }
        }
    }
    text.to_string()
}

/// A piece or a preview: just its words (or nothing), no messages.
fn transcribe_quietly(engine: &mut dyn Transcriber, job: &Job) -> String {
    let cut = crate::control::was_cut();
    let heard = match prep::prepare(&job.recording) {
        Ok(Some(audio)) => engine.transcribe(&audio).map(|raw| tidy(engine.model_id(), &raw)),
        Ok(None) => Ok(String::new()), // too quiet to be speech
        Err(e) => Err(e),
    };
    if job.kind != JobKind::Piece {
        crate::control::forget_cut(cut); // a preview may miss a part; what is typed may not
    }
    noted(job.session, heard).unwrap_or_default()
}

/// `heard`: the last bit is already in `done`, listened to from then on.
/// The end of a dictation: the last bit, joined with the pieces done while you spoke.
fn finish(engine: &mut dyn Transcriber, job: &Job, mut done: Vec<String>, heard: Option<Instant>, ahead: &mut meant::Ahead) -> Outcome {
    let rec = &job.recording;
    let started = heard.unwrap_or_else(Instant::now);
    let had_pieces = done.iter().any(|p| !p.is_empty());
    // A muted or dead microphone gives exact zeros; real rooms always have some noise.
    if !had_pieces && rec.samples.iter().all(|&s| s == 0.0) {
        return Outcome::Skipped("silent");
    }
    let audio = match prep::prepare(rec) {
        _ if heard.is_some() => None,
        Ok(Some(audio)) => Some(audio),
        Ok(None) if had_pieces => None, // you stopped in a pause: the pieces are all there is
        Ok(None) => {
            // Say how loud it was, so "too short" can be told apart from "too quiet".
            let peak = rec.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
            println!(
                "  (heard {:.1} s; loudest {:.3}, speech needs about {})",
                rec.seconds(),
                peak,
                prep::DEFAULT_SILENCE_RMS
            );
            return Outcome::Skipped(if job.spoken_secs < ACCIDENT_SECS { BY_ACCIDENT } else { "too short" });
        }
        Err(e) => return Outcome::Failed(format!("{e:#}")),
    };
    if let Some(audio) = audio {
        if crate::control::WORD_LIST_ON {
            engine.use_words(&job.words.words[..job.words.words.len().min(words::MAX_WORDS)]);
        }
        // One more try if the engine stumbled: what you said is gone otherwise.
        let heard = engine.transcribe(&audio).or_else(|e| {
            println!("  trying again: {e:#}");
            engine.transcribe(&audio)
        });
        match heard {
            Ok(raw) => done.push(tidy(engine.model_id(), &raw)),
            Err(e) => return Outcome::Failed(format!("{e:#}")),
        }
    }
    let text = words::apply(&pieces::join(&done), &job.words);
    if text.is_empty() {
        return Outcome::Skipped("no words");
    }
    let (text, meant) = match &job.meant {
        Some(ask) => {
            let heard = started.elapsed();
            // Should tidying itself break, your exact words are still typed.
            let (text, meant) = catch_unwind(AssertUnwindSafe(|| meant::turn(&text, ask, job.app_name.as_deref(), ahead)))
                .unwrap_or_else(|_| (text.clone(), Meant { said: text, failed: None }));
            println!("  waited: {} ms to hear the end, {} ms to tidy", heard.as_millis(), (started.elapsed() - heard).as_millis());
            (text, Some(meant))
        }
        None => (text, None),
    };
    Outcome::Typed {
        text,
        duration_ms: (job.spoken_secs.max(rec.seconds()) * 1000.0) as u64,
        latency_ms: job.released_at.elapsed().as_millis() as u64,
        model_id: engine.model_id().to_string(),
        app_name: job.app_name.clone(),
        session: job.session,
        meant,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    /// A pretend engine: answers "clip 1", "clip 2"... and can be told to fail on a call.
    struct Fake {
        calls: u32,
        fail_on: Option<u32>,
    }
    impl Transcriber for Fake {
        fn transcribe(&mut self, _audio: &[f32]) -> anyhow::Result<String> {
            self.calls += 1;
            std::thread::sleep(std::time::Duration::from_millis(50));
            // Twice running, as each dictation gets a second try (so 0 is: only the first call).
            if self.fail_on.is_some_and(|n| self.calls == n || self.calls == n + 1) {
                anyhow::bail!("pretend failure");
            }
            Ok(format!("clip {}", self.calls))
        }
        fn model_id(&self) -> &str {
            "fake"
        }
    }

    fn speech(seconds: f32) -> Job {
        let n = (16_000.0 * seconds) as usize;
        Job { recording: Recording { samples: vec![0.3; n], sample_rate: 16_000, channels: 1 }, released_at: Instant::now(), app_name: None, words: WordList::default(), kind: JobKind::Final, session: 0, spoken_secs: seconds, meant: None }
    }

    #[test]
    fn two_taps_too_many_are_not_a_problem() {
        let end = |seconds, spoken_secs| {
            let job = Job { spoken_secs, ..speech(seconds) };
            finish(&mut Fake { calls: 0, fail_on: None }, &job, vec![], None, &mut meant::Ahead::default())
        };
        assert_eq!(end(0.1, 0.36), Outcome::Skipped(BY_ACCIDENT));
        assert_eq!(end(0.1, 2.0), Outcome::Skipped("too short"), "you did try: say so");
        assert!(matches!(end(0.5, 0.5), Outcome::Typed { .. }), "a quick \"hey\" is still typed");
    }

    #[test]
    fn a_stuck_voice_model_is_not_believed() {
        assert_eq!(without_loops(&"I'm out. ".repeat(30)), "");
        assert_eq!(without_loops(&format!("Yeah, {}", "I'm gonna be doing this. ".repeat(12))), "");
        let real = "Please send the blue chairs to the hall before noon and tell Omid that the green ones can stay where they are";
        assert_eq!(without_loops(&format!("{real} {}", "add, ".repeat(9).trim_end())), format!("{real} add,"));
        // People do repeat themselves.
        for said in ["Wait, wait, wait, wait, wait, wait. That's really good.", "Sorry, sorry, sorry, sorry. What I mean is Friday.", "Hello, hello, hello.", "no no no no no", ""] {
            assert_eq!(without_loops(said), said);
        }
    }

    #[test]
    fn a_piece_that_gave_no_words_is_heard_again_with_the_rest() {
        /// Says how many seconds it heard, or nothing (or an error) on the first calls.
        struct Deaf(Vec<Option<&'static str>>);
        impl Transcriber for Deaf {
            fn transcribe(&mut self, audio: &[f32]) -> anyhow::Result<String> {
                match self.0.pop() {
                    Some(None) => anyhow::bail!("the engine is still waking"),
                    Some(Some(text)) => Ok(text.into()),
                    None => Ok(format!("{:.0} seconds", audio.len() as f32 / 16_000.0)),
                }
            }
            fn model_id(&self) -> &str {
                "deaf"
            }
        }
        let job = |seconds, kind| Job { kind, ..speech(seconds) };
        let text = |out| match out {
            Outcome::Typed { text, .. } => text,
            _ => "nothing typed".to_string(),
        };
        for first in [Some(""), None] {
            let (mut dictation, mut engine) = (Dictation::default(), Deaf(vec![first]));
            dictation.handle(&mut engine, &job(5.0, JobKind::Piece));
            assert!(text(dictation.handle(&mut engine, &job(2.0, JobKind::Final))).contains("7 seconds"));
        }
        // The next piece takes it along too, once.
        let (mut dictation, mut engine) = (Dictation::default(), Deaf(vec![Some("")]));
        dictation.handle(&mut engine, &job(5.0, JobKind::Piece));
        dictation.handle(&mut engine, &job(6.0, JobKind::Piece));
        let all = text(dictation.handle(&mut engine, &job(2.0, JobKind::Final)));
        assert!(all.contains("11 seconds") && all.contains("2 seconds"), "{all}");
        // Another dictation never gets the words of the one before.
        let (mut dictation, mut engine) = (Dictation::default(), Deaf(vec![Some("")]));
        dictation.handle(&mut engine, &job(5.0, JobKind::Piece));
        assert!(text(dictation.handle(&mut engine, &Job { session: 1, ..job(2.0, JobKind::Final) })).contains("2 seconds"));
    }

    #[test]
    fn a_fault_in_one_dictation_does_not_stop_the_next() {
        struct Trips(bool);
        impl Transcriber for Trips {
            fn transcribe(&mut self, _audio: &[f32]) -> anyhow::Result<String> {
                assert!(!std::mem::take(&mut self.0), "a pretend fault");
                Ok("still here".into())
            }
            fn model_id(&self) -> &str {
                "trips"
            }
        }
        struct Breaks;
        impl meant::Rewrite for Breaks {
            fn rewrite(&self, _: &str, _: &[String], _: meant::Place, _: Option<meant::Retry>) -> anyhow::Result<String> {
                panic!("a pretend fault in tidying")
            }
            fn go_on(&self, _: &str, _: &[String], _: meant::Place, _: &str, _: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<bool> {
                panic!("a pretend fault in tidying")
            }
        }
        let (tx, rx) = mpsc::channel();
        let (_swap_tx, swaps) = mpsc::channel();
        let (out, seen) = mpsc::channel();
        let worker = run_worker(rx, swaps, Box::new(Trips(true)), move |o| out.send(o).unwrap());
        tx.send(speech(2.0)).unwrap();
        assert!(matches!(seen.recv().unwrap(), Outcome::Failed(_)));
        tx.send(speech(2.0)).unwrap();
        assert!(matches!(seen.recv().unwrap(), Outcome::Typed { text, .. } if text.to_lowercase().contains("still here")));
        drop(tx);
        worker.join().unwrap();
        // Tidying that breaks costs nothing: the exact words are typed.
        struct Long;
        impl Transcriber for Long {
            fn transcribe(&mut self, _audio: &[f32]) -> anyhow::Result<String> {
                Ok("please send the blue folder to Sara today".into())
            }
            fn model_id(&self) -> &str {
                "long"
            }
        }
        let ask = meant::Ask { rewriter: Some(Arc::new(Breaks)), words: WordList::default() };
        let done = Dictation::default().handle(&mut Long, &Job { meant: Some(ask), ..speech(2.0) });
        assert!(matches!(done, Outcome::Typed { text, .. } if text.contains("blue folder to Sara")));
    }

    #[test]
    fn a_replaced_voice_gives_its_memory_back_without_waiting_for_a_dictation() {
        struct Tracked(Arc<AtomicBool>);
        impl Drop for Tracked {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        impl Transcriber for Tracked {
            fn transcribe(&mut self, _audio: &[f32]) -> anyhow::Result<String> {
                Ok(String::new())
            }
            fn model_id(&self) -> &str {
                "old"
            }
        }
        let gone = Arc::new(AtomicBool::new(false));
        let (jobs, rx) = mpsc::channel::<Job>();
        let (swap, swaps) = mpsc::channel::<Box<dyn Transcriber>>();
        let worker = run_worker(rx, swaps, Box::new(Tracked(gone.clone())), |_| {});
        swap.send(Box::new(Fake { calls: 0, fail_on: None })).unwrap();
        std::thread::sleep(SWAP_CHECK * 4);
        assert!(gone.load(Ordering::SeqCst), "the old voice is dropped though nothing was said");
        drop(jobs);
        worker.join().unwrap();
    }

    /// Runs the worker on `jobs` and returns every outcome, in order.
    fn run(engine: impl Transcriber + 'static, jobs: Vec<Job>) -> Vec<Outcome> {
        let (tx, rx) = mpsc::channel();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = Arc::clone(&seen);
        let (_swap_tx, swaps) = mpsc::channel();
        let worker = run_worker(rx, swaps, Box::new(engine), move |o| sink_seen.lock().unwrap().push(o));
        for j in jobs {
            tx.send(j).unwrap();
        }
        drop(tx); // no more jobs: the worker finishes
        worker.join().unwrap();
        Arc::try_unwrap(seen).unwrap().into_inner().unwrap()
    }

    fn texts(outcomes: &[Outcome]) -> Vec<String> {
        outcomes
            .iter()
            .map(|o| match o {
                Outcome::Typed { text, .. } => text.clone(),
                Outcome::Skipped(why) => format!("skipped: {why}"),
                Outcome::Failed(e) => format!("failed: {e}"),
                Outcome::Preview(t) => format!("preview: {t}"),
            })
            .collect()
    }

    #[test]
    fn jobs_run_in_order() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![speech(1.0), speech(1.0)]);
        assert_eq!(texts(&out), vec!["clip 1", "clip 2"]);
    }

    #[test]
    fn pipeline_skips_short_audio() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![speech(0.1)]);
        assert_eq!(texts(&out), vec!["skipped: started and ended at once"]);
    }

    #[test]
    fn silent_recording_is_reported_as_silent() {
        // Exact zeros: what a muted microphone gives.
        let mut job = speech(1.0);
        job.recording.samples = vec![0.0; 16_000];
        let out = run(Fake { calls: 0, fail_on: None }, vec![job]);
        assert_eq!(texts(&out), vec!["skipped: silent"]);
    }

    #[test]
    fn only_listening_without_words_counts_as_nothing_said() {
        let nothing = || anyhow::Ok(String::new());
        let session = 9_000_001; // no other test uses it
        let _ = (0..2).map(|_| noted(session, nothing())).count();
        assert!(!no_words_so_far(session), "too early to say");
        let _ = noted(session, Err(anyhow::anyhow!("the voice is still loading")));
        assert!(!no_words_so_far(session), "an error says nothing about your words");
    }

    #[test]
    fn one_stumble_of_the_engine_loses_no_words() {
        let out = run(Fake { calls: 0, fail_on: Some(0) }, vec![speech(1.0)]);
        assert_eq!(texts(&out), vec!["clip 2"]);
    }

    #[test]
    fn engine_error_does_not_stop_worker() {
        let out = run(Fake { calls: 0, fail_on: Some(1) }, vec![speech(1.0), speech(1.0)]);
        assert_eq!(texts(&out), vec!["failed: pretend failure", "clip 3"]);
    }

    #[test]
    fn typed_outcome_has_timings() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![speech(2.0)]);
        match &out[0] {
            Outcome::Typed { duration_ms, latency_ms, model_id, .. } => {
                assert!((1_900..=2_100).contains(duration_ms), "duration {duration_ms}");
                assert!(*latency_ms >= 50, "latency {latency_ms}");
                assert_eq!(model_id, "fake");
            }
            other => panic!("expected Typed, got {other:?}"),
        }
    }

    fn preview_job(seconds: f32) -> Job {
        Job { kind: JobKind::Preview, ..speech(seconds) }
    }

    fn piece(seconds: f32) -> Job {
        Job { kind: JobKind::Piece, ..speech(seconds) }
    }

    #[test]
    fn pieces_are_joined_with_the_last_bit() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![piece(4.0), piece(5.0), speech(2.0)]);
        assert_eq!(texts(&out), vec!["preview: clip 1", "preview: clip 1 clip 2", "clip 1 clip 2 clip 3"]);
    }

    #[test]
    fn a_preview_shows_everything_said_so_far() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![piece(4.0), preview_job(2.0)]);
        assert_eq!(texts(&out), vec!["preview: clip 1", "preview: clip 1 clip 2"]);
    }

    #[test]
    fn stopping_in_a_pause_still_types_the_pieces() {
        let mut end = speech(1.0);
        end.recording.samples = vec![0.001; 16_000]; // nothing loud after the last piece
        let out = run(Fake { calls: 0, fail_on: None }, vec![piece(4.0), end]);
        assert_eq!(texts(&out), vec!["preview: clip 1", "clip 1"]);
    }

    #[test]
    fn a_new_dictation_starts_with_no_pieces() {
        let first = Job { session: 1, ..piece(4.0) };
        let second = Job { session: 2, ..speech(1.0) };
        let out = run(Fake { calls: 0, fail_on: None }, vec![first, second]);
        assert_eq!(texts(&out), vec!["preview: clip 1", "clip 2"]);
    }

    #[test]
    fn the_typed_length_counts_the_whole_dictation() {
        let end = Job { spoken_secs: 12.0, ..speech(2.0) };
        match &run(Fake { calls: 0, fail_on: None }, vec![end])[0] {
            Outcome::Typed { duration_ms, .. } => assert_eq!(*duration_ms, 12_000),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn only_the_newest_preview_is_kept_and_none_after_a_final() {
        let kinds = |jobs: Vec<Job>| {
            worth_doing(jobs).iter().map(|j| (j.kind == JobKind::Preview, j.recording.samples.len())).collect::<Vec<_>>()
        };
        // Three previews waiting: only the newest (the longest recording) is worth doing.
        assert_eq!(kinds(vec![preview_job(1.0), preview_job(2.0), preview_job(3.0)]), vec![(true, 48_000)]);
        // A finished recording is waiting: previews before it are dropped.
        assert_eq!(kinds(vec![preview_job(1.0), speech(1.5)]), vec![(false, 24_000)]);
        // Finished recordings are all kept, in order.
        assert_eq!(kinds(vec![speech(1.0), preview_job(2.0), speech(1.5)]), vec![(false, 16_000), (false, 24_000)]);
        // A piece waiting behind a preview makes the preview stale too.
        assert_eq!(kinds(vec![preview_job(1.0), piece(4.0)]), vec![(false, 64_000)]);
    }

    fn glimpse(seconds: f32) -> Job {
        Job { kind: JobKind::Glimpse, ..speech(seconds) }
    }

    #[test]
    fn glimpses_show_in_the_pill_but_are_never_typed() {
        // A glimpse covers a stretch the final will transcribe again, as part of the last bit.
        // Handled one by one (as when nothing is waiting), so none is dropped as stale.
        let mut engine = Fake { calls: 0, fail_on: None };
        let mut d = Dictation::default();
        let out: Vec<Outcome> = [piece(4.0), glimpse(4.0), preview_job(2.0), speech(6.0)].iter().map(|j| d.handle(&mut engine, j)).collect();
        assert_eq!(texts(&out), vec!["preview: clip 1", "preview: clip 1 clip 2", "preview: clip 1 clip 2 clip 3", "clip 1 clip 4"]);
    }

    #[test]
    fn a_glimpse_is_dropped_once_a_piece_or_end_waits_behind_it() {
        let kinds = |jobs: Vec<Job>| worth_doing(jobs).iter().map(|j| j.kind).collect::<Vec<_>>();
        assert_eq!(kinds(vec![glimpse(4.0), piece(5.0)]), vec![JobKind::Piece]);
        assert_eq!(kinds(vec![glimpse(4.0), speech(1.0)]), vec![JobKind::Final]);
        assert_eq!(kinds(vec![glimpse(4.0), preview_job(1.0)]), vec![JobKind::Glimpse, JobKind::Preview]);
    }

    #[test]
    fn previews_are_never_typed() {
        let out = run(Fake { calls: 0, fail_on: None }, vec![preview_job(1.0)]);
        assert_eq!(out, vec![Outcome::Preview("clip 1".into())]);
    }

    /// Your own recordings, played at the speed you spoke, from letting go to finished text:
    /// MELLO_DATA_DIR (its voices and word list), MELLO_MEANT_MODEL, MELLO_SPOKEN (wav files, `;` between).
    #[test]
    #[ignore = "needs the models and recordings"]
    fn real_speech_from_letting_go_to_text() {
        let var = |n: &str| std::env::var(n).unwrap();
        let info = crate::catalog::find("cohere-transcribe-2.0-nano-q8").unwrap();
        let engine = crate::stt::load_engine(info, &crate::paths::models_dir().join(info.id), "en").unwrap();
        let model = meant::Model::start(std::path::Path::new(&var("MELLO_MEANT_MODEL"))).unwrap();
        let ask = meant::Ask { rewriter: Some(Arc::new(model)), words: words::load(&crate::paths::data_dir().join("words.txt")) };
        let (tx, rx) = mpsc::channel();
        let (_swap, swaps) = mpsc::channel();
        let (out, results) = mpsc::channel();
        let worker = run_worker(rx, swaps, engine, move |o| drop(out.send(o)));
        for (session, file) in var("MELLO_SPOKEN").split(';').enumerate() {
            let mut wav = hound::WavReader::open(file).unwrap();
            let (rate, ch) = (wav.spec().sample_rate, wav.spec().channels as usize);
            let samples: Vec<f32> = match wav.spec().sample_format {
                hound::SampleFormat::Float => wav.samples::<f32>().map(Result::unwrap).collect(),
                hound::SampleFormat::Int => wav.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect(),
            };
            let job = |part: &[f32], kind| Job {
                recording: Recording { samples: part.to_vec(), sample_rate: rate, channels: ch as u16 },
                released_at: Instant::now(), app_name: Some("claude.exe".into()), words: WordList::default(), kind,
                session: session as u64 + 1, spoken_secs: 0.0, meant: Some(ask.clone()),
            };
            let (mut done, mut pieces_sent, started) = (0, 0, Instant::now());
            loop {
                std::thread::sleep(std::time::Duration::from_millis(1000));
                let now = (started.elapsed().as_secs_f32() * rate as f32) as usize * ch;
                if now >= samples.len() {
                    break;
                }
                if now - done >= (crate::control::PIECE_AFTER_SECS * rate as f32) as usize * ch
                    && let Some(cut) = pieces::find_cut(&prep::to_mono(&samples[done..now], ch as u16), rate)
                {
                    tx.send(job(&samples[done..done + cut * ch], JobKind::Piece)).unwrap();
                    done += cut * ch;
                    pieces_sent += 1;
                }
                // The live words in the pill, as in the app.
                if !guessing() {
                    tx.send(job(&samples[done..now], JobKind::Preview)).unwrap();
                }
            }
            tx.send(job(&samples[done..], JobKind::Final)).unwrap();
            let last = results.iter().find(|o| !matches!(o, Outcome::Preview(_))).unwrap();
            if let Outcome::Typed { text, latency_ms, meant: Some(m), .. } = last {
                println!("[{file}] {:.0} s, {pieces_sent} pieces, waited {latency_ms} ms {}\n  said:  {}\n  meant: {text}\n", samples.len() as f32 / (rate as usize * ch) as f32, m.failed.unwrap_or("ok"), m.said);
            }
        }
        drop(tx);
        worker.join().unwrap();
    }

    /// The same recordings heard in pieces, and with each stretch heard again with its neighbours.
    /// MELLO_DATA_DIR, MELLO_SPOKEN (wav files, `;` between; a .txt beside one says what was said).
    #[test]
    #[ignore = "needs the voice and recordings"]
    fn hearing_again_against_pieces() {
        struct Apart(Box<dyn Transcriber>);
        impl Transcriber for Apart {
            fn transcribe(&mut self, audio: &[f32]) -> anyhow::Result<String> {
                self.0.transcribe(audio)
            }
            fn model_id(&self) -> &str {
                self.0.model_id()
            }
        }
        fn words(t: &str) -> Vec<String> {
            t.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_string).collect()
        }
        fn wrong(said: &[String], heard: &[String]) -> usize {
            let mut row: Vec<usize> = (0..=heard.len()).collect();
            for (i, s) in said.iter().enumerate() {
                let mut corner = row[0];
                row[0] = i + 1;
                for (j, h) in heard.iter().enumerate() {
                    let new = (corner + (s != h) as usize).min(row[j] + 1).min(row[j + 1] + 1);
                    corner = std::mem::replace(&mut row[j + 1], new);
                }
            }
            row[heard.len()]
        }
        let info = crate::catalog::find("cohere-transcribe-2.0-nano-q8").unwrap();
        let load = || crate::stt::load_engine(info, &crate::paths::models_dir().join(info.id), "en").unwrap();
        let mut together = load();
        let mut apart = Apart(load());
        let mut sums = [(0, 0, 0u128, 0u128); 2];
        for (n, file) in std::env::var("MELLO_SPOKEN").unwrap().split(';').enumerate() {
            let mut wav = hound::WavReader::open(file).unwrap();
            let rate = wav.spec().sample_rate;
            let samples: Vec<f32> = wav.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
            let said = std::fs::read_to_string(std::path::Path::new(file).with_extension("txt")).ok();
            for (way, sum) in sums.iter_mut().enumerate() {
                let engine: &mut dyn Transcriber = if way == 0 { &mut apart } else { &mut *together };
                let mut d = Dictation::default();
                let job = |part: &[f32], kind| Job {
                    recording: Recording { samples: part.to_vec(), sample_rate: rate, channels: 1 },
                    kind, session: n as u64 + 1, released_at: Instant::now(), ..speech(1.0)
                };
                let (mut done, mut now) = (0, rate as usize);
                while now < samples.len() {
                    if now - done >= (crate::control::PIECE_AFTER_SECS * rate as f32) as usize
                        && let Some(cut) = pieces::find_cut(&samples[done..now], rate)
                    {
                        d.handle(engine, &job(&samples[done..done + cut], JobKind::Piece));
                        done += cut;
                    }
                    now += rate as usize;
                }
                let t = Instant::now();
                let out = d.handle(engine, &job(&samples[done..], JobKind::Final));
                let ms = t.elapsed().as_millis();
                let text = if let Outcome::Typed { text, .. } = out { text } else { String::new() };
                sum.2 += ms;
                sum.3 = sum.3.max(ms);
                if let Some(said) = &said {
                    let said = words(said);
                    sum.0 += wrong(&said, &words(&text));
                    sum.1 += said.len();
                } else {
                    println!("{} {ms} ms: {text}", ["PIECES  ", "TOGETHER"][way]);
                }
            }
        }
        println!("pieces, together: (wrong words, words, total ms after letting go, longest) {sums:?}");
    }

    /// A voice that gives its answers in order: words, an error (`Err`) or a crash ("CRASH").
    struct Script(std::collections::VecDeque<Result<&'static str, ()>>, bool);
    impl Transcriber for Script {
        fn transcribe(&mut self, _: &[f32]) -> anyhow::Result<String> {
            match self.0.pop_front() {
                Some(Ok("CRASH")) => panic!("a pretend fault"),
                Some(Ok(text)) => Ok(text.into()),
                _ => anyhow::bail!("a pretend failure"),
            }
        }
        fn model_id(&self) -> &str {
            "script"
        }
        fn hears_better_together(&self) -> bool {
            self.1
        }
    }
    /// What a dictation of these pieces and end (in seconds) gives; the next one must be clean.
    fn dictate(answers: &[Result<&'static str, ()>], together: bool, pieces: &[f32]) -> String {
        let mut d = Dictation::default();
        let (tx, rx) = mpsc::channel();
        let (_swap, swaps) = mpsc::channel();
        let (out, seen) = mpsc::channel();
        d.session = 0;
        let worker = run_worker(rx, swaps, Box::new(Script(answers.iter().copied().collect(), together)), move |o| out.send(o).unwrap());
        for (i, s) in pieces.iter().enumerate() {
            let kind = if i + 1 == pieces.len() { JobKind::Final } else { JobKind::Piece };
            tx.send(Job { session: 1, kind, ..speech(*s) }).unwrap();
        }
        drop(tx);
        worker.join().unwrap();
        match seen.iter().last().unwrap() {
            Outcome::Typed { text, .. } => text,
            Outcome::Failed(_) => "FAILED".into(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn audit_a_lost_middle_never_reads_as_a_whole_sentence() {
        let e = Err(());
        let mut wrong = Vec::new();
        let mut check = |name: &str, got: String, right: &[&str]| {
            println!("{} {name}: {got}", if right.contains(&got.as_str()) { "ok  " } else { "FAIL" });
            if !right.contains(&got.as_str()) {
                wrong.push(format!("{name}: {got}"));
            }
        };
        let whole = "Please do not approve.";
        check("control", dictate(&[Ok("Please"), Ok("do not"), Ok("approve.")], false, &[5.0, 5.0, 2.0]), &[whole]);
        check("middle fails once", dictate(&[Ok("Please"), e, Ok("do not approve.")], false, &[5.0, 5.0, 2.0]), &[whole]);
        check("middle fails for good", dictate(&[Ok("Please"), e, e, e, e], false, &[5.0, 5.0, 2.0]), &["FAILED"]);
        check("a long middle fails", dictate(&[Ok("Please"), e, Ok("do not approve.")], false, &[5.0, 24.0, 2.0]), &[whole]);
        check("the middle crashes", dictate(&[Ok("Please"), Ok("CRASH"), Ok("approve.")], false, &[5.0, 5.0, 2.0]), &["FAILED"]);
        check("a long middle fails for good", dictate(&[Ok("Please"), e, e, e, e], false, &[5.0, 24.0, 2.0]), &["FAILED"]);
        check("the end crashes", dictate(&[Ok("Please"), Ok("do not"), Ok("CRASH")], false, &[5.0, 5.0, 2.0]), &["FAILED"]);
        check("first fails for good", dictate(&[e, e, e, e], false, &[5.0, 5.0, 2.0]), &["FAILED"]);
        // Heard again together, a long stretch comes back without its "not".
        let (a, b) = ("Please tell the team that they should not", "approve the new budget before Monday morning at nine.");
        let lost = "Please tell the team that they should approve the new budget before Monday morning at nine.";
        check("together loses a not", dictate(&[Ok(a), Ok(b), Ok(lost)], true, &[5.0, 5.0]), &[&format!("{a} {b}")]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_stretch_is_heard_again_with_its_neighbours_unless_words_go_missing() {
        // Says its answers in order: first part, second part, both together.
        struct Says(Vec<&'static str>);
        impl Transcriber for Says {
            fn transcribe(&mut self, _: &[f32]) -> anyhow::Result<String> {
                Ok(self.0.remove(0).into())
            }
            fn model_id(&self) -> &str {
                "fake"
            }
            fn hears_better_together(&self) -> bool {
                true
            }
        }
        let typed = |answers: &[&'static str]| {
            let out = run(Says(answers.to_vec()), vec![Job { session: 1, ..piece(4.0) }, Job { session: 1, ..speech(1.0) }]);
            texts(&out).last().unwrap().to_string()
        };
        assert_eq!(typed(&["check that idea", "feature now", "check the tidy up feature now"]), "check the tidy up feature now");
        assert_eq!(typed(&["check that idea", "feature now", "check that idea"]), "check that idea feature now");
        // Too long to be heard in one go: only the two parts are asked for.
        let out = run(Says(vec!["one", "two"]), vec![Job { session: 1, ..piece(20.0) }, Job { session: 1, ..speech(9.0) }]);
        assert_eq!(texts(&out).last().unwrap().to_string(), "one two");
    }

    #[test]
    fn your_words_change_only_while_tidying_is_on() {
        struct Tidy;
        impl meant::Rewrite for Tidy {
            fn go_on(&self, _: &str, _: &[String], _: meant::Place, _: &str, _: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<bool> {
                anyhow::bail!("not in this test")
            }
            fn rewrite(&self, _: &str, _: &[String], _: meant::Place, _: Option<meant::Retry>) -> anyhow::Result<String> {
                Ok("clip 2 clip 3 tidy".into())
            }
        }
        let ask = meant::Ask { rewriter: Some(Arc::new(Tidy)), words: WordList::default() };
        let out = run(
            Fake { calls: 0, fail_on: None },
            vec![
                Job { session: 1, ..speech(1.0) },
                Job { session: 2, ..piece(4.0) },
                Job { session: 2, meant: Some(ask), ..speech(1.0) },
            ],
        );
        assert_eq!(texts(&out), ["clip 1", "preview: clip 2", "clip 2 clip 3 tidy"]);
        assert!(matches!(&out[0], Outcome::Typed { meant: None, .. }));
        assert!(matches!(&out[2], Outcome::Typed { meant: Some(m), .. } if m.said == "clip 2 clip 3"));
    }

    #[test]
    fn word_list_tidies_the_text() {
        let mut job = speech(1.0);
        job.words = crate::words::parse("clip -> Snip\n");
        let out = run(Fake { calls: 0, fail_on: None }, vec![job]);
        assert!(matches!(&out[0], Outcome::Typed { text, .. } if text == "Snip 1"), "{out:?}");
    }
}
