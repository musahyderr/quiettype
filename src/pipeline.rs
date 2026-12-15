//! Block 6: the pipeline. A worker thread takes recordings one at a time and turns each
//! into an `Outcome`: prepare the audio → transcribe → clean the text.
//!
//! A long dictation arrives in parts (see `audio::pieces`): finished pieces while you speak,
//! previews of what's not finished yet, and at the end the last bit. The worker keeps each
//! dictation's piece texts and joins them with the last bit into the text that is typed.

use std::sync::mpsc::Receiver;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::audio::capture::Recording;
use crate::audio::pieces;
use crate::stt::Transcriber;
use crate::audio::prep;
use crate::typing::clean_text;
use crate::words::{self, WordList};

/// One finished recording, waiting to be turned into text.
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

/// What became of one job.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Text ready to type, with how long you spoke and how long you waited.
    Typed { text: String, duration_ms: u64, latency_ms: u64, model_id: String, app_name: Option<String> },
    /// Nothing to type: "too short", "silent" or "no words".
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

pub fn guessing() -> bool {
    GUESSING.load(Ordering::Relaxed)
}

/// `swaps`: a newly loaded engine (you chose another voice in the window). It is used from
/// the next job on, and the old one is dropped, giving its memory back.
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
            while let Ok(first) = rx.recv() {
                while let Ok(new) = swaps.try_recv() {
                    engine = new;
                }
                let mut waiting = vec![first];
                waiting.extend(rx.try_iter());
                for job in worth_doing(waiting) {
                    let guess = matches!(job.kind, JobKind::Preview | JobKind::Glimpse);
                    GUESSING.store(guess, Ordering::Relaxed);
                    let outcome = dictation.handle(&mut *engine, &job);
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
    /// Text of the glimpses since the last piece: for the pill only.
    glimpses: Vec<String>,
}

impl Dictation {
    /// One job, start to finish. Never panics: every problem becomes an `Outcome`.
    fn handle(&mut self, engine: &mut dyn Transcriber, job: &Job) -> Outcome {
        if job.session != self.session {
            self.session = job.session;
            self.pieces.clear();
            self.glimpses.clear();
        }
        match job.kind {
            JobKind::Piece => {
                self.pieces.push(transcribe_quietly(engine, &job.recording));
                self.glimpses.clear();
                Outcome::Preview(pieces::join(&self.pieces))
            }
            JobKind::Glimpse => {
                self.glimpses.push(transcribe_quietly(engine, &job.recording));
                Outcome::Preview(pieces::join(&[self.pieces.clone(), self.glimpses.clone()].concat()))
            }
            JobKind::Preview => {
                let tail = transcribe_quietly(engine, &job.recording);
                if std::env::var_os("MELLO_PILL_STATS").is_some() {
                    println!(
                        "  preview: {:.1} s of sound, ready {} ms after it was asked for",
                        job.recording.seconds(),
                        job.released_at.elapsed().as_millis()
                    );
                }
                let mut all = [self.pieces.clone(), self.glimpses.clone()].concat();
                all.push(tail);
                Outcome::Preview(pieces::join(&all))
            }
            JobKind::Final => {
                self.glimpses.clear();
                let done = std::mem::take(&mut self.pieces);
                finish(engine, job, done)
            }
        }
    }
}

/// The model's text, tidied: tags removed, and for English-only models ("…-en") the
/// hesitation sounds ("uh", "um") too.
fn tidy(model_id: &str, raw: &str) -> String {
    let text = clean_text(raw);
    if model_id.ends_with("-en") { crate::typing::drop_fillers(&text) } else { text }
}

/// A piece or a preview: just its words (or nothing), no messages.
fn transcribe_quietly(engine: &mut dyn Transcriber, rec: &Recording) -> String {
    match prep::prepare(rec) {
        Ok(Some(audio)) => engine.transcribe(&audio).map(|raw| tidy(engine.model_id(), &raw)).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The end of a dictation: the last bit, joined with the pieces done while you spoke.
fn finish(engine: &mut dyn Transcriber, job: &Job, mut done: Vec<String>) -> Outcome {
    let rec = &job.recording;
    let had_pieces = done.iter().any(|p| !p.is_empty());
    // A muted or dead microphone gives exact zeros; real rooms always have some noise.
    if !had_pieces && rec.samples.iter().all(|&s| s == 0.0) {
        return Outcome::Skipped("silent");
    }
    let audio = match prep::prepare(rec) {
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
            return Outcome::Skipped("too short");
        }
        Err(e) => return Outcome::Failed(format!("{e:#}")),
    };
    if let Some(audio) = audio {
        engine.use_words(&job.words.words);
        match engine.transcribe(&audio) {
            Ok(raw) => done.push(tidy(engine.model_id(), &raw)),
            Err(e) => return Outcome::Failed(format!("{e:#}")),
        }
    }
    let text = words::apply(&pieces::join(&done), &job.words);
    if text.is_empty() {
        return Outcome::Skipped("no words");
    }
    Outcome::Typed {
        text,
        duration_ms: (job.spoken_secs.max(rec.seconds()) * 1000.0) as u64,
        latency_ms: job.released_at.elapsed().as_millis() as u64,
        model_id: engine.model_id().to_string(),
        app_name: job.app_name.clone(),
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
            if Some(self.calls) == self.fail_on {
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
        Job { recording: Recording { samples: vec![0.3; n], sample_rate: 16_000, channels: 1 }, released_at: Instant::now(), app_name: None, words: WordList::default(), kind: JobKind::Final, session: 0, spoken_secs: seconds }
    }

    /// Runs the worker on `jobs` and returns every outcome, in order.
    fn run(engine: Fake, jobs: Vec<Job>) -> Vec<Outcome> {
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
        assert_eq!(texts(&out), vec!["skipped: too short"]);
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
    fn engine_error_does_not_stop_worker() {
        let out = run(Fake { calls: 0, fail_on: Some(1) }, vec![speech(1.0), speech(1.0)]);
        assert_eq!(texts(&out), vec!["failed: pretend failure", "clip 2"]);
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

    #[test]
    fn word_list_tidies_the_text() {
        let mut job = speech(1.0);
        job.words = crate::words::parse("clip -> Snip\n");
        let out = run(Fake { calls: 0, fail_on: None }, vec![job]);
        assert!(matches!(&out[0], Outcome::Typed { text, .. } if text == "Snip 1"), "{out:?}");
    }
}
