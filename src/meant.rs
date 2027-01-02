//! "Tidy Up": a small language model on this computer turns rambling speech into what
//! you meant before it is typed. Repeats, warming up and taken-back words go; nothing is
//! asked of you.
//!
//! Writing takes the model a few seconds, so it starts while you still talk (`Ahead`): when you
//! let go most of the text is there, and it reads everything you said and writes only the end.
//!
//! The model is good but not trusted, so plain rules (`problem`) compare its answer with what
//! you said: numbers, names, a lost "not", whose words they are. If something is off it is told
//! what, and tries once more; if that is no better, your exact words are typed. Your exact
//! words are kept in your history either way.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context;
use serde_json::json;

use crate::catalog::{ModelFile, ModelInfo, Weight};
use crate::llama::Server;
use crate::words::{self, WordList};

/// Our own small model, taught for this one job from Qwen3.5 0.8B. A fifth of the size of
/// `MODEL`, three times as fast, and nearly as good. The only one the app uses.
pub static SMALL: ModelInfo = SMALL_INFO;
const SMALL_INFO: ModelInfo = ModelInfo {
    id: "our-small-model",
    family: "tidy",
    languages: &[],
    display_name: "Tidy Up",
    blurb: "Turns what you say into what you meant.",
    licence: "Apache 2.0",
    credit: "Taught by Quiet Type from Qwen3.5 0.8B by the Qwen team at Alibaba Cloud, partly with Disfl-QA by Google and MASSIVE by Amazon, which builds on SLURP (all CC BY 4.0).",
    source_url: "https://huggingface.co/musahyderr/tidy-up",
    weight: Weight::Light,
    recommended_for: &[],
    files: &[ModelFile {
        name: "tidy-up-6.gguf",
        url: "https://huggingface.co/musahyderr/tidy-up/resolve/f14fe3720bdc1c9305502e7a94d0bce3c1c6327b/tidy-up-6.gguf",
        size_bytes: 509_828_416,
        sha256: "ccb18ea3fcde5f170a952644496ea5377cb80fd0e63fef2ecb157b2ef27434be",
    }],
};

/// The Tidy Up that came with 1.2.0. Whoever has it keeps it until they fetch the one above.
static BEFORE: ModelInfo = ModelInfo {
    files: &[ModelFile {
        name: "tidy-up-5.gguf",
        url: "https://huggingface.co/musahyderr/tidy-up/resolve/7fb82b905e24c57eff7249d10fd0efb52d6ea6df/tidy-up-5.gguf",
        size_bytes: 509_803_808,
        sha256: "a2cf2deceaa01681cdea8f51f238432e54631e99f9f587cf9044dded49007054",
    }],
    ..SMALL_INFO
};

/// The big model ours was measured against. The app no longer uses or offers it.
pub static MODEL: ModelInfo = ModelInfo {
    id: "qwen3.5-4b-q4",
    family: "tidy",
    languages: &[],
    display_name: "Qwen3.5 4B",
    blurb: "Turns what you say into what you meant.",
    licence: "Apache 2.0",
    credit: "Qwen3.5 4B by the Qwen team at Alibaba Cloud; GGUF file by Unsloth.",
    source_url: "https://huggingface.co/Qwen/Qwen3.5-4B",
    weight: Weight::Heavy,
    recommended_for: &[],
    files: &[ModelFile {
        name: "Qwen3.5-4B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
        size_bytes: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    }],
};
/// Room for it beside the voice and whatever else is on screen: the two take about 1,500 (smaller cards are untested).
const CARD_MB: u64 = 2000;

/// Longer dictations are typed as said: the model reads and writes about 8,000 word pieces.
const MOST_WORDS: usize = 1500;
/// Nothing to tidy in "Yes, please."
const FEWEST_WORDS: usize = 4;

/// Something that rewrites a transcript (the model, or a pretend one in tests).
pub trait Rewrite: Send + Sync {
    fn rewrite(&self, said: &str, names: &[String], place: Place, retry: Option<Retry>) -> anyhow::Result<String>;

    /// The same, but going on from `start`, text already written. `more` is given all the text
    /// so far, again and again, and says whether to go on. True if the text is finished.
    fn go_on(&self, said: &str, names: &[String], place: Place, start: &str, more: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<bool>;
}

/// A second try: the first answer, and what was wrong with it.
#[derive(Clone, Copy)]
pub struct Retry<'a> {
    pub answer: &'a str,
    pub problem: &'a str,
}

/// What a dictation carries to the worker while tidying is on.
#[derive(Clone)]
pub struct Ask {
    /// None while the model is still loading, or couldn't be loaded.
    pub rewriter: Option<Arc<dyn Rewrite>>,
    /// Your names and fixes, read when you let go of the key.
    pub words: WordList,
}

/// How a rewrite went, kept with the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Meant {
    /// Exactly what you said.
    pub said: String,
    /// Why your exact words are used instead.
    pub failed: Option<&'static str>,
}

/// Where the text is going, which changes its tone a little.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Assistant,
    Email,
    Chat,
    Anywhere,
}

impl Place {
    /// From the program in front. A website only shows as its browser, so that's `Anywhere`.
    pub fn of(app: Option<&str>) -> Place {
        let app = app.unwrap_or_default().to_lowercase();
        let is = |names: &[&str]| names.iter().any(|n| app.contains(n));
        if is(&["claude", "chatgpt", "cursor", "code", "codex", "windsurf", "copilot"]) {
            Place::Assistant
        } else if is(&["outlook", "olk", "thunderbird"]) {
            Place::Email
        } else if is(&["whatsapp", "telegram", "discord", "slack", "signal", "teams"]) {
            Place::Chat
        } else {
            Place::Anywhere
        }
    }

    fn style(self) -> &'static str {
        match self {
            Place::Assistant => "It will be sent to an AI assistant. When they ask it for work, order it like a good prompt: the situation, what to do, then the limits. When they only tell or ask something, just write that.
- What they say about quality, what is wrong now, who it is for, a role to play, the shape of the answer and what the AI may not do yet steers the AI most: keep each of these that they said, in their own words, and add none that they didn't say.
- If they ask for an email, a poem or code to be written, write the request for it, never the thing itself.",
            Place::Email => "It will be sent as an email: polite, complete sentences.",
            Place::Chat => "It will be sent to a friend in a chat: casual and short, like the speaker.",
            Place::Anywhere => "Keep the speaker's own tone.",
        }
    }
}

/// Only tidy: nothing is added to what you said. Turned on, a big wish ("the best design ever")
/// also gets three points on what good looks like.
const ADD_POINTS: bool = false;
const POINTS: &str = "What good looks like:";

/// The message without points the model added by itself, though it wasn't asked for any.
fn without_points(said: &str, meant: String) -> String {
    if ADD_POINTS || said.to_lowercase().contains("what good looks like") {
        return meant;
    }
    let Some((before, after)) = meant.split_once(POINTS) else { return meant };
    // What you said may go on after the list ("Then tell me what you think").
    let rest: Vec<&str> = after.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['-', '•', '*'])).collect();
    [before.trim(), &rest.join("\n")].join("\n\n").trim().to_string()
}

/// A big wish without saying what it means ("the best design ever"). Being told so right
/// beside it makes the model spell it out every time; a general rule only did sometimes.
fn is_big_wish(words: &[Word]) -> bool {
    const BIG: [&str; 17] = [
        "best", "greatest", "ever", "creativity", "beautiful", "amazing", "perfect", "premium", "professional", "incredible",
        "stunning", "smooth", "fastest", "easiest", "coolest", "iconic", "world-class",
    ];
    const WISH: [&str; 8] = ["want", "make", "design", "create", "build", "need", "redo", "improve"];
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.text.as_str()));
    // "Which is best?" is a question, and "write it" has its own shape.
    has(&BIG) && has(&WISH) && !has(&["which", "write", "tell him", "email"])
}

/// "Okay let's just check if it's prompting better, yo yo. So I want…": the start is about
/// the dictation, not for whoever reads it. Only when a real message follows.
fn only_testing_at_first(words: &[Word]) -> bool {
    let near = |list: &[&str], from: usize, to: usize| words.iter().take(to).skip(from).position(|w| list.contains(&w.text.as_str())).map(|i| i + from);
    words.len() > 20
        && near(&["check", "checking", "test", "testing"], 0, 8).is_some_and(|at| {
            near(&["prompting", "working", "works", "better", "hearing", "mic", "testing", "checking", "check"], at + 1, at + 9).is_some()
        })
        && !words.iter().take(8).any(|w| ["please", "you", "can"].contains(&w.text.as_str()))
}

/// Your words are typed as said, which is right and safe: the pill doesn't bring this up.
pub const NOT_SURE: &str = "I wasn't sure what you meant, so I typed your exact words.";

/// Turns what you said into the text to type, and says how that went. Never fails: whatever
/// goes wrong, your words come back.
pub fn turn(said: &str, ask: &Ask, app: Option<&str>, ahead: &mut Ahead) -> (String, Meant) {
    turn_within(LONGEST_WAIT, said, ask, app, ahead)
}

/// After this long nothing new is begun: a stuck or very slow computer types your exact words
/// instead of keeping you waiting for minutes.
const LONGEST_WAIT: Duration = Duration::from_secs(45);

fn turn_within(limit: Duration, said: &str, ask: &Ask, app: Option<&str>, ahead: &mut Ahead) -> (String, Meant) {
    let began = Instant::now();
    let late = || began.elapsed() >= limit;
    let exact = |failed| (said.to_string(), Meant { said: said.to_string(), failed });
    let count = said.split_whitespace().count();
    if count < FEWEST_WORDS {
        return exact(None);
    }
    if count > MOST_WORDS {
        return exact(Some("That was too long to tidy, so I typed your exact words."));
    }
    // A small model rewrites maths wrongly ("sine square pi by three" lost its "square").
    if is_maths(said) {
        return exact(None);
    }
    let Some(rewriter) = &ask.rewriter else {
        return exact(Some("Still getting ready to tidy, so I typed your exact words."));
    };
    // Your fixes come first and always work, whatever the model does.
    let fixed = words::apply(said, &WordList { words: Vec::new(), fixes: ask.words.fixes.clone() });
    let (names, place) = (&ask.words.words, Place::of(app));
    let rewrite = |retry: Option<Retry<'_>>| rewriter.rewrite(&fixed, names, place, retry).map(|text| without_points(&fixed, text));
    let first = match ahead.finish(&fixed, place) {
        Begun::Nothing => rewrite(None),
        Begun::All(text) => Ok(without_points(&fixed, text)),
        Begun::Some(start) => {
            let mut text = String::new();
            let done = rewriter.go_on(&fixed, names, place, &start, &mut |so_far| {
                text = so_far.to_string();
                !late()
            });
            match done {
                Ok(true) => Ok(without_points(&fixed, text)),
                _ if late() => Err(anyhow::anyhow!("it took too long")),
                _ => rewrite(None),
            }
        }
    };
    let tidied = first.and_then(|first| {
        let Some(wrong) = problem(&fixed, &first, names) else { return Ok(first) };
        if late() {
            anyhow::ensure!(wrong.how_bad == HowBad::Small, "no time left to try again");
            return Ok(first);
        }
        println!("  tidying again"); // not why: that can quote your names and numbers
        let second = rewrite(Some(Retry { answer: &first, problem: &wrong.text }))?;
        let (better, left) = match problem(&fixed, &second, names) {
            None => return Ok(second),
            Some(still) if still.how_bad > wrong.how_bad => (first, wrong),
            // Equally bad: keep the one that lost less. The second try isn't always the better one.
            Some(still) if still.how_bad == wrong.how_bad && left_out(&fixed, &second) > left_out(&fixed, &first) => (first, wrong),
            Some(still) => (second, still),
        };
        // Something small may still be missing: far better than a page of rambling.
        anyhow::ensure!(left.how_bad == HowBad::Small, "the second try wasn't right either");
        Ok(better)
    });
    match tidied {
        // A Hindi sentence ends with its own stop, never two.
        Ok(text) => (without_run_up(&without_stumbles(&with_its_ending(&fixed, text.trim()))).replace("।.", "।"), Meant { said: said.to_string(), failed: None }),
        Err(e) => {
            println!("  couldn't tidy it: {e:#}");
            exact(Some(NOT_SURE))
        }
    }
}

/// Spoken maths: two telling words, or one beside "plus", "square" and the like.
fn is_maths(said: &str) -> bool {
    const TELLING: [&str; 12] = ["sine", "cosine", "cos", "theta", "pi", "squared", "cubed", "logarithm", "derivative", "integral", "polynomial", "denominator"];
    const BESIDE: [&str; 7] = ["plus", "minus", "equals", "square", "cube", "root", "bracket"];
    let words = split_words(said);
    let count = |of: &[&str]| words.iter().filter(|w| of.contains(&w.text.as_str())).count();
    let telling = count(&TELLING);
    telling >= 2 || telling == 1 && count(&BESIDE) >= 1
}

/// What you said, word by word, with `true` for each word Tidy Up left out, so the pill can cross
/// it out. Empty when nothing was left out. A word that only came back written another way
/// ("five" as "5") isn't crossed out: you'd think it was gone.
pub fn left_out_words(said: &str, typed: &str) -> Vec<(String, bool)> {
    let bare = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let words: Vec<&str> = said.split_whitespace().collect();
    let a: Vec<String> = words.iter().map(|w| bare(w)).collect();
    let b: Vec<String> = typed.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
    // The longest run of words the two share, in order.
    let wide = b.len() + 1;
    let mut best = vec![0u16; (a.len() + 1) * wide];
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            best[i * wide + j] = if a[i - 1] == b[j - 1] {
                best[(i - 1) * wide + j - 1] + 1
            } else {
                best[(i - 1) * wide + j].max(best[i * wide + j - 1])
            };
        }
    }
    let mut out = vec![false; a.len()];
    let (mut i, mut j) = (a.len(), b.len());
    // Between two shared words: what you said there, and how many new words were typed instead.
    let (mut gap, mut new) = (Vec::new(), 0);
    loop {
        let shared = i > 0 && j > 0 && a[i - 1] == b[j - 1];
        if shared || (i == 0 && j == 0) {
            for k in gap.drain(..) {
                let sound: &String = &a[k];
                out[k] = !sound.is_empty() && (new == 0 || ["um", "uh", "uhm", "er", "erm", "hmm"].contains(&sound.as_str()));
            }
            new = 0;
            if !shared {
                break;
            }
            (i, j) = (i - 1, j - 1);
        } else if j == 0 || (i > 0 && best[(i - 1) * wide + j] >= best[i * wide + j - 1]) {
            i -= 1;
            gap.push(i);
        } else {
            j -= 1;
            new += 1;
        }
    }
    if !out.contains(&true) {
        return Vec::new();
    }
    words.into_iter().map(str::to_string).zip(out).collect()
}

// ---- Starting while you talk ----

/// Start once this many words are said: less is quick to do at the end.
const AHEAD_FROM: usize = 30;
/// Then again each time this many more are said.
const AHEAD_EVERY: usize = 20;
/// How many words before a change of mind may still be meant by it.
const BEFORE_A_CHANGE: usize = 30;

/// The text of the dictation in progress, written while you talk.
#[derive(Default)]
pub struct Ahead {
    draft: Arc<Mutex<Draft>>,
    stop: Arc<AtomicBool>,
    writing: Option<std::thread::JoinHandle<()>>,
}

#[derive(Default)]
struct Draft {
    /// What it was written from.
    said: String,
    place: Option<Place>,
    text: String,
    /// How much of `text` (in bytes) was finished sentences from before.
    settled: usize,
    finished: bool,
}

/// What `Ahead` has when you let go.
#[derive(Debug, PartialEq)]
enum Begun {
    Nothing,
    Some(String),
    All(String),
}

impl Ahead {
    /// You have said this much so far. Returns at once; the writing happens beside it.
    pub fn hear(&mut self, so_far: &str, ask: &Ask, app: Option<&str>) {
        let Some(rewriter) = ask.rewriter.clone() else { return };
        if self.writing.as_ref().is_some_and(|w| !w.is_finished()) {
            return; // still busy: the next piece of speech includes this one
        }
        let said = words::apply(so_far, &WordList { words: Vec::new(), fixes: ask.words.fixes.clone() });
        let count = said.split_whitespace().count();
        let before = self.draft().said.split_whitespace().count();
        if !(AHEAD_FROM..=MOST_WORDS).contains(&count) || count < before + AHEAD_EVERY {
            return;
        }
        let place = Place::of(app);
        let start = match self.draft().begun(&said, place) {
            Begun::Some(start) => start,
            _ => String::new(),
        };
        *self.draft() = Draft { said: said.clone(), place: Some(place), text: start.clone(), settled: start.len(), finished: false };
        let (draft, stop, names) = (self.draft.clone(), self.stop.clone(), ask.words.words.clone());
        self.writing = std::thread::Builder::new()
            .name("tidy ahead".into())
            .spawn(move || {
                let write = |text: &str| draft.lock().unwrap_or_else(|e| e.into_inner()).text = text.to_string();
                let done = rewriter.go_on(&said, &names, place, &start, &mut |text| {
                    write(text);
                    !stop.load(Ordering::Relaxed)
                });
                draft.lock().unwrap_or_else(|e| e.into_inner()).finished = done.unwrap_or(false);
            })
            .ok();
    }

    /// You let go: stops the writing and gives what of it can be kept.
    fn finish(&mut self, said: &str, place: Place) -> Begun {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(writing) = self.writing.take() {
            let _ = writing.join(); // at most until its next word
        }
        self.draft().begun(said, place)
    }

    fn draft(&self) -> std::sync::MutexGuard<'_, Draft> {
        self.draft.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Draft {
    /// What can be kept of this now that `said` is known: every finished sentence but the last,
    /// which what came after may still change. Nothing if you changed your mind since: that may
    /// be about any of it.
    fn begun(&self, said: &str, place: Place) -> Begun {
        if self.place != Some(place) || self.text.is_empty() {
            return Begun::Nothing;
        }
        let (old, now) = (split_words(&self.said), split_words(said));
        // The last few words may be heard differently once more is said.
        let sure = old.len().saturating_sub(3);
        if now.len() < old.len() || old.iter().zip(&now).take(sure).any(|(a, b)| a.text != b.text) {
            return Begun::Nothing;
        }
        if self.finished && now.len() == old.len() && old.iter().zip(&now).all(|(a, b)| a.text == b.text) {
            return Begun::All(self.text.clone());
        }
        let new = &now[sure..];
        let after = |i: usize| new.get(i + 1).map_or("", |w| w.text.as_str());
        let changes = new.iter().enumerate().any(|(i, w)| match w.text.as_str() {
            "instead" | "rather" => !["of", "than"].contains(&after(i)),
            "forget" | "correction" => true,
            _ => false,
        });
        if changes {
            return Begun::Nothing;
        }
        // A "no" or "sorry" is about what was just said: sentences well before it are kept.
        // Without this, one "sorry" at the end of a minute of talking meant tidying all of it again.
        let keep = match (1..=new.len()).find(|&n| changed_mind(new) && changed_mind(&new[..n])) {
            None => usize::MAX,
            Some(n) => {
                let settled = (sure + n).saturating_sub(BEFORE_A_CHANGE).min(old.len());
                settled * split_words(&self.text).len() / old.len().max(1)
            }
        };
        let ends = self.text.char_indices().filter(|(i, c)| {
            matches!(c, '.' | '!' | '?')
                && (self.text[i + 1..].starts_with(char::is_whitespace) || i + 1 == self.settled)
                && (keep == usize::MAX || split_words(&self.text[..=*i]).len() <= keep)
        });
        match ends.last() {
            Some((i, _)) => Begun::Some(self.text[..=i].to_string()),
            None => Begun::Nothing,
        }
    }
}

/// You pressed the key: wakes the graphics card and lets the model read its instructions
/// again if they changed (another app in front, a new name), while you talk.
pub fn wake(words_file: &Path, app: Option<String>) {
    static WAKING: AtomicBool = AtomicBool::new(false);
    let Some(Ask { rewriter: Some(rewriter), words }) = ask(words_file) else { return };
    if WAKING.swap(true, Ordering::Relaxed) {
        return;
    }
    let started = std::thread::Builder::new().name("tidy wake".into()).spawn(move || {
        let _ = rewriter.go_on("okay", &words.words, Place::of(app.as_deref()), "", &mut |_| false);
        WAKING.store(false, Ordering::Relaxed);
    });
    if started.is_err() {
        WAKING.store(false, Ordering::Relaxed);
    }
}

// ---- The checks ----

/// One word, in lower case.
struct Word {
    text: String,
}

fn split_words(text: &str) -> Vec<Word> {
    let chars: Vec<char> = text.to_lowercase().replace('’', "'").chars().collect();
    let mut out: Vec<Word> = Vec::new();
    let mut now = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let digit = |j: Option<usize>| j.and_then(|j| chars.get(j)).is_some_and(|c| c.is_ascii_digit());
        let inside_number = digit(i.checked_sub(1)) && digit(Some(i + 1));
        // Hindi joins its letters with marks that aren't letters themselves (् and ़).
        if c.is_alphanumeric() || matches!(c, '\'' | '\u{93c}' | '\u{94d}') || (c == '.' && inside_number) {
            now.push(c);
        } else if c == ',' && inside_number {
            // 1,000 is one number
        } else if !now.is_empty() {
            out.push(Word { text: std::mem::take(&mut now) });
        }
    }
    if !now.is_empty() {
        out.push(Word { text: now });
    }
    out
}

/// Something wrong with a rewrite.
struct Problem {
    /// In words the model can act on.
    text: String,
    how_bad: HowBad,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum HowBad {
    /// Something small was left out: still worth typing.
    Small,
    /// Never type this: a "don't" is gone, or a name became another.
    Limit,
    /// Never type this: something was made up.
    MadeUp,
}

fn problem(said: &str, meant: &str, names: &[String]) -> Option<Problem> {
    let serious = |text: &str| Some(Problem { text: text.into(), how_bad: HowBad::MadeUp });
    let small = |text: &str| Some(Problem { text: text.into(), how_bad: HowBad::Small });
    let limit = |text: &str| Some(Problem { text: text.into(), how_bad: HowBad::Limit });
    // The "1." and "2." of a list aren't numbers from what was said.
    let unlisted: Vec<&str> = meant
        .lines()
        .map(|line| {
            let rest = line.trim_start().trim_start_matches(|c: char| c.is_ascii_digit());
            rest.strip_prefix(". ").or(rest.strip_prefix(") ")).unwrap_or(line)
        })
        .collect();
    let (s, m) = (split_words(said), split_words(&unlisted.join("\n")));
    if m.is_empty() {
        return serious("You wrote nothing.");
    }
    let (before, after) = (numbers(&s), numbers(&m));
    if let Some(n) = after.iter().find(|n| !before.contains(n)) {
        return serious(&format!("You wrote the number {n}, which they never said."));
    }
    // "No emojis no exclamation marks" sounds like a change of mind to the check below, and
    // once came back as "Exclamation marks".
    let after_no: Vec<&str> = s.windows(2).filter(|w| w[0].text == "no" && w[1].text.len() > 3 && w[1].text != "wait").map(|w| w[1].text.as_str()).collect();
    let things = after_no.iter().any(|w| w.ends_with('s') && !w.contains('\'') && *w != "this");
    if after_no.len() >= 2 && things && (!m.iter().any(|w| is_negative(&w.text)) || after_no.iter().any(|w| !has_like(&m, w))) {
        return limit("They said what not to do, and you left that out.");
    }
    // "What do you mean" is a question, not a slip like "I mean".
    if s.windows(3).any(|w| w[0].text == "do" && w[1].text == "you" && w[2].text == "mean") && !has_like(&m, "mean") {
        return limit("They asked what someone means, and you left that out.");
    }
    if no_was_lost(&s, &m) {
        return limit("They said what not to do, and you left that out.");
    }
    let changed_mind = changed_mind(&s);
    // "I agree" that came back as "I disagree", or a "not" nobody said.
    let opposite = m.iter().any(|w| ["dis", "un", "in", "im", "ir", "non"].iter().any(|p| {
        w.text.strip_prefix(p).is_some_and(|rest| rest.chars().count() >= 4 && s.iter().any(|x| x.text == rest) && !m.iter().any(|x| x.text == rest))
    }) && !s.iter().any(|x| x.text == w.text));
    if opposite || (firm_noes(&m) > 0 && !s.iter().any(|w| is_negative(&w.text))) {
        return limit("You turned what they said into its opposite.");
    }
    // A taken-back number or "not" is meant to go.
    if !changed_mind {
        // "I don't know" and "I don't care" aren't instructions.
        let mut limits: Vec<&str> = Vec::new();
        for (i, w) in s.iter().enumerate() {
            let after = |n: usize| s.get(i + n).map_or("", |w| w.text.as_str());
            let what = match w.text.as_str() {
                "never" => after(1),
                "don't" if !["know", "care", "mind", "think", "have", "understand", "get", "see", "remember", "believe"].contains(&after(1)) => after(1),
                "no" if after(1) == "other" => after(2),
                _ => continue,
            };
            if !limits.contains(&what) {
                limits.push(what);
            }
        }
        // Joined ("don't use hashtags or sound like an ad") is fine: the words are still there.
        let kept = m.iter().filter(|w| is_negative(&w.text)).count();
        let spoken = s.iter().filter(|w| is_negative(&w.text)).count();
        // In a long message one lost "don't" hides among the ones that were kept.
        let enough = if s.len() >= LONG { spoken } else { limits.len() };
        if !limits.is_empty() && (kept == 0 || kept < enough && limits.iter().any(|w| !has_like(&m, w))) {
            return limit("They said what not to do, and you left that out.");
        }
        // "Do not", "can't", "doesn't": every one that means something is still there, or two were
        // joined ("don't use hashtags or sound like an ad").
        let joined = m.iter().any(|w| ["or", "nor", "neither", "either"].contains(&w.text.as_str()));
        let (firm, left) = (firm_noes(&s), firm_noes(&m).max(kept));
        if firm > 0 && (left == 0 || left < firm && !joined) {
            return limit("They said something is not so, and you left the \"not\" out.");
        }
        if turned_around(&s, meant) {
            return limit("You changed the order of the names or numbers. Keep who and what goes with each.");
        }
        // Last, as it is the smallest: a lost "don't" must not hide behind a lost number.
        // "One try, two try, three try, four try" is counting out loud, not four facts.
        let counting = before.windows(3).any(|n| {
            let n: Vec<f64> = n.iter().filter_map(|n| n.parse().ok()).collect();
            n.len() == 3 && n[1] == n[0] + 1.0 && n[2] == n[1] + 1.0
        });
        if !counting && let Some(n) = before.iter().find(|n| !after.contains(n)) {
            return small(&format!("You left out the number {n}."));
        }
    }
    if let Some(name) = new_name(meant, &s, names) {
        return limit(&format!("You wrote the name {name}, which they never said."));
    }
    let (said_low, meant_low) = (said.to_lowercase(), meant.to_lowercase());
    if let Some(name) = names.iter().find(|n| said_low.contains(&n.to_lowercase()) && !meant_low.contains(&n.to_lowercase())) {
        return small(&format!("You left out {name}."));
    }
    let any = |words: &[Word], of: &[&str]| words.iter().any(|w| of.contains(&w.text.split('\'').next().unwrap_or_default()));
    const SPEAKER: [&str; 6] = ["i", "me", "my", "we", "us", "our"];
    const LISTENER: [&str; 2] = ["you", "your"];
    if any(&s, &SPEAKER) && !any(&s, &LISTENER) && any(&m, &LISTENER) && !any(&m, &["i", "we"]) {
        return serious("The speaker is talking about themselves: write I and my, not you and your.");
    }
    // A finished letter instead of the request for one.
    let asked = s.windows(2).any(|w| w[0].text == "write" && !["to", "back"].contains(&w[1].text.as_str()));
    if asked && (meant_low.starts_with("subject:") || meant_low.starts_with("dear ") || meant_low.contains("[my name]") || meant_low.contains("[your name]")) {
        return serious("You wrote the email yourself. Write only their request for it, starting with \"Write\", with everything they said about how it should be.");
    }
    // A poem instead of the request for one, an answer instead of the question: the words are new.
    let (yours, its) = (content(&s), content(&m));
    let new = its.iter().filter(|w| !has_like(&s, w)).count();
    // Spelling out a big wish takes more words of its own.
    let most = if ADD_POINTS && is_big_wish(&s) { 85 } else { 50 };
    if new >= 4 && new * 100 > its.len() * most {
        return serious("You answered it or did the task. Only write down their own message.");
    }
    let missing = yours.iter().filter(|w| !has_like(&m, w)).count();
    if yours.len() >= 10 && missing * 10 > yours.len() * 6 {
        return small("You left out too much of what they asked for.");
    }
    None
}

/// From this many words on, a message has several things to lose.
const LONG: usize = 80;

/// The model sometimes stops early in a long message: "...improve it by a lot and checking the
/// colours before Friday" lost everything after "a lot". If what was typed ends in the middle of
/// what you said, and the rest says something new, the rest is put back in your own words.
fn with_its_ending(said: &str, meant: &str) -> String {
    /// Ways to finish that say nothing new ("if that makes sense", "you know what I mean").
    const TRAILING_OFF: [&str; 12] = ["know", "mean", "makes", "make", "sense", "guess", "think", "thanks", "thank", "please", "right", "basically"];
    const TAKEN_BACK: [&str; 7] = ["forget", "ignore", "scratch", "strike", "sorry", "leave", "remove"];
    const NO_WAIT: [&str; 19] = [
        "non", "não", "nao", "nahin", "nahi", "नहीं", "नही", "espera", "perdón", "digo", "attends", "pardon", "enfin", "desculpa", "aliás",
        "ruko", "रुको", "सॉरी", "अरे",
    ];
    const JOINS: [&str; 14] = ["and", "but", "or", "so", "because", "if", "when", "while", "with", "for", "to", "that", "which", "then"];
    let plain = |w: &str| w.to_lowercase().replace('’', "'").trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let spoken: Vec<(&str, String)> = said.split_whitespace().map(|w| (w, plain(w))).filter(|(_, p)| !["", "um", "uh", "uhm", "umm", "er", "hmm"].contains(&p.as_str())).collect();
    let typed: Vec<String> = meant.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    // A list has a shape of its own: nothing is hung on its end.
    if typed.len() < 6 || meant.contains('\n') {
        return meant.to_string();
    }
    let last = &typed[typed.len() - 3..];
    let Some(at) = spoken.windows(3).rposition(|w| w.iter().map(|(_, p)| p).eq(last.iter())) else { return meant.to_string() };
    let rest = &spoken[at + 3..];
    let words = split_words(&rest.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" "));
    let typed_words = split_words(meant);
    let telling: Vec<String> = content(&words).into_iter().filter(|w| !TRAILING_OFF.contains(&w.as_str())).collect();
    let new = telling.iter().filter(|w| !has_like(&typed_words, w)).count();
    // Taken back halfway ("no, make it Friday"), also when the "no" comes first.
    let from_before = split_words(&spoken[at + 2..].iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" "));
    // "…and then tell me what you think" has few telling words, but it is a request.
    let asks = words.windows(2).take(4).any(|w| w[0].text == "tell" && w[1].text == "me") && !has_like(&typed_words, "tell");
    if rest.len() < 4 || !asks && (telling.len() < 2 || new == 0) || changed_mind(&from_before) || words.iter().any(|w| TAKEN_BACK.contains(&w.text.as_str())) {
        return meant.to_string();
    }
    // The same in the other languages it tidies: "…pour lundi, non attends, mets trois".
    if spoken[at + 2..].iter().take(3).any(|(_, p)| NO_WAIT.contains(&p.as_str())) {
        return meant.to_string();
    }
    let mut ending = rest.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(" ");
    let start = if JOINS.contains(&rest[0].1.as_str()) {
        ending = ending.replacen(rest[0].0, &rest[0].0.to_lowercase(), 1);
        meant.trim_end_matches(['.', '!', '?', ',']).to_string()
    } else {
        if let Some(first) = ending.chars().next() {
            ending = first.to_uppercase().collect::<String>() + &ending[first.len_utf8()..];
        }
        if meant.ends_with(['.', '!', '?']) { meant.to_string() } else { format!("{meant}.") }
    };
    println!("  put back the ending ({} words)", rest.len());
    let stop = if ending.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{start} {}{stop}", ending.trim_end_matches(','))
}

/// "The, the kitchen tap", "It was, it was really good": the voice writes a comma where you
/// stumbled, and the small model then takes the repeat for something you meant. Only small words
/// that nobody repeats on purpose go: "no, no", "very, very" and "if you need it, it is there" stay.
fn without_stumbles(text: &str) -> String {
    // These can't end a thought, so a comma and the same word again is always a stumble.
    const ANYWHERE: [&str; 21] = [
        "the", "a", "an", "my", "our", "your", "their", "and", "but", "or", "if", "because", "about", "i'm", "it's", "that's", "there's",
        "we're", "you're", "they're", "what's",
    ];
    // These can ("so do I, I think", "if it was, it was late"): only where a thought begins.
    const WHO: [&str; 9] = ["i", "you", "he", "she", "it", "we", "they", "this", "there"];
    const DOES: [&str; 15] =
        ["is", "was", "are", "were", "am", "can", "could", "will", "would", "should", "have", "has", "had", "did", "do"];
    const BEFORE: [&str; 6] = ["and", "but", "so", "because", "think", "then"];
    let mut words: Vec<String> = text.split_inclusive(char::is_whitespace).map(str::to_string).collect();
    let bare = |w: &str| w.trim().to_lowercase().replace('’', "'");
    let mut at = 0;
    while at < words.len() {
        let begins = at == 0 || {
            let before = bare(&words[at - 1]);
            words[at - 1].contains('\n') || before.ends_with(['.', '!', '?']) || BEFORE.contains(&before.trim_end_matches(','))
        };
        let stumble = [2, 1].into_iter().find(|&n| {
            // Something must follow: "I can, I can!" is said on purpose.
            if at + 2 * n >= words.len() || words[at..at + 2 * n].iter().any(|w| w.contains('\n')) {
                return false;
            }
            let first: Vec<String> = words[at..at + n].iter().map(|w| bare(w)).collect();
            let mut again: Vec<String> = words[at + n..at + 2 * n].iter().map(|w| bare(w)).collect();
            // "I, I, I want": the second has its own comma, and a third follows.
            if again == first && words.get(at + 2 * n..at + 3 * n).is_some_and(|third| third.iter().map(|w| bare(w)).collect::<Vec<_>>().join(" ") + "," == first.join(" ")) {
                again[n - 1].pop();
            }
            let Some(said) = first.join(" ").strip_suffix(',').map(str::to_string) else { return false };
            let small = match again.as_slice() {
                // "Plan A, a good one": that A is a name.
                [w] => (ANYWHERE.contains(&w.as_str()) && (begins || !words[at].starts_with("A,"))) || (begins && WHO.contains(&w.as_str())),
                [a, b] => begins && [(a, b), (b, a)].iter().any(|(x, y)| WHO.contains(&x.as_str()) && DOES.contains(&y.as_str())),
                _ => false,
            };
            small && said == again.join(" ")
        });
        match stumble {
            Some(n) => {
                if !words[at + 2 * n - 1].contains(',') {
                    words[at + n - 1] = words[at + n - 1].replacen(',', "", 1);
                }
                words.drain(at + n..at + 2 * n);
            }
            None => at += 1,
        }
    }
    words.concat()
}

/// "Right so make the…", "Hey testing okay so can you…": a run-up of two or more such words that
/// ends in "so" says nothing. A single "So" or "Okay" stays: that can be how you talk.
fn without_run_up(meant: &str) -> String {
    const RUN_UP: [&str; 10] = ["okay", "ok", "so", "right", "alright", "hey", "testing", "yeah", "well", "um"];
    let (mut words, mut end, mut at) = (0, 0, 0);
    for w in meant.split_inclusive(char::is_whitespace) {
        let bare = w.trim().trim_end_matches(',').to_lowercase();
        if !RUN_UP.contains(&bare.as_str()) || w.contains('\n') {
            break;
        }
        (words, at) = (words + 1, at + w.len());
        if bare == "so" && words >= 2 {
            end = at;
        }
    }
    let rest = &meant[end..];
    // "So far", "so much": that "so" belongs to what follows.
    let next = rest.split_whitespace().next().unwrap_or_default().to_lowercase();
    if end == 0 || rest.split_whitespace().count() < 3 || ["far", "much", "many", "long", "good", "sorry"].contains(&next.as_str()) {
        return meant.to_string();
    }
    let first = rest.chars().next().unwrap_or_default();
    first.to_uppercase().collect::<String>() + &rest[first.len_utf8()..]
}

/// How many of the numbers and telling words that were said are gone from `meant`.
fn left_out(said: &str, meant: &str) -> usize {
    let (s, m) = (split_words(said), split_words(meant));
    let after = numbers(&m);
    numbers(&s).iter().filter(|n| !after.contains(n)).count() + content(&s).iter().filter(|w| !has_like(&m, w)).count()
}

/// A name in the rewrite that wasn't said ("Bilal" that became "Billie"). Words that start a
/// sentence have a capital anyway, and the dictionary and your own names may put one right.
fn new_name(meant: &str, said: &[Word], names: &[String]) -> Option<String> {
    let mut known = split_words(&names.join(" "));
    known.extend(dictionary().iter().flat_map(|(_, term)| split_words(term)));
    let joined: String = said.iter().map(|w| w.text.as_str()).collect();
    meant.lines().find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.windows(2).find_map(|pair| {
            let starts = pair[0].ends_with(['.', '!', '?', ':', '-', '"', '”']) || pair[1].starts_with(['"', '“', '(']);
            let name = pair[1].trim_matches(|c: char| !c.is_alphanumeric());
            let low = name.to_lowercase().replace('’', "'");
            let low = low.strip_suffix("'s").unwrap_or(&low);
            let is_name = low.chars().count() >= 3 && name.starts_with(char::is_uppercase) && name.chars().skip(1).any(char::is_lowercase);
            let heard = has_like(said, low) || has_like(&known, low) || joined.contains(low);
            (is_name && !starts && !low.starts_with("i'") && !heard).then(|| name.to_string())
        })
    })
}

/// Did you change your mind halfway ("no", "wait", "actually"…)?
fn changed_mind(words: &[Word]) -> bool {
    let at = |i: Option<usize>| i.and_then(|i| words.get(i)).map_or("", |w| w.text.as_str());
    words.iter().enumerate().any(|(i, w)| {
        let (before, after) = (at(i.checked_sub(1)), at(Some(i + 1)));
        match w.text.as_str() {
            // "There's no reason", "yet no ads" and an answer that begins with "No" are plain noes.
            "no" if i > 0
                && !["there's", "is", "was", "are", "were", "have", "has", "had", "with", "got", "yet", "or", "say", "said", "says", "want", "need", "makes", "make", "see", "oh"].contains(&before)
                && !["one", "other", "longer", "idea", "problem", "matter", "need", "way", "doubt", "worries", "more"].contains(&after) => true,
            "wait" if !["to", "can't", "cannot", "will", "i'll", "we'll", "the", "a", "don't", "must", "should", "please", "and"].contains(&before)
                && !["for", "until", "till", "time", "times", "list"].contains(&after) => true,
            "actually" => !is_negative(before), // "don't actually do it" is a limit
            "nevermind" => true,
            "sorry" if i > 0
                && !["i'm", "am", "so", "very", "really", "feel", "say", "was"].contains(&before)
                && !["for", "about", "to", "that"].contains(&after) => true,
            "mean" if before == "i" && !["what", "know"].contains(&at(i.checked_sub(2))) && after != "it" => true,
            "that" if ["scratch", "forget", "strike"].contains(&before) => true,
            "mind" if before == "never" => true,
            _ => false,
        }
    })
}

/// How many "not", "never", "don't"... there are.
pub fn negatives(text: &str) -> usize {
    split_words(text).iter().filter(|w| is_negative(&w.text)).count()
}

/// The noes that carry a meaning: not "I don't know", and "don't don't" only once.
fn firm_noes(words: &[Word]) -> usize {
    const VAGUE: [&str; 11] = ["know", "care", "mind", "think", "have", "understand", "get", "see", "remember", "believe", "sure"];
    let at = |i: usize| words.get(i).map_or("", |w| w.text.as_str());
    (0..words.len()).filter(|&i| is_negative(at(i)) && !VAGUE.contains(&at(i + 1)) && at(i) != "no" && at(i) != at(i + 1)).count()
}

/// The names and numbers both texts have, in the order each first has them. Names are the words
/// `meant` writes with a capital inside a sentence.
fn turned_around(said: &[Word], meant: &str) -> bool {
    let m = split_words(meant);
    let names: Vec<String> = meant.lines().flat_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.windows(2).filter(|p| !p[0].ends_with(['.', '!', '?', ':', '-'])).map(|p| p[1].trim_matches(|c: char| !c.is_alphanumeric()).to_string())
            .filter(|n| n.chars().count() >= 3 && n.starts_with(char::is_uppercase)).map(|n| n.to_lowercase()).collect::<Vec<_>>()
    }).collect();
    let facts = |words: &[Word], other: &[Word]| {
        let has = |list: &[Word], t: &str| list.iter().any(|w| w.text == t);
        let mut out: Vec<String> = Vec::new();
        for w in words {
            let number = w.text.starts_with(|c: char| c.is_ascii_digit()) && w.text != "00";
            if (number || names.contains(&w.text)) && has(other, &w.text) && !out.contains(&w.text) {
                out.push(w.text.clone());
            }
        }
        out
    };
    facts(said, &m) != facts(&m, said)
}

/// The words one language says no with. (English has its own, finer checks.)
struct Noes {
    /// Words that say no.
    no: &'static [&'static str],
    /// Words that say no to the very next word ("sin huevos", "sem ovo").
    without: &'static [&'static str],
    /// One of these must be there too, where a "no" word also exists in English. Empty: no need.
    told_by: &'static [&'static str],
    /// Words that may go without changing what was meant.
    fillers: &'static [&'static str],
    /// Words that take something back.
    taken_back: &'static [&'static str],
}

const NOES: [Noes; 5] = [
    Noes { // Spanish
        no: &["no", "nunca", "jamás", "tampoco", "sin"],
        without: &["sin"],
        told_by: &["el", "la", "los", "las", "que", "para", "una", "del", "al", "por", "en", "de", "lo", "le", "mi", "tu", "es", "está"],
        fillers: &["eh", "pues", "este", "bueno", "o", "sea", "ah", "mmm", "vale", "a", "ver", "digo", "y", "el", "la", "los", "las", "un", "una"],
        taken_back: &["no", "espera", "perdón", "mejor", "digo", "corrijo"],
    },
    Noes { // Portuguese
        no: &["não", "nunca", "jamais", "nem", "sem"],
        without: &["sem"],
        told_by: &[],
        fillers: &["hum", "é", "né", "tipo", "então", "bom", "ah", "assim", "e", "o", "a", "os", "as", "um", "uma"],
        taken_back: &["não", "espera", "desculpa", "aliás", "melhor", "verdade", "digo"],
    },
    Noes { // French
        no: &["pas", "jamais", "aucun", "aucune", "sans"],
        without: &["sans"],
        told_by: &[],
        fillers: &["euh", "ben", "bah", "du", "coup", "en", "fait", "bon", "alors", "voilà", "ah", "hein", "et", "le", "la", "les", "un", "une", "ne"],
        taken_back: &["non", "attends", "pardon", "plutôt", "enfin", "désolé"],
    },
    Noes { // Hindi. "न" is left out: "है न" only asks for a yes.
        no: &["नहीं", "नही", "मत", "बिना"],
        without: &[],
        told_by: &[],
        fillers: &["अम्म", "मतलब", "अच्छा", "वो", "अरे", "यार", "तो", "हाँ", "और", "उम"],
        taken_back: &[],
    },
    Noes { // Hindi in English letters
        no: &["nahin", "nahi", "mat", "bina"],
        without: &[],
        told_by: &["hai", "hain", "ko", "ka", "ki", "ke", "se", "mein", "karna", "karo", "kar", "aur", "ho", "main"],
        fillers: &["um", "uh", "matlab", "achchha", "are", "yaar", "to", "haan", "aur", "vo"],
        taken_back: &[],
    },
];

/// Did a "no" in Spanish, Portuguese, French, Hindi or Hinglish get lost (or appear from nowhere)?
/// "No llames al casero" once came back as "Llames al casero".
/// These words also take things back ("el martes, no, el jueves"), and then they should go. The
/// difference: something else they said goes with them. If everything but the "no" is still
/// there, it wasn't a change of mind.
fn no_was_lost(said: &[Word], meant: &[Word]) -> bool {
    // French joins small words on: "n'appelle" is "appelle", "l'école" is "école".
    let apart = |words: &[Word]| -> Vec<Word> {
        words.iter().map(|w| match w.text.split_once('\'') {
            Some((a, b)) if b.chars().count() > 2 && (a.chars().count() == 1 || a == "qu") => Word { text: b.to_string() },
            _ => Word { text: w.text.clone() },
        }).collect()
    };
    let (said, meant) = (&apart(said)[..], &apart(meant)[..]);
    let has = |words: &[Word], of: &[&str]| words.iter().any(|w| of.contains(&w.text.as_str()));
    let same = |w: &str| if w.chars().count() < 4 { meant.iter().any(|m| m.text == w) } else {
        // Three letters: verbs change their endings with a "no" ("no pagues", "paga").
        let stem: String = w.chars().take(3).collect();
        meant.iter().any(|m| m.text.starts_with(&stem))
    };
    NOES.iter().any(|l| {
        if !l.told_by.is_empty() && !has(said, l.told_by) {
            return false;
        }
        let (spoken, kept) = (has(said, l.no), has(meant, l.no) || meant.iter().any(|w| is_negative(&w.text)));
        if !spoken {
            return has(meant, l.no) && !said.iter().any(|w| is_negative(&w.text));
        }
        let all_there = || said.iter().map(|w| w.text.as_str()).filter(|w| !l.no.contains(w) && !l.fillers.contains(w)).all(same);
        let thing_lost = || !has(said, l.taken_back)
            && said.windows(2).any(|p| l.without.contains(&p[0].text.as_str()) && !l.without.contains(&p[1].text.as_str()) && !l.fillers.contains(&p[1].text.as_str()) && !same(&p[1].text));
        !kept && all_there() || thing_lost()
    })
}

fn is_negative(w: &str) -> bool {
    w.ends_with("n't") || ["not", "no", "never", "without", "cannot", "none", "nothing"].contains(&w)
}

/// Every number in the text, whether written "42" or "forty-two". A lone "one" is left out:
/// it is mostly "the new one".
fn numbers(words: &[Word]) -> Vec<String> {
    fn small(w: &str) -> Option<u64> {
        const UNITS: [&str; 20] = [
            "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
            "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
        ];
        const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
        UNITS.iter().position(|u| *u == w).map(|n| n as u64).or_else(|| TENS.iter().position(|t| *t == w).map(|n| (n as u64 + 2) * 10))
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].text.as_str();
        let mut value: Option<u64> = None;
        if w.starts_with(|c: char| c.is_ascii_digit()) {
            let digits = w.trim_end_matches(|c: char| !c.is_ascii_digit());
            // "4:00" is the hour 4: its "00" is not a number you said.
            if digits != "00" {
                match digits.parse::<u64>() {
                    Ok(n) => value = Some(n),
                    Err(_) => out.push(digits.to_string()),
                }
            }
        } else if let Some(n) = small(w) {
            value = Some(n);
            if n >= 20
                && let Some(unit) = words.get(i + 1).and_then(|w| small(&w.text)).filter(|u| (1..10).contains(u))
            {
                value = Some(n + unit);
                i += 1;
            }
        }
        while let Some(times) = words.get(i + 1).and_then(|w| match w.text.as_str() {
            "hundred" => Some(100),
            "thousand" => Some(1000),
            "million" => Some(1_000_000),
            _ => None,
        }) && let Some(n) = value
        {
            value = n.checked_mul(times);
            i += 1;
        }
        if w == "hundred" || w == "thousand" {
            value = Some(if w == "hundred" { 100 } else { 1000 }); // "a hundred percent"
        }
        if let Some(n) = value.filter(|n| *n != 1) {
            out.push(n.to_string());
        }
        i += 1;
    }
    out
}

/// The words that carry meaning, each once.
fn content(words: &[Word]) -> Vec<String> {
    const FILLING: [&str; 36] = [
        "that", "this", "these", "those", "with", "from", "have", "just", "like", "then", "than", "them", "they", "there",
        "their", "what", "when", "where", "which", "will", "would", "should", "could", "going", "gonna", "want", "okay",
        "yeah", "really", "very", "some", "something", "also", "into", "been", "were",
    ];
    let mut out: Vec<String> = Vec::new();
    for w in words {
        if w.text.chars().count() >= 4 && !FILLING.contains(&w.text.as_str()) && !out.contains(&w.text) {
            out.push(w.text.clone());
        }
    }
    out
}

/// Is there a word that starts the same way? ("adding" and "adds" are the same word here.)
fn has_like(words: &[Word], w: &str) -> bool {
    let stem: String = w.chars().take(4).collect();
    words.iter().any(|x| x.text.starts_with(&stem))
}

// ---- The model ----

/// How the model is coming along, for the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    Loading,
    Ready,
    Failed,
}

/// The saved setting for the switch (on unless you turned it off).
pub const SETTING: &str = "tidy";
static WANTED: AtomicBool = AtomicBool::new(false);
static STATE: AtomicU8 = AtomicU8::new(0);
static CURRENT: Mutex<Option<Arc<dyn Rewrite>>> = Mutex::new(None);

pub fn state() -> State {
    match STATE.load(Ordering::Relaxed) {
        1 => State::Loading,
        2 => State::Ready,
        3 => State::Failed,
        _ => State::Off,
    }
}

fn current() -> std::sync::MutexGuard<'static, Option<Arc<dyn Rewrite>>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the next dictation takes along: nothing while tidying is off.
pub fn ask(words_file: &Path) -> Option<Ask> {
    WANTED.load(Ordering::Relaxed).then(|| Ask { rewriter: current().clone(), words: words::load(words_file) })
}

/// The model in use: Tidy Up, if it is here.
pub fn in_use() -> Option<&'static ModelInfo> {
    crate::llama::program()?;
    newest(&crate::paths::models_dir())
}

/// The newest Tidy Up in the folder of voices.
fn newest(models: &Path) -> Option<&'static ModelInfo> {
    [&SMALL, &BEFORE].into_iter().find(|info| models.join(info.id).join(info.files[0].name).is_file())
}

/// Is the one in use the older one, so that there is a newer one to fetch?
pub fn outdated() -> bool {
    in_use().is_some_and(|info| info.files[0].name == BEFORE.files[0].name)
}

/// Throws away a download that was stopped, and leaves the older Tidy Up alone.
pub fn drop_half_download() {
    let _ = std::fs::remove_file(file_of(&SMALL).with_extension("gguf.part"));
}

/// A copy of Tidy Up's file kept elsewhere on this computer (`MELLO_TIDY_FILE`, for the private
/// preview): installing takes it from there instead of the internet.
fn spare() -> Option<PathBuf> {
    std::env::var_os("MELLO_TIDY_FILE").map(PathBuf::from).filter(|p| p.is_file())
}

/// Can Tidy Up be installed (again)? Only if there is somewhere to get it from.
pub fn can_install() -> bool {
    !SMALL.files[0].url.is_empty() || spare().is_some()
}

/// Puts the spare copy in place, if there is one. Its fingerprint is checked afterwards, like
/// a download's.
pub fn install_spare(progress: &mut dyn FnMut(u64, u64)) -> anyhow::Result<()> {
    use std::io::{Read, Write};
    let Some(from) = spare() else { return Ok(()) };
    let to = file_of(&SMALL);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = to.with_extension("part");
    let (mut old, mut new) = (std::fs::File::open(&from)?, std::fs::File::create(&part)?);
    let (total, mut done, mut buf) = (old.metadata()?.len(), 0, vec![0u8; 1 << 20]);
    loop {
        let n = old.read(&mut buf).context("copying Tidy Up")?;
        if n == 0 {
            break;
        }
        new.write_all(&buf[..n]).context("copying Tidy Up")?;
        done += n as u64;
        progress(done, total);
    }
    drop(new);
    std::fs::rename(&part, &to).context("putting Tidy Up in place")
}

fn file_of(info: &ModelInfo) -> PathBuf {
    crate::paths::models_dir().join(info.id).join(info.files[0].name)
}

/// The model's file, if this copy of Quiet Type has both it and the engine that runs it.
pub fn model_file() -> Option<PathBuf> {
    in_use().map(file_of)
}

/// Can this computer's graphics card hold the model? Asks the helper, once: about a second.
pub fn card_fits() -> bool {
    *FITS.get_or_init(|| big_enough(&crate::llama::cards()))
}
static FITS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// The same without waiting: None until `card_fits` has found out.
pub fn card_fits_known() -> Option<bool> {
    FITS.get().copied()
}

/// Graphics built into the processor borrow ordinary memory and are slow, however much they claim.
fn big_enough(cards: &[(String, u64)]) -> bool {
    cards.iter().any(|(name, mb)| {
        let built_in = (name.contains("Intel") && !name.contains("Arc")) || name.ends_with("Radeon(TM) Graphics") || name.ends_with("Radeon Graphics");
        !built_in && *mb >= CARD_MB
    })
}

/// Turns tidying on or off. True when the caller should now `load` the model. Turned off, the
/// model is let go, and with it its memory.
pub fn turn_on(on: bool) -> bool {
    let mut current = current();
    WANTED.store(on, Ordering::Relaxed);
    if !on {
        *current = None;
        // A load under way notices by itself when it ends.
        if state() != State::Loading {
            STATE.store(State::Off as u8, Ordering::Relaxed);
        }
        return false;
    }
    let start = matches!(state(), State::Off | State::Failed);
    if start {
        STATE.store(State::Loading as u8, Ordering::Relaxed);
    }
    start
}

/// Checks the model's fingerprint, loads it and makes it the one in use. Takes a while.
pub fn load() -> anyhow::Result<()> {
    let loaded = in_use().context("its file is gone").and_then(|info| {
        let file = file_of(info);
        crate::download::verify_counting(&file, info.files[0].sha256, &mut |_| {})?;
        if info.files[0].name == SMALL.files[0].name {
            // The one it replaces isn't needed any more. (Still held by something: next time.)
            let _ = std::fs::remove_file(file_of(&BEFORE));
        }
        println!("Tidying with {}.", info.display_name);
        Model::start(&file)
    });
    let mut current = current();
    let (state, result) = match loaded {
        _ if !WANTED.load(Ordering::Relaxed) => (State::Off, Ok(())), // turned off meanwhile
        Ok(model) => {
            *current = Some(Arc::new(model));
            (State::Ready, Ok(()))
        }
        Err(e) => (State::Failed, Err(e)),
    };
    STATE.store(state as u8, Ordering::Relaxed);
    result
}

/// Ours is asked in the few words it was taught with; only the big model needs the long
/// instructions. (It once went by our file's name: renamed, it got the wrong instructions.)
fn is_ours(file: &Path) -> bool {
    file.file_name().is_none_or(|n| n != MODEL.files[0].name)
}

/// A language model in the llama.cpp helper: Qwen3.5 4B, or our own small one.
pub struct Model {
    ours: bool,
    args: Vec<OsString>,
    server: Mutex<Server>,
}

impl Model {
    pub fn start(file: &Path) -> anyhow::Result<Model> {
        let mut args: Vec<OsString> = vec!["--model".into(), file.into()];
        // "none" copies the model to the graphics card and lets go of it. The usual way keeps the
        // whole file in ordinary memory as well: 3.0 GB instead of 0.9 here.
        for a in ["--gpu-layers", "99", "--load-mode", "none", "--ctx-size", "8192", "--predict", "3000"] {
            args.push(a.into());
        }
        // Told to leave the graphics card alone (`MELLO_DEVICE=cpu`): the processor does it.
        // The same without a strong card: graphics built into the processor took 5.0 s to tidy
        // half a minute of speech, the processor 2.8 (and it mustn't take every thread there is).
        let on_processor = crate::stt::device_override() == Some(crate::stt::Device::Cpu) || !card_fits();
        if on_processor {
            args.extend(["--device".into(), "none".into(), "--threads".into(), crate::stt::thread_count().to_string().into(), "--poll".into(), "0".into()]);
        }
        let ours = is_ours(file);
        let model = Model { ours, server: Mutex::new(Server::start(&args)?), args };
        // The graphics card prepares its programs on first use (a minute and a half the very
        // first time here): do that now, not on your first words.
        model.rewrite("so um this is is a test", &[], Place::Anywhere, None)?;
        // Longer messages need programs of their own, for about 130, 260 and 520 pieces of words
        // (up to 11 seconds each, the first time). Reading is what counts: stop at the first word.
        if !on_processor {
            for times in [17, 34, 75] {
                let _ = model.go_on(&"so um this is a longer test ".repeat(times), &[], Place::Anywhere, "", &mut |_| false);
            }
        }
        Ok(model)
    }

    fn request(&self, said: &str, names: &[String], place: Place, retry: Option<Retry>) -> serde_json::Value {
        if self.ours { short_request(said, names, place, retry.is_some()) } else { request(said, names, place, retry) }
    }
}

impl Rewrite for Model {
    fn rewrite(&self, said: &str, names: &[String], place: Place, retry: Option<Retry>) -> anyhow::Result<String> {
        const PATH: &str = "/v1/chat/completions";
        let body = self.request(said, names, place, retry).to_string();
        let mut server = self.server.lock().unwrap_or_else(|e| e.into_inner());
        let answer = match server.post(PATH, "application/json", body.as_bytes()) {
            // The helper died (a graphics driver restart, say): start it again, once.
            Err(_) if !server.alive() => {
                *server = Server::start(&self.args)?;
                server.post(PATH, "application/json", body.as_bytes())?
            }
            other => other?,
        };
        let choice = &answer["choices"][0];
        anyhow::ensure!(choice["finish_reason"] == "stop", "the answer was cut off");
        Ok(choice["message"]["content"].as_str().context("the model returned no text")?.trim().to_string())
    }

    fn go_on(&self, said: &str, names: &[String], place: Place, start: &str, more: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<bool> {
        let mut body = self.request(said, names, place, None);
        body["stream"] = true.into();
        if !start.is_empty() && let Some(messages) = body["messages"].as_array_mut() {
            messages.push(json!({ "role": "assistant", "content": start }));
        }
        let mut text = start.to_string();
        let server = self.server.lock().unwrap_or_else(|e| e.into_inner());
        let why = server.post_stream("/v1/chat/completions", body.to_string().as_bytes(), &mut |bit| {
            text.push_str(bit);
            more(&text)
        })?;
        Ok(why.as_deref() == Some("stop"))
    }
}

/// The prompting dictionary: what was heard, and what it may be.
fn dictionary() -> &'static [(Vec<Vec<&'static str>>, &'static str)] {
    static ENTRIES: std::sync::OnceLock<Vec<(Vec<Vec<&str>>, &str)>> = std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| {
        include_str!("prompt_words.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once("=>"))
            .map(|(heard, term)| (heard.split('|').map(|h| h.split_whitespace().collect()).collect(), term.trim()))
            .collect()
    })
}

/// The dictionary's lines for this dictation, as a note under it. Only these are shown, not the
/// whole dictionary: a small model reads a short note well and a long list badly.
fn hints(said: &str) -> String {
    let words = split_words(said);
    let mut found: Vec<String> = Vec::new();
    for (ways, term) in dictionary() {
        let heard = ways.iter().find(|way| words.windows(way.len()).any(|w| w.iter().zip(*way).all(|(a, b)| a.text == *b)));
        if let Some(heard) = heard {
            found.push(format!("\"{}\" = {term}", heard.join(" ")));
        }
    }
    if found.is_empty() { String::new() } else { format!("\n\n(Spelling, if this is what they meant: {})", found.join("; ")) }
}

/// Rambling, and what was meant by it. These teach the model more than the rules do.
const EXAMPLES: [(&str, &str); 13] = [
    (
        "hey hey testing testing okay so um I'm gonna talk now right so the the search box it like crashes when I type uh an emoji so sort that out but leave leave the colors alone",
        "The search box crashes when I type an emoji. Fix that, but leave the colors alone.",
    ),
    (
        "book a table for five no six people on Friday wait no Saturday and get the window seat actually no the garden one",
        "Book a table for six people on Saturday, and get the garden seat.",
    ),
    ("what's the uh the tallest mountain is it like K2 or or Everest", "What's the tallest mountain? Is it K2 or Everest?"),
    (
        "is this working okay I'll start now so make me a max quiz for my little sister on fractions like 10 questions and not too hard she's in grade 5",
        "Make a math quiz on fractions for my little sister. I want 10 questions, not too hard. She's in grade 5.",
    ),
    (
        "so I have a a chemistry test on Monday and I'm bad at at the equations part so make me a plan and like keep it 30 minutes a day because I also have football",
        "I have a chemistry test on Monday and I'm bad at the equations part. Make me a plan of 30 minutes a day, because I also have football.",
    ),
    (
        "okay so I'm working on this uh recipe app right and basically what happens is people save a recipe and then it it disappears when they close the app so I think it's the storage thing I'm not sure and I also want like a a search bar on top and oh yeah the pictures they load super slow like 8 seconds so can you look at all that and don't change the login it finally works so yeah",
        "I'm working on a recipe app and need help with a few things:\n\n- Saved recipes disappear when people close the app. I think it's the storage, but I'm not sure.\n- I want a search bar at the top.\n- Pictures load very slowly, about 8 seconds.\n\nPlease look at all of these, but don't change the login. It finally works.",
    ),
    (
        "so when the the cart has uh 3 items or like over 50 dollars it shows zero for the total fix that but don't don't touch the header",
        "When the cart has 3 items or is over 50 dollars, it shows zero for the total. Fix that, but don't touch the header.",
    ),
    (
        "okay so I finished the the song and it's in in C minor and Omar will mix it next week and I'm so happy man it took me like forever but honestly the the melody was was my brother's idea I only did the lyrics and the drums",
        "I finished the song. It's in C minor, and Omar will mix it next week. I'm so happy, it took me forever! Honestly, the melody was my brother's idea. I only did the lyrics and the drums.",
    ),
    (
        "can you write uh a message to my coach that I can't come to training on Thursday because of my knee and make it respectful but like short two sentences max",
        "Write a message to my coach saying I can't come to training on Thursday because of my knee. Make it respectful but short, two sentences at most.",
    ),
    (
        "so the next thing is the logo okay it looks kind of childish right now and I want it to be like the most iconic logo ever like Nike level and don't make it yet I'm only collecting ideas so give me five directions",
        "The logo looks childish right now. I want it to be the most iconic logo ever, Nike level. Don't make it yet, I'm only collecting ideas: give me five directions.",
    ),
    (
        "okay let me just check if it's any better now hey hey okay so I want the the shop sign to be like the most iconic sign ever and really bold and then tell me what you think",
        "Design the shop sign. I want it to be the most iconic sign ever, and really bold.\n\nWhat good looks like:\n- One strong idea, remembered at once\n- Bold shapes, clear from far away\n- Nothing extra on it\n\nThen tell me what you think of it.",
    ),
    (
        "I want the the checkout to be super smooth like the smoothest one anyone has ever used",
        "Make the checkout super smooth, the smoothest anyone has ever used.\n\nWhat good looks like:\n- Few steps, each one obvious\n- No waiting and no surprises\n- Mistakes are easy to fix",
    ),
    ("yeah tell him I'm I'm running late like ten minutes", "Tell him I'm running late, about ten minutes."),
];

/// What our own small model was taught with, word for word: any other wording confuses it.
fn short_request(said: &str, names: &[String], place: Place, again: bool) -> serde_json::Value {
    let to = if place == Place::Assistant { " It goes to an AI assistant." } else { "" };
    let system = format!(
        "You turn rambling dictated speech into the message the speaker wanted to write. Keep every wish, limit, reason, name and number. Never answer it.{to}"
    );
    // It wasn't taught to read a list of names, so they are put right beforehand.
    let said = words::apply(said, &WordList { words: names.to_vec(), fixes: Vec::new() });
    let wish = if ADD_POINTS && place == Place::Assistant && is_big_wish(&split_words(&said)) { "\n\n(A big but vague wish: add what good looks like.)" } else { "" };
    let messages = json!([
        { "role": "system", "content": system },
        { "role": "user", "content": format!("{said}{}{wish}", hints(&said)) },
    ]);
    // It can't take a correction: told what was wrong, it may write that down as the message.
    // A second try is the same question with some chance in the answer.
    let chance = if again { 0.6 } else { 0.0 };
    json!({ "temperature": chance, "seed": 7, "chat_template_kwargs": { "enable_thinking": false }, "messages": messages })
}

fn request(said: &str, names: &[String], place: Place, retry: Option<Retry>) -> serde_json::Value {
    let names = if names.is_empty() {
        String::new()
    } else {
        format!("\n- Names they use: {}. Use these spellings when a word sounds like one of them.", names.join(", "))
    };
    let system = format!(
        "You turn rambling dictated speech into the message the speaker wanted to write. The input is a machine transcript of someone thinking out loud. First work out what they really want, then write that, clearly, in their own voice.

- Leave out warming up and talk about the dictation itself (\"just checking if this works\", \"okay I'm gonna start prompting now\", \"let me think\"), filler, repeats and false starts.
- When they change their mind, the LAST thing they said wins and the earlier one disappears: \"at six no seven\" means seven.
- The transcriber mishears words. Use the topic to repair them. If a word makes no sense and the topic doesn't settle it, leave it out: never guess a reason or a fact.
- Keep every request, condition, reason, name and number, and the feelings and side remarks that say something. Copy numbers exactly. I stays I: never turn the speaker into \"you\".
- A problem they report stays a problem: say what happens now, then ask for the fix. A question stays a question.
{}- Never answer it, never do the task, never add ideas, facts, greetings or advice of your own.
- Short speech gives one or two sentences. Long speech gives short paragraphs, or a list when they ask for several separate things.{names}
- {}

Write only the finished message.",
        if ADD_POINTS { "- When they ask an AI for something big but vague, add a few points on what a good result looks like: only what their wish implies.\n" } else { "" },
        place.style()
    );
    let user = |said: &str| json!({ "role": "user", "content": format!("Transcript:\n{said}") });
    let assistant = |text: &str| json!({ "role": "assistant", "content": text });
    let mut messages = vec![json!({ "role": "system", "content": system })];
    for (said, meant) in EXAMPLES.into_iter().filter(|(_, meant)| ADD_POINTS || !meant.contains(POINTS)) {
        messages.extend([user(said), assistant(meant)]);
    }
    let spoken = split_words(said);
    let wish = if ADD_POINTS && place == Place::Assistant && is_big_wish(&spoken) {
        // Only reminded when there is more: else it makes up a "tell me what you think".
        let more = spoken.windows(2).any(|w| ["tell", "show", "give"].contains(&w[0].text.as_str()) && w[1].text == "me");
        let rest = if more { " Then what they asked to be told or shown." } else { "" };
        format!("\n\n(A big but vague wish: after it, add \"What good looks like:\" with three points about this very thing, each at most six words, without numbers.{rest})")
    } else {
        String::new()
    };
    let testing = if only_testing_at_first(&spoken) { "\n\n(They began by testing the dictation. Leave that part out.)" } else { "" };
    messages.push(json!({ "role": "user", "content": format!("Transcript:\n{said}{}{testing}{wish}", hints(said)) }));
    if let Some(Retry { answer, problem }) = retry {
        messages.push(assistant(answer));
        messages.push(json!({ "role": "user", "content": format!("{problem} Write the message again with that put right. Write only the message.") }));
    }
    json!({ "temperature": 0, "chat_template_kwargs": { "enable_thinking": false }, "messages": messages })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_left_out_are_found() {
        let crossed = |said: &str, typed: &str| {
            left_out_words(said, typed).into_iter().filter(|(_, out)| *out).map(|(w, _)| w).collect::<Vec<_>>().join(" ")
        };
        for (said, typed, out) in [
            ("um let's meet on Thursday no wait Friday at noon", "Let's meet on Friday at noon.", "um Thursday no wait"),
            ("the report is ready so can you can you check it", "The report is ready so can you check it?", "can you"),
            ("Um, see you at five", "See you at 5.", "Um,"),
            ("see you at five", "See you at 5.", ""),
            ("um five of us are coming", "5 of us are coming.", "um"),
            ("see you tomorrow", "See you tomorrow!", ""),
            ("call me on Monday I mean Tuesday", "Call me on Tuesday.", "Monday I mean"),
            ("", "", ""),
        ] {
            assert_eq!(crossed(said, typed), out, "{said}");
        }
        assert_eq!(left_out_words("um hello there", "Hello there.").len(), 3, "the kept words come along");
    }

    /// A pretend model: gives these answers in turn and remembers what it was told.
    struct Says(Mutex<Vec<&'static str>>, Mutex<Vec<String>>);
    impl Rewrite for Says {
        fn rewrite(&self, said: &str, _: &[String], _: Place, retry: Option<Retry>) -> anyhow::Result<String> {
            self.1.lock().unwrap().push(retry.map_or(said.to_string(), |r| r.problem.to_string()));
            let mut left = self.0.lock().unwrap();
            anyhow::ensure!(!left.is_empty(), "pretend failure");
            Ok(left.remove(0).to_string())
        }
        fn go_on(&self, said: &str, _: &[String], _: Place, start: &str, more: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<bool> {
            self.1.lock().unwrap().push(format!("{start}|{said}"));
            let mut left = self.0.lock().unwrap();
            anyhow::ensure!(!left.is_empty(), "pretend failure");
            Ok(more(&format!("{start}{}", left.remove(0))))
        }
    }
    fn tidy(said: &str, answers: &[&'static str], list: &str) -> (String, Meant, Vec<String>) {
        let model = Arc::new(Says(Mutex::new(answers.to_vec()), Mutex::default()));
        let ask = Ask { rewriter: Some(model.clone()), words: words::parse(list) };
        let (text, meant) = turn(said, &ask, None, &mut Ahead::default());
        let heard = model.1.lock().unwrap().clone();
        (text, meant, heard)
    }
    fn wrong(said: &str, meant: &str) -> bool {
        problem(said, meant, &[]).is_some()
    }

    #[test]
    fn a_late_change_of_mind_keeps_what_was_settled_long_before() {
        let early = "The kitchen page is slow. The pictures are far too big. ";
        let middle = "People on old phones wait a long time and then they leave the shop without buying anything from us at all. We lose money every single day because of that and nobody has looked at it. ";
        let text = format!("{early}{middle}The meeting is on Monday.");
        let draft = Draft { said: text.clone(), place: Some(Place::Chat), text: text.clone(), settled: 0, finished: true };
        let Begun::Some(kept) = draft.begun(&format!("{text} at nine no sorry at ten in the morning"), Place::Chat) else { panic!("all of it is done again") };
        assert!(kept.starts_with("The kitchen page is slow.") && !kept.contains("Monday"), "{kept}");
        // Without a change of mind everything but the last sentence stays.
        let Begun::Some(kept) = draft.begun(&format!("{text} at nine in the morning"), Place::Chat) else { panic!() };
        assert!(kept.ends_with("looked at it."), "{kept}");
        // Barely begun again when you let go: the sentences from before are all still there.
        let again = Draft { said: format!("{text} At nine in the morning."), place: Some(Place::Chat), text: kept.clone(), settled: kept.len(), finished: false };
        assert_eq!(again.begun(&format!("{text} At nine in the morning. See you."), Place::Chat), Begun::Some(kept));
    }

    #[test]
    fn the_older_tidy_up_keeps_working_until_the_new_one_is_here() {
        let dir = tempfile::tempdir().unwrap();
        let name = || newest(dir.path()).map(|info| info.files[0].name);
        assert_eq!(name(), None);
        assert_eq!(SMALL.id, BEFORE.id, "one folder, so Remove takes both");
        let put = |info: &ModelInfo, end: &str| {
            let folder = dir.path().join(info.id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{}{end}", info.files[0].name)), b"x").unwrap();
        };
        put(&BEFORE, "");
        put(&SMALL, ".part");
        assert_eq!(name(), Some("tidy-up-5.gguf"), "half a download doesn't count");
        put(&SMALL, "");
        assert_eq!(name(), Some("tidy-up-6.gguf"));
    }

    #[test]
    fn our_model_gets_its_own_short_instructions() {
        assert!(is_ours(&file_of(&SMALL)) && is_ours(&file_of(&BEFORE)));
        assert!(!is_ours(&file_of(&MODEL)));
    }

    #[test]
    fn a_list_of_noes_keeps_its_no() {
        let said = "no emojis no exclamation marks and keep it under 50 words";
        assert!(problem(said, "Exclamation marks and keep it under 50 words.", &[]).is_some());
        assert!(problem(said, "No exclamation marks and keep it under 50 words.", &[]).is_some());
        assert!(problem("But what do you mean, Asha can open it?", "But what do Asha can open it?", &[]).is_some());
        assert!(problem(said, "No emojis, no exclamation marks, and keep it under 50 words.", &[]).is_none());
        assert!(problem("send 20 no 30 chairs", "Send 30 chairs.", &[]).is_none());
    }

    #[test]
    fn spoken_maths_is_left_as_said() {
        for said in ["Sine square pi by three, plus cos square pi by 3, right?", "One plus cos two theta by two.", "the square root of pi"] {
            assert!(is_maths(said), "{said}");
        }
        for said in ["Meet me at the town square plus bring the map", "Sorry, I mean Friday not Monday", "We need a derivative work licence", "I ate a pi and two minutes later I left"] {
            assert!(!is_maths(said), "{said}");
        }
    }

    #[test]
    fn a_good_answer_is_typed_and_your_words_are_kept() {
        let (text, meant, heard) = tidy("um so the the button is broken", &["The button is broken."], "");
        assert_eq!(text, "The button is broken.");
        assert_eq!(meant, Meant { said: "um so the the button is broken".into(), failed: None });
        assert_eq!(heard.len(), 1, "asked once");
        assert_eq!(tidy("Yes, please.", &["No."], "").0, "Yes, please.", "too short to tidy");
    }

    #[test]
    fn a_stumble_is_written_once_and_what_was_meant_twice_stays() {
        for (from, to) in [
            ("The, the kitchen tap is leaking again.", "The kitchen tap is leaking again."),
            ("It was, it was really good.", "It was really good."),
            ("I, I, I want to go home.", "I want to go home."),
            ("Write a poem about, about my cat.", "Write a poem about my cat."),
            ("Hello.\nCan you, can you call me?", "Hello.\nCan you call me?"),
            ("He left and, and it’s, it’s raining. We, we stayed.", "He left and it’s raining. We stayed."),
            ("So I think we should, we should send it.", "So I think we should send it."),
        ] {
            assert_eq!(without_stumbles(from), to);
        }
        for same in [
            "No, no, leave it there.", "It is very, very good.", "If you need it, it is there.", "So do I, I think.", "I can, I can!",
            "If it was, it was late.", "Plan A, a good one, is ready.", "Bye, bye Sam.", "I know that, that is why I asked.", "He had had enough.",
            "Apples, pears, and figs", "The list:\n- the,\n- the end", "What it is, is a mess.", "Please, please call me.", "", "the,", "  a  b ",
            "If I were you, you would know.", "É, é muito bom.", "No, no lo sé.",
        ] {
            assert_eq!(without_stumbles(same), same);
        }
    }

    #[test]
    fn a_lost_ending_is_put_back() {
        let said = "So if we do cut it down to a smaller size giving the plan to the printer can improve it by a lot and um checking the colours before Friday.";
        let cut = "If we do cut it down to a smaller size, giving the plan to the printer can improve it by a lot.";
        assert_eq!(tidy(said, &[cut], "").0, "If we do cut it down to a smaller size, giving the plan to the printer can improve it by a lot and checking the colours before Friday.");
        assert_eq!(with_its_ending("um the shop page is slow on old phones the kitchen pictures need shrinking", "The shop page is slow on old phones."), "The shop page is slow on old phones. The kitchen pictures need shrinking.");
        // Nothing new at the end, or taken back: what the model wrote stays as it is.
        let kept = "Please send the report to Sara on Monday.";
        for end in ["", " if that makes sense you know what I mean", " send the report please to Sara", " and the photos no wait not the photos", " and the budget actually forget the budget", " okay thanks", " no scratch that the photos too"] {
            assert_eq!(with_its_ending(&format!("please send the report to Sara on Monday{end}"), kept), kept, "{end}");
        }
        assert_eq!(with_its_ending("buy milk and eggs and bread for the weekend and call the plumber tomorrow", "- Buy milk\n- Buy eggs and bread for the weekend"), "- Buy milk\n- Buy eggs and bread for the weekend");
    }

    #[test]
    fn a_worse_second_try_is_not_used() {
        let said = "um the list has 12 names and 30 towns and the map is blurry so please sort the names by town";
        let first = "The list has 12 names and the map is blurry. Please sort the names by town.";
        assert_eq!(tidy(said, &[first, "The list has names. Please sort them."], "").0, first);
    }

    #[test]
    fn a_lost_dont_is_noticed_in_a_long_message() {
        let rest = "the login page is slow and I tried two browsers and it is the same in both ".repeat(5);
        let said = format!("{rest} I'm not sure why. Please don't downgrade the library and don't delete any users and never skip the test");
        assert!(wrong(&said, &format!("{rest} I'm not sure why. Please don't downgrade the library. Never skip the test.")));
        assert!(!wrong(&said, &format!("{rest} I'm not sure why. Please don't downgrade the library or delete any users. Never skip the test.")));
    }

    #[test]
    fn a_wrong_answer_is_tried_again_then_your_exact_words_are_used() {
        let said = "um make 50 to 20 assumptions please";
        let (text, meant, heard) = tidy(said, &["Make 50 to 200 assumptions.", "Make 50 to 20 assumptions."], "");
        assert!(heard[1].contains("200"), "it is told what was wrong");
        assert_eq!((text.as_str(), meant.failed), ("Make 50 to 20 assumptions.", None));
        let (text, meant, heard) = tidy(said, &["Make 50 assumptions.", "Make 50 assumptions, please."], "");
        assert_eq!((text.as_str(), meant.failed, heard.len()), ("Make 50 assumptions, please.", None, 2), "a small loss is accepted the second time");
        let (text, meant, _) = tidy(said, &["Make 50 assumptions.", "Make 200 assumptions."], "");
        assert_eq!((text.as_str(), meant.failed), ("Make 50 assumptions.", None), "worse the second time: the first is used");
        let (text, meant, _) = tidy(said, &["Make 50 to 200 assumptions.", "Make 200 assumptions."], "");
        assert!(text == said && meant.failed.is_some());
        for answers in [vec![], vec!["", ""]] {
            assert_eq!(tidy(said, &answers, "").0, said, "a failure or an empty answer");
        }
        let not_ready = turn(said, &Ask { rewriter: None, words: WordList::default() }, None, &mut Ahead::default());
        assert!(not_ready.0 == said && not_ready.1.failed.is_some());
        let long = "word ".repeat(MOST_WORDS + 1);
        assert_eq!(tidy(&long, &["short"], "").0, long);
    }

    #[test]
    fn it_starts_while_you_talk_and_writes_only_the_end() {
        let first = "the search box crashes when I type an emoji so please fix that for me today and then the colors on the page look wrong to me so make them darker everywhere please";
        let all = format!("{first} and also add a search button");
        let model = Arc::new(Says(Mutex::new(vec!["The search box crashes when I type an emoji. Fix it today. Make the colors darker.", " Make the colors darker, and add a search button."]), Mutex::default()));
        let ask = Ask { rewriter: Some(model.clone()), words: WordList::default() };
        let mut ahead = Ahead::default();
        ahead.hear("too short to start", &ask, None);
        assert!(ahead.writing.is_none());
        ahead.hear(first, &ask, None);
        ahead.writing.take().unwrap().join().unwrap();
        ahead.hear(&format!("{first} and also"), &ask, None);
        assert!(ahead.writing.is_none(), "not again for two words");
        let (text, meant) = turn(&all, &ask, None, &mut ahead);
        assert_eq!(text, "The search box crashes when I type an emoji. Fix it today. Make the colors darker, and add a search button.");
        assert_eq!(meant.failed, None);
        assert_eq!(model.1.lock().unwrap()[1], format!("The search box crashes when I type an emoji. Fix it today.|{all}"));
    }

    #[test]
    fn what_was_written_early_is_dropped_when_it_may_be_wrong() {
        let draft = Draft { said: "meet me on Tuesday at the park and bring food".into(), place: Some(Place::Chat), text: "Meet me on Tuesday. Bring food.".into(), settled: 0, finished: true };
        let begun = |said: &str| draft.begun(said, Place::Chat);
        assert_eq!(begun("meet me on Tuesday at the park and bring food"), Begun::All("Meet me on Tuesday. Bring food.".into()));
        assert_eq!(begun("Meet me on Tuesday at the park, and bring food and water"), Begun::Some("Meet me on Tuesday.".into()));
        for said in ["meet me on Tuesday at the park and bring food no wait make it Friday", "meet me on Tuesday at the park and bring food make it Friday instead", "eat with me on Tuesday at the park and bring food too", "meet me"] {
            assert_eq!(begun(said), Begun::Nothing, "{said}");
        }
        assert_eq!(draft.begun("meet me on Tuesday at the park and bring food too", Place::Email), Begun::Nothing, "another app");
    }

    #[test]
    fn your_fixes_are_made_before_the_model_sees_the_text() {
        let (_, meant, heard) = tidy("a table at Harlow's tea room today", &["A table at Harlowe's tearoom today."], "Harlow's tea room -> Harlowe's tearoom");
        assert_eq!(heard, ["a table at Harlowe's tearoom today"]);
        assert_eq!(meant.said, "a table at Harlow's tea room today");
    }

    #[test]
    fn a_change_of_mind_may_drop_things() {
        assert!(!wrong("be there at six no seven", "Be there at seven."));
        assert!(!wrong("cats no dogs in the poem", "Dogs in the poem."));
        assert!(wrong("be there at six no seven", "Be there at eight."), "but never add a number");
        let changed = |t: &str| changed_mind(&split_words(t));
        for t in ["on Tuesday, wait, sorry, Wednesday", "make it blue, actually green", "to Sam, I mean Sara", "at six, no, seven"] {
            assert!(changed(t), "{t}");
        }
        for t in ["No, I can't come.", "There's no reason to hurry.", "I can't wait to see it.", "Please wait for me.", "I'm sorry about that.", "You know what I mean."] {
            assert!(!changed(t), "{t}");
        }
    }

    #[test]
    fn audit_a_turned_around_meaning_is_noticed() {
        let missed: Vec<_> = [
            ("please do not approve the budget today", "Please approve the budget today."),
            ("you should not send it to the client", "You should send it to the client."),
            ("we can't meet on Friday", "We can meet on Friday."),
            ("the update does not delete your files", "The update deletes your files."),
            ("do not email Sam and do not email Ali", "Do not email Sam, and email Ali."),
            ("I don't not want to go I just need more time", "I don't want to go, I just need more time."),
            ("I agree with the plan", "I disagree with the plan."),
            ("the server is safe to use", "The server isn't safe to use."),
            ("give 5 to Sam and 7 to Ali", "Give 7 to Sam and 5 to Ali."),
            ("tell Omid that Sara owes him money", "Tell Sara that Omid owes him money."),
            ("move it from 3 to 9", "Move it from 9 to 3."),
        ]
        .into_iter()
        .filter(|(said, meant)| !wrong(said, meant))
        .collect();
        assert!(missed.is_empty(), "{missed:#?}");
    }

    #[test]
    fn lost_facts_are_noticed() {
        assert!(wrong("it breaks at 42 or above 100", "It breaks above 100."));
        assert!(!wrong("it breaks at forty two or above a hundred", "It breaks at 42 or above a hundred."));
        assert!(!wrong("it goes to a hundred percent and stops", "It goes to 100% and stops."));
        assert!(!wrong("I want tea and coffee for the guests", "I want:\n1. Tea\n2. Coffee for the guests"), "a list's own numbers");
        assert!(!wrong("take one try, two try, three try, four try, hundred times better", "Take several tries and make it a hundred times better."), "counting out loud");
        assert!(!wrong("see you at 4", "See you at 4:00."));
        assert!(wrong("don't touch the login page", "Touch the login page."));
        assert!(wrong("make the design better but don't actually build it", "Make the design better."), "not a change of mind");
        assert!(!wrong("I don't know how many tries it takes", "It may take several tries."), "not an instruction");
        assert!(wrong("it downloads but doesn't restart", "It downloads, then restarts."));
        assert!(!wrong("it shouldn't change the scale", "Do it without changing the scale."));
        assert!(problem("look at Salem numbers for me", "Look at numbers for me.", &["Salem numbers".into()]).is_some());
        let of = |t: &str| numbers(&split_words(t));
        assert_eq!(of("twenty-five, three hundred and 1,000 or 3.5"), ["25", "300", "1000", "3.5"]);
    }

    #[test]
    #[ignore = "needs the engine folder and MELLO_MEANT_MODEL"]
    fn a_resting_model_wakes_up_quickly() {
        use std::time::{Duration, Instant};
        let t = Instant::now();
        let model = Model::start(Path::new(&std::env::var("MELLO_MEANT_MODEL").unwrap())).unwrap();
        println!("first start {} ms", t.elapsed().as_millis());
        for _ in 0..3 {
            assert_eq!(crate::llama::rest(Duration::ZERO), 1);
            let t = Instant::now();
            let text = model.rewrite("so um make the the page simpler but don't touch the logo", &[], Place::Assistant, None).unwrap();
            println!("rested, then tidied in {} ms: {text}", t.elapsed().as_millis());
            assert!(text.contains("logo"));
        }
    }

    #[test]
    fn nothing_is_added_to_what_you_said() {
        let said = "make the best page ever and then tell me what you think";
        let with = "Make the best page ever.\n\nWhat good looks like:\n- Clean\n- Fast\n\nThen tell me what you think.";
        assert_eq!(tidy(said, &[with], "").0, "Make the best page ever.\n\nThen tell me what you think.");
        let asked = request(said, &[], Place::Assistant, None).to_string();
        assert!(!asked.contains("What good looks like") && !asked.contains("vague"), "{asked}");
    }

    #[test]
    fn a_lost_limit_or_another_name_is_noticed() {
        assert!(wrong("make it blue and don't move the logo and don't send it", "Make it blue and don't move the logo."));
        assert!(!wrong("don't use hashtags and don't sound like an ad", "Don't use hashtags or sound like an ad."));
        assert!(wrong("use type script no other libraries", "Use TypeScript."));
        assert!(wrong("tell bilal I'm late", "Yo, tell Billie I'm late.") && !wrong("tell bilal I'm late", "Tell Bilal I'm late."));
        assert!(!wrong("put it on versal and open cloud code", "Put it on Vercel and open Claude Code."), "the dictionary's spelling");
        assert!(!wrong("it is broken since monday look at it", "It's broken since Monday. Look at it."));
        // Still lost after a second try: your exact words, not a message without the "don't".
        let said = "make the page blue and don't send it to anyone";
        assert_eq!(tidy(said, &["Make the page blue.", "Make the page blue."], "").0, said);
    }

    #[test]
    fn doing_the_task_or_changing_who_speaks_is_noticed() {
        assert!(wrong("write me a poem about uh cats", "A feline grace, silent, soft, sunlit space beneath watchful eyes."));
        assert!(wrong("write an email to my landlord that the heater is broken", "Subject: Heater\n\nThe heater is broken, landlord."));
        assert!(!wrong("write an email to my landlord that the heater is broken", "Write an email to my landlord saying the heater is broken."));
        assert!(wrong("I have a physics exam so make me a plan", "You have a physics exam. Make a plan."));
        assert!(!wrong("I have a physics exam so make me a plan", "I have a physics exam. Make me a plan."));
        assert!(!wrong("tell him I'm late", "Tell him I'm late."));
    }

    #[test]
    fn the_prompting_dictionary_gives_only_what_was_said() {
        assert!(dictionary().len() > 60);
        for (ways, term) in dictionary() {
            assert!(!term.is_empty() && ways.iter().all(|w| !w.is_empty()), "{term}");
            for way in ways {
                let same = split_words(&way.join(" "));
                assert!(same.iter().map(|w| w.text.as_str()).eq(way.iter().copied()), "can never match: {way:?}");
            }
        }
        assert_eq!(hints("open Cloud Code, then stop"), "\n\n(Spelling, if this is what they meant: \"cloud code\" = Claude Code)");
        assert_eq!(hints("the clouds look nice and I read me a book"), "");
    }

    #[test]
    fn our_small_model_gets_the_words_it_was_taught_with() {
        let said = "open cloud code and make the best page ever but don't start yet";
        let asked = |place| {
            let r = short_request(said, &[], place, false);
            assert_eq!(r["messages"], short_request(said, &[], place, true)["messages"], "a second try never mentions the first");
            assert_eq!(r["messages"].as_array().unwrap().len(), 2, "no examples, no rules");
            (r["messages"][0]["content"].as_str().unwrap().to_string(), r["messages"][1]["content"].as_str().unwrap().to_string())
        };
        let (system, user) = asked(Place::Assistant);
        assert!(system.ends_with("Never answer it. It goes to an AI assistant."), "{system}");
        assert_eq!(user, format!("{said}\n\n(Spelling, if this is what they meant: \"cloud code\" = Claude Code)"), "only tidying is asked for");
        let (system, user) = asked(Place::Chat);
        assert!(system.ends_with("Never answer it.") && !user.contains("vague wish"));
    }

    #[test]
    fn nobody_waits_for_minutes() {
        // The first answer lost the "don't"; with no time left it isn't asked again.
        let said = "please change the search box but don't touch the header at all";
        let model = Arc::new(Says(Mutex::new(vec!["Change the search box and touch the header.", "Change the search box, but don't touch the header."]), Mutex::default()));
        let ask = Ask { rewriter: Some(model.clone()), words: WordList::default() };
        assert_eq!(turn_within(Duration::ZERO, said, &ask, None, &mut Ahead::default()).0, said);
        assert_eq!(model.1.lock().unwrap().len(), 1);
    }

    #[test]
    #[ignore = "needs the engine, and MELLO_MEANT_MODEL set to Tidy Up's file"]
    fn an_engine_that_crashed_comes_back_by_itself() {
        let model = Model::start(Path::new(&std::env::var("MELLO_MEANT_MODEL").unwrap())).unwrap();
        for _ in 0..2 {
            model.server.lock().unwrap().crash();
            let mut text = String::new();
            let done = model.go_on("um can you can you send Sara the blue folder", &[], Place::Anywhere, "", &mut |t| {
                text = t.to_string();
                true
            });
            assert!(done.unwrap() && text.contains("blue folder"), "{text}");
            model.server.lock().unwrap().crash();
            assert!(model.rewrite("um can you can you send Sara the blue folder", &[], Place::Anywhere, None).unwrap().contains("Sara"));
        }
    }

    #[test]
    #[ignore = "copies 464 MB: set MELLO_TIDY_FILE to Tidy Up's file and MELLO_DATA_DIR to an empty folder"]
    fn tidy_up_can_be_removed_and_installed_back() {
        let models = crate::paths::models_dir();
        assert!(!file_of(&SMALL).exists(), "MELLO_DATA_DIR must be an empty folder");
        let conn = crate::db::open(&crate::paths::db_path()).unwrap();
        assert!(can_install());
        for _ in 0..2 {
            install_spare(&mut |_, _| ()).unwrap();
            // Checks the fingerprint, and would go online if the file were wrong or missing.
            crate::download::fetch_files(&SMALL, &models, &conn, &mut |_, _| {}).unwrap();
            assert!(file_of(&SMALL).is_file());
            crate::download::delete_voice(SMALL.id, &models, &conn).unwrap();
            assert!(!file_of(&SMALL).exists() && can_install(), "removed, and it can come back");
        }
    }

    #[test]
    fn only_a_real_graphics_card_with_room_fits() {
        let card = |name: &str, mb| big_enough(&[(name.to_string(), mb)]);
        assert!(card("NVIDIA GeForce RTX 3050 6GB Laptop GPU", 6002) && card("Intel(R) Arc(TM) A770 Graphics", 16000));
        assert!(card("NVIDIA GeForce GTX 1650", 4000) && !card("NVIDIA GeForce GT 710", 1000), "too small");
        assert!(!card("Intel(R) Graphics", 8035) && !card("AMD Radeon(TM) Graphics", 8000), "built in");
        assert!(!big_enough(&[]));
    }

    #[test]
    fn big_wishes_and_warming_up_are_noticed() {
        let wish = |t: &str| is_big_wish(&split_words(t));
        assert!(wish("I want the best design") && !wish("which one is best, I need to know"));
        let testing = |t: &str| only_testing_at_first(&split_words(t));
        assert!(testing("okay let's just check if it's actually prompting better yo yo okay so I want one of the best designs for my new app"));
        assert!(!testing("can you check if the installer is working on my friend's old laptop because it stopped at the end when I tried it"));
    }

    #[test]
    fn the_app_in_front_sets_the_tone() {
        assert_eq!(Place::of(Some("claude.exe")), Place::Assistant);
        assert_eq!(Place::of(Some("OUTLOOK.EXE")), Place::Email);
        assert_eq!(Place::of(Some("WhatsApp.exe")), Place::Chat);
        assert_eq!(Place::of(Some("chrome.exe")), Place::Anywhere);
        assert_eq!(Place::of(None), Place::Anywhere);
    }

    #[test]
    fn a_run_up_goes_but_a_plain_so_stays() {
        for (from, to) in [
            ("Right so make a mural for the gym.", "Make a mural for the gym."),
            ("Hey testing, okay so can you check it?", "Can you check it?"),
            ("Okay, so a bedroom for my daughter.", "A bedroom for my daughter."),
            ("So I was at the gym.", "So I was at the gym."),
            ("Okay, do the second one.", "Okay, do the second one."),
            ("Right so far it works well.", "Right so far it works well."),
            ("Okay so what?", "Okay so what?"),
        ] {
            assert_eq!(without_run_up(from), to);
        }
    }

    #[test]
    fn tell_me_what_you_think_comes_back() {
        let said = "make the logo for my bakery the most creative thing ever and then tell me what you think";
        let got = with_its_ending(said, "Make the logo for my bakery the most creative thing ever.");
        assert_eq!(got, "Make the logo for my bakery the most creative thing ever and then tell me what you think.");
        // Already there in other words, or taken back: left alone.
        let there = "Tell me what you think of the most creative thing ever.";
        assert_eq!(with_its_ending(said, there), there);
    }

    #[test]
    fn a_taken_back_ending_stays_away_in_every_language() {
        for (said, meant) in [
            ("réserve deux places sur le ferry pour lundi non attends mets trois places plutôt", "Réserve trois places sur le ferry pour lundi."),
            ("सोमवार की नाव में दो सीट बुक करो नहीं रुको तीन सीट कर दो", "सोमवार की नाव में तीन सीट बुक करो।"),
            ("Monday ki ferry mein do seats book karo nahin ruko teen seats kar do", "Monday ki ferry mein teen seats book karo."),
        ] {
            assert_eq!(with_its_ending(said, meant), meant);
        }
        // A real ending still comes back.
        let said = "réserve trois places sur le ferry pour lundi et préviens Bianca avant midi";
        assert!(with_its_ending(said, "Réserve trois places sur le ferry pour lundi.").contains("préviens Bianca avant midi"));
    }

    #[test]
    fn a_lost_no_is_noticed_in_every_language() {
        let lost = |said: &str, meant: &str| no_was_lost(&split_words(said), &split_words(meant));
        for (said, meant) in [
            ("no llames al casero hasta que yo lea el contrato", "Llames al casero hasta que yo lea el contrato."),
            ("eh no pagues la factura", "Paga la factura."),
            ("não ligue para o proprietário", "Ligue para o proprietário."),
            ("hum sem amendoim e sem ovo no bolo por favor", "Sem amendoim e sem bolo por favor."),
            ("euh n'appelle pas le propriétaire", "Appelle le propriétaire."),
            ("मकान मालिक को फोन मत करना", "मकान मालिक को फोन करना।"),
            ("um landlord ko call mat karna", "Landlord ko call karna."),
        ] {
            assert!(lost(said, meant), "{said} -> {meant}");
        }
        // A "no" from nowhere is as bad.
        assert!(lost("landlord ko call karna", "Landlord ko call mat karna."));
        assert!(lost("ligue para o proprietário", "Não ligue para o proprietário."));
    }

    #[test]
    fn a_change_of_mind_may_drop_its_no_in_every_language() {
        let lost = |said: &str, meant: &str| no_was_lost(&split_words(said), &split_words(meant));
        for (said, meant) in [
            ("quedamos el martes no espera el jueves a mediodía", "Quedamos el jueves a mediodía."),
            ("compra dos no tres bolsas de harina", "Compra tres bolsas de harina."),
            ("precisamos de doze cadeiras não quinze cadeiras", "Precisamos de quinze cadeiras."),
            ("peins la clôture en vert non peins-la en blanc", "Peins la clôture en blanc."),
            ("मंगलवार को मिलते हैं नहीं नहीं गुरुवार को", "गुरुवार को मिलते हैं।"),
            ("Tuesday ko milte hain nahin nahin Thursday ko", "Thursday ko milte hain."),
            ("sin cacahuetes y sin huevos en la tarta", "Sin cacahuetes y sin huevos en la tarta."),
            ("no yeah let's do it", "Yeah, let's do it."),
            ("roll up the yoga mat", "Roll up the yoga mat."),
        ] {
            assert!(!lost(said, meant), "{said} -> {meant}");
        }
    }

    /// The real model on a file of `id<TAB>text` lines: MELLO_MEANT_MODEL, MELLO_MEANT_CASES
    /// and, optionally, MELLO_MEANT_WORDS (a word list).
    #[test]
    #[ignore = "needs the model"]
    fn real_model_on_real_dictations() {
        let var = |n: &str| std::env::var(n).unwrap();
        let model = Model::start(Path::new(&var("MELLO_MEANT_MODEL"))).unwrap();
        let words = std::env::var("MELLO_MEANT_WORDS").map(|f| words::load(Path::new(&f))).unwrap_or_default();
        let ask = Ask { rewriter: Some(Arc::new(model)), words };
        // As if spoken: pieces of 12 words arrive, at about four times the speed of speech, or
        // every MELLO_MEANT_PACE milliseconds (4800 is real speech).
        let pace = std::env::var("MELLO_MEANT_PACE").ok().and_then(|p| p.parse().ok()).unwrap_or(1200);
        for line in std::fs::read_to_string(var("MELLO_MEANT_CASES")).unwrap().lines() {
            let Some((id, said)) = line.split_once('\t') else { continue };
            let said = said.split('\t').next().unwrap();
            let mut ahead = Ahead::default();
            let spoken: Vec<&str> = said.split_whitespace().collect();
            let whole = std::env::var_os("MELLO_MEANT_WHOLE").is_some(); // only the wording matters
            for end in (12..spoken.len()).step_by(12).filter(|_| !whole) {
                std::thread::sleep(std::time::Duration::from_millis(pace));
                ahead.hear(&spoken[..end].join(" "), &ask, Some("claude.exe"));
            }
            let started = std::time::Instant::now();
            let (text, meant) = turn(said, &ask, Some("claude.exe"), &mut ahead);
            println!("\n[{id}] {} ms\n  said:  {said}\n  meant: {text}\n  {}", started.elapsed().as_millis(), meant.failed.unwrap_or("ok"));
        }
    }
}
