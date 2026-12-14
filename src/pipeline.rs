//! Block 6: the pipeline. A worker thread takes finished recordings one at a time and
//! turns each into an `Outcome`: prepare the audio → transcribe → clean the text.

use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::Instant;

use crate::audio::capture::Recording;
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
    /// A preview while you're still speaking: shown in the pill, never typed or saved.
    pub preview: bool,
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
    /// What you've said so far (the last few seconds), while you're still holding the key.
    /// Empty if nothing was heard yet.
    Preview(String),
}

/// Starts the worker thread. It handles jobs strictly in the order they arrive and calls
/// `sink` with each outcome. It stops when every sender of `rx` has been dropped.
pub fn run_worker(
    rx: Receiver<Job>,
    mut engine: Box<dyn Transcriber>,
    mut sink: impl FnMut(Outcome) + Send + 'static,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("worker".into())
        .spawn(move || {
            // Take everything that's waiting, keep only what's worth doing, then do it.
            while let Ok(first) = rx.recv() {
                let mut waiting = vec![first];
                waiting.extend(rx.try_iter());
                for job in worth_doing(waiting) {
                    sink(process(&mut *engine, &job));
                }
            }
        })
        .expect("couldn't start the worker thread")
}

/// Drops previews that are out of date: only the newest preview is kept, and none at all
/// once the finished recording is waiting (its full text matters more). Finished
/// recordings are never dropped, and keep their order.
fn worth_doing(jobs: Vec<Job>) -> Vec<Job> {
    let last_final = jobs.iter().rposition(|j| !j.preview);
    let last_preview = jobs.iter().rposition(|j| j.preview);
    jobs.into_iter()
        .enumerate()
        .filter(|(i, j)| !j.preview || (Some(*i) == last_preview && last_final.is_none_or(|f| f < *i)))
        .map(|(_, j)| j)
        .collect()
}

/// One job, start to finish. Never panics: every problem becomes an `Outcome`.
fn process(engine: &mut dyn Transcriber, job: &Job) -> Outcome {
    if job.preview {
        return preview(engine, job);
    }
    let rec = &job.recording;
    // A muted or dead microphone gives exact zeros; real rooms always have some noise.
    if rec.samples.iter().all(|&s| s == 0.0) {
        return Outcome::Skipped("silent");
    }
    let audio = match prep::prepare(rec) {
        Ok(Some(audio)) => audio,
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
    engine.use_words(&job.words.words);
    let raw = match engine.transcribe(&audio) {
        Ok(raw) => raw,
        Err(e) => return Outcome::Failed(format!("{e:#}")),
    };
    let text = words::apply(&clean_text(&raw), &job.words);
    if text.is_empty() {
        return Outcome::Skipped("no words");
    }
    Outcome::Typed {
        text,
        duration_ms: (rec.seconds() * 1000.0) as u64,
        latency_ms: job.released_at.elapsed().as_millis() as u64,
        model_id: engine.model_id().to_string(),
        app_name: job.app_name.clone(),
    }
}

/// A preview: no messages, no history, just the words so far (or nothing).
fn preview(engine: &mut dyn Transcriber, job: &Job) -> Outcome {
    let text = match prep::prepare(&job.recording) {
        Ok(Some(audio)) => engine.transcribe(&audio).map(|raw| clean_text(&raw)).unwrap_or_default(),
        _ => String::new(),
    };
    if std::env::var_os("MELLO_PILL_STATS").is_some() {
        println!(
            "  preview: {:.1} s of sound, ready {} ms after it was asked for",
            job.recording.seconds(),
            job.released_at.elapsed().as_millis()
        );
    }
    Outcome::Preview(text)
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
        Job { recording: Recording { samples: vec![0.3; n], sample_rate: 16_000, channels: 1 }, released_at: Instant::now(), app_name: None, words: WordList::default(), preview: false }
    }

    /// Runs the worker on `jobs` and returns every outcome, in order.
    fn run(engine: Fake, jobs: Vec<Job>) -> Vec<Outcome> {
        let (tx, rx) = mpsc::channel();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = Arc::clone(&seen);
        let worker = run_worker(rx, Box::new(engine), move |o| sink_seen.lock().unwrap().push(o));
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
        Job { preview: true, ..speech(seconds) }
    }

    #[test]
    fn only_the_newest_preview_is_kept_and_none_after_a_final() {
        let kinds = |jobs: Vec<Job>| worth_doing(jobs).iter().map(|j| (j.preview, j.recording.samples.len())).collect::<Vec<_>>();
        // Three previews waiting: only the newest (the longest recording) is worth doing.
        assert_eq!(kinds(vec![preview_job(1.0), preview_job(2.0), preview_job(3.0)]), vec![(true, 48_000)]);
        // A finished recording is waiting: previews before it are dropped.
        assert_eq!(kinds(vec![preview_job(1.0), speech(1.5)]), vec![(false, 24_000)]);
        // Finished recordings are all kept, in order.
        assert_eq!(kinds(vec![speech(1.0), preview_job(2.0), speech(1.5)]), vec![(false, 16_000), (false, 24_000)]);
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
