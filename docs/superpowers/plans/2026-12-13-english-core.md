# English Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hold Right Ctrl, speak English, release, and the words are typed at the cursor. Runs
fully offline after one model download. Every block comes with a lesson.

**Architecture:** One Rust crate (`mello`), a library plus a small binary, with no window. Each
block is its own module. Threads are joined by `std::sync::mpsc` channels: the hotkey thread sends
key events, the audio thread records, and a worker thread prepares the audio, transcribes it,
types the text and saves it to SQLite. Model and app data live in `%LOCALAPPDATA%\mello\`, never
in the repo.

**Tech Stack:** Rust stable (1.100), `windows`, `cpal`, `hound`, `rubato`, `whisper-rs`,
`sherpa-rs`, `arboard`, `rusqlite` (bundled), `rusqlite_migration`, `ureq`, `sha2`, `anyhow`,
`tempfile` (dev).

**Spec:** `docs/specs/2026-12-13-english-core-design.md`

## Global Constraints

- No file, code or model conversion from Handy or transcribe.cpp. Models come from the original
  makers only: official whisper.cpp files (`huggingface.co/ggerganov/whisper.cpp`) and
  sherpa-onnx exports of NVIDIA Parakeet.
- The only network use is downloading a model the user chose. Every download writes one
  `privacy_log` row.
- Hotkey: **Right Ctrl** (virtual key `0xA3`), hold to talk.
- Audio sent to models: 16 000 Hz, mono, `f32`.
- Data folder: `%LOCALAPPDATA%\mello\` (`mello.db`, `models\`). Tests override it with the
  `MELLO_DATA_DIR` environment variable pointing at a temp folder.
- The database changes only through appended, numbered migrations. Never edit or reorder old ones.
- A model's `sha256` is recomputed every time it loads, never trusted from storage. A mismatch
  refuses to load (fail closed).
- The user sees only the models for their own language: about 3, one marked recommended.
- Pin every dependency with `=` in `Cargo.toml` and commit `Cargo.lock`.
- Nothing private is committed: `scripts/check-private.ps1` runs as the pre-commit hook from Task 0 on.
- Each task ends with a lesson file `docs/learn/NN-<block>.md` in plain words. It covers what the
  block is for, what code runs in what order when it's used, the 5 to 10 lines that matter
  explained one by one, and a "try it yourself" command.
- Commits use the repo's local identity (`musahyderr`, GitHub noreply address). Push at the end of
  every session.

## Review Focus

1. **A very short tap or pure silence** (under 0.3 s of speech after trimming): nothing is typed,
   no crash, and no empty row in `transcripts`. Pinned in Task 3 (`trim_all_silence_returns_empty`,
   `too_short_is_skipped`) and Task 6 (`pipeline_skips_short_audio`).
2. **Holding Right Ctrl, which makes Windows auto-repeat key-down**: exactly one `Down` per press.
   Pinned in Task 1 (`auto_repeat_gives_one_down`).
3. **A second press while the first clip is still being transcribed**: the second clip is queued
   and typed after the first, not lost or mixed in. Pinned in Task 6 (`jobs_run_in_order`).
4. **An interrupted download or a damaged model file**: no half file is ever used, and loading
   fails with a clear message. Pinned in Task 8 (`interrupted_download_leaves_no_file`,
   `tampered_file_fails_verify`).
5. **No microphone, or the mic is unplugged**: a clear error, and the app keeps listening for the
   next press. Pinned in Task 2 (`no_device_is_an_error_not_a_panic`) and Task 6 (error path logs
   and continues).

---

## File map

```
Cargo.toml                 crate, pinned dependencies
src/lib.rs                 declares the modules below
src/main.rs                starts everything (Task 6), first-run language pick (Task 8)
src/paths.rs               data_dir(), models_dir(), db_path()
src/hotkey.rs              Right Ctrl listener + KeyState (pure, tested)
src/audio/mod.rs           pub mod capture; pub mod prep;
src/audio/capture.rs       Recorder (cpal)
src/audio/prep.rs          to_mono, resample, trim_silence (pure, tested)
src/stt/mod.rs             Transcriber trait, engine picker
src/stt/whisper.rs         WhisperEngine
src/stt/parakeet.rs        ParakeetEngine (Task 9)
src/typing.rs              clean_text (pure, tested), type_text
src/pipeline.rs            Job, worker loop (Task 6)
src/db/mod.rs              open(), MIGRATIONS
src/db/repo.rs             insert_transcript, record_privacy, settings get/set, model rows
src/catalog.rs             static model list, for_language()
src/download.rs            download(), verify()
examples/hotkey_demo.rs    prints "Right Ctrl down/up"
examples/record_demo.rs    records while held, saves %LOCALAPPDATA%\mello\debug\last.wav
examples/transcribe_file.rs  prints the text of a WAV
scripts/check-private.ps1  pre-commit privacy guard
scripts/install-hooks.ps1  installs the guard into .git/hooks
docs/learn/00..09-*.md     one lesson per block
```

---

### Task 0: Project skeleton and privacy guard

**Files:**
- Create: `Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/paths.rs`, `scripts/check-private.ps1`, `scripts/install-hooks.ps1`, `docs/learn/00-project-map.md`
- Modify: `.gitignore`

**Interfaces:**
- Produces: `paths::data_dir() -> PathBuf` (uses `MELLO_DATA_DIR` if set, else `%LOCALAPPDATA%\mello`, created if missing), `paths::models_dir() -> PathBuf` (`data_dir()/models`), `paths::db_path() -> PathBuf` (`data_dir()/mello.db`).

- [ ] **Step 1: Check build tools.** Run `cmake --version` and `clang --version`. `whisper-rs` needs both (CMake builds whisper.cpp; clang drives bindgen). If either is missing, install it with `winget install Kitware.CMake` / `winget install LLVM.LLVM` (each needs the owner's OK) and set `LIBCLANG_PATH=C:\Program Files\LLVM\bin`.
- [ ] **Step 2: `cargo init --lib --name mello`** and add `src/main.rs` with a `fn main()` that prints the data folder. Add `anyhow` and `tempfile` (dev) pinned with `=`.
- [ ] **Step 3: Extend `.gitignore`** with `*.db`, `*.db-*`, `*.wav`, `*.part`, `*.onnx`, `*.bin`, `*.gguf`, `recordings/`, `models/`, `debug/`, `.env*`, `/target`.
- [ ] **Step 4: Write the failing test** in `src/paths.rs`:

```rust
#[test]
fn data_dir_follows_env_override() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("MELLO_DATA_DIR", tmp.path());
    assert_eq!(data_dir(), tmp.path());
    assert_eq!(db_path(), tmp.path().join("mello.db"));
    assert!(models_dir().ends_with("models"));
}
```

- [ ] **Step 5: Run `cargo test paths`.** Expected: FAIL (functions not defined).
- [ ] **Step 6: Implement the three functions.** Run `cargo test paths`. Expected: PASS.
- [ ] **Step 7: Write `scripts/check-private.ps1`.** It reads `git diff --cached --name-only` and exits 1, listing each reason, if a staged file: matches `\.(db|wav|onnx|bin|gguf|part)$` or `^(models|recordings|debug)/`; is larger than 5 MB; or contains (in its staged text) `gh[pousr]_[A-Za-z0-9]{20,}`, `hf_[A-Za-z0-9]{20,}`, `sk-[A-Za-z0-9-]{20,}`, `-----BEGIN [A-Z ]*PRIVATE KEY-----`, or any `@gmail.com` / `@outlook.com` / `@yahoo.com` address. Otherwise it exits 0.
- [ ] **Step 8: Write `scripts/install-hooks.ps1`.** It writes `.git/hooks/pre-commit` (a `#!/bin/sh` line that runs `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-private.ps1`). Run it.
- [ ] **Step 9: Prove the guard works.** Create `scratch.db`, `git add -f scratch.db`, then `git commit -m test`. Expected: the commit is blocked with "scratch.db: database file". Then `git reset scratch.db` and delete it.
- [ ] **Step 10: Write `docs/learn/00-project-map.md`.** Cover: what Cargo, a crate, `lib.rs` vs `main.rs` and a module are; the file map above as a picture; where data lives and why it is outside the repo; what the privacy guard checks.
- [ ] **Step 11: Commit.** Stage `Cargo.toml Cargo.lock src scripts docs/learn .gitignore` by path. Message: "Project skeleton, data paths, privacy guard".

---

### Task 1: Hotkey (Right Ctrl)

**Files:**
- Create: `src/hotkey.rs`, `examples/hotkey_demo.rs`, `docs/learn/01-hotkey.md`

**Interfaces:**
- Produces: `pub enum KeyEvent { Down, Up }` (`Debug, Clone, Copy, PartialEq`); `pub struct KeyState { held: bool }` with `pub fn new() -> Self` and `pub fn on(&mut self, vk: u32, msg: u32, injected: bool) -> Option<KeyEvent>`; `pub fn spawn_listener(tx: std::sync::mpsc::Sender<KeyEvent>) -> anyhow::Result<std::thread::JoinHandle<()>>`.
- Constants: `VK_RCONTROL = 0xA3`; key-down messages `0x100` and `0x104`; key-up messages `0x101` and `0x105`.

- [ ] **Step 1: Write the failing tests** in `src/hotkey.rs`:

```rust
#[test] fn press_and_release() {
    let mut k = KeyState::new();
    assert_eq!(k.on(0xA3, 0x100, false), Some(KeyEvent::Down));
    assert_eq!(k.on(0xA3, 0x101, false), Some(KeyEvent::Up));
}
#[test] fn auto_repeat_gives_one_down() {
    let mut k = KeyState::new();
    assert_eq!(k.on(0xA3, 0x100, false), Some(KeyEvent::Down));
    assert_eq!(k.on(0xA3, 0x100, false), None);
    assert_eq!(k.on(0xA3, 0x100, false), None);
}
#[test] fn other_keys_and_injected_are_ignored() {
    let mut k = KeyState::new();
    assert_eq!(k.on(0xA2, 0x100, false), None);  // Left Ctrl
    assert_eq!(k.on(0xA3, 0x100, true), None);   // sent by a program, not a person
}
#[test] fn up_without_down_is_ignored() {
    assert_eq!(KeyState::new().on(0xA3, 0x101, false), None);
}
```

- [ ] **Step 2: Run `cargo test hotkey`.** Expected: FAIL.
- [ ] **Step 3: Implement `KeyState::on`.** Run the tests. Expected: PASS.
- [ ] **Step 4: Implement `spawn_listener`.** Add `windows` with features `Win32_UI_WindowsAndMessaging`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_Foundation`, `Win32_System_LibraryLoader`. On a new thread: `SetWindowsHookExW(WH_KEYBOARD_LL, …)`, then a `GetMessageW` loop. The hook callback reads `KBDLLHOOKSTRUCT` (`vkCode`; the `LLKHF_INJECTED` flag), feeds `KeyState` (kept in a `thread_local!` together with the `Sender`), sends any event, and always calls `CallNextHookEx`, so Ctrl still reaches other apps. Keep the callback tiny: Windows drops hooks that take longer than about 1 second.
- [ ] **Step 5: Write `examples/hotkey_demo.rs`.** It prints `Right Ctrl down` / `Right Ctrl up`. Run `cargo run --example hotkey_demo`, press Right Ctrl in Notepad, and hold it for 3 s. Expected: one `down` and one `up` per press, and Notepad still behaves normally.
- [ ] **Step 6: Write `docs/learn/01-hotkey.md`.** Cover: what a low-level keyboard hook is; the path of one key press (keyboard → Windows → our callback → `KeyState` → channel); why auto-repeat happens; why injected keys are ignored; why the callback must be fast.
- [ ] **Step 7: Commit:** "Hotkey: Right Ctrl listener with auto-repeat filter".

---

### Task 2: Microphone

**Files:**
- Create: `src/audio/mod.rs`, `src/audio/capture.rs`, `examples/record_demo.rs`, `docs/learn/02-microphone.md`

**Interfaces:**
- Produces: `pub struct Recording { pub samples: Vec<f32>, pub sample_rate: u32, pub channels: u16 }`; `pub struct Recorder`; `Recorder::open_default() -> anyhow::Result<Recorder>`; `Recorder::start(&mut self) -> anyhow::Result<()>`; `Recorder::stop(&mut self) -> Recording`.
- Also `Recorder::open_from(host: &cpal::Host) -> anyhow::Result<Recorder>`, so the "no device" case can be tested.

- [ ] **Step 1: Write the failing test** in `capture.rs`:

```rust
#[test]
fn no_device_is_an_error_not_a_panic() {
    // pick_input(None) is the helper open_from uses on the host's default input device
    let err = pick_input(None).unwrap_err();
    assert!(err.to_string().contains("No microphone found"));
}
```

- [ ] **Step 2: Run `cargo test capture`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** `fn pick_input(dev: Option<cpal::Device>) -> anyhow::Result<cpal::Device>` returns the error "No microphone found. Plug one in or check Windows sound settings.". `Recorder` keeps the device's default input config and builds the input stream once in `open`. The stream callback pushes samples (converted to `f32` from `f32`/`i16`/`u16`) into an `Arc<Mutex<Vec<f32>>>` only while an `AtomicBool` "recording" flag is true. `start` clears the buffer and sets the flag; `stop` clears the flag and takes the buffer.
- [ ] **Step 4: Run `cargo test capture`.** Expected: PASS.
- [ ] **Step 5: Write `examples/record_demo.rs`.** It uses the Task 1 listener plus `Recorder`, and writes `data_dir()/debug/last.wav` with `hound` (the original rate and channels). Run it, hold Right Ctrl, say a sentence, and play the file. Expected: your voice, clear, at normal speed.
- [ ] **Step 6: Write `docs/learn/02-microphone.md`.** Cover: what a sample and a sample rate are; why the microphone calls *our* function about 100 times a second; why the stream is opened once and gated by a flag (instant start); `Arc<Mutex<…>>` and `AtomicBool` in plain words.
- [ ] **Step 7: Commit:** "Microphone: recorder gated by a flag, record demo".

---

### Task 3: Audio prep

**Files:**
- Create: `src/audio/prep.rs`, `docs/learn/03-audio-prep.md`

**Interfaces:**
- Consumes: `Recording` (Task 2).
- Produces: `pub const TARGET_RATE: u32 = 16_000;` `pub const MIN_SPEECH_SECS: f32 = 0.3;` `pub fn to_mono(samples: &[f32], channels: u16) -> Vec<f32>`; `pub fn resample(samples: &[f32], from: u32, to: u32) -> anyhow::Result<Vec<f32>>`; `pub fn trim_silence(samples: &[f32], rate: u32, threshold_rms: f32) -> Vec<f32>`; `pub fn prepare(rec: &Recording) -> anyhow::Result<Option<Vec<f32>>>` (returns `None` when less than `MIN_SPEECH_SECS` is left).
- Silence rule: 20 ms frames; a frame is speech if its RMS ≥ `threshold_rms` (default `0.01`, tuned by ear and stored in `settings` later); keep 150 ms of padding before the first and after the last speech frame.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn stereo_to_mono_averages() {
    assert_eq!(to_mono(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
}
#[test] fn resample_48k_to_16k_keeps_duration() {
    let one_sec = vec![0.0f32; 48_000];
    let out = resample(&one_sec, 48_000, 16_000).unwrap();
    assert!((out.len() as i32 - 16_000).abs() < 200);
}
#[test] fn trim_all_silence_returns_empty() {
    assert!(trim_silence(&vec![0.0; 16_000], 16_000, 0.01).is_empty());
}
#[test] fn trim_keeps_speech_with_padding() {
    let mut s = vec![0.0f32; 16_000];                 // 1 s silence
    s.extend(std::iter::repeat(0.3).take(8_000));   // 0.5 s "speech"
    s.extend(vec![0.0f32; 16_000]);                  // 1 s silence
    let t = trim_silence(&s, 16_000, 0.01);
    assert!(t.len() >= 8_000 && t.len() <= 8_000 + 2 * 2_400 + 640);
}
#[test] fn too_short_is_skipped() {
    let rec = Recording { samples: vec![0.3; 1_600], sample_rate: 16_000, channels: 1 }; // 0.1 s
    assert!(prepare(&rec).unwrap().is_none());
}
```

- [ ] **Step 2: Run `cargo test prep`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** `resample` uses `rubato`'s FFT resampler (`FftFixedIn`); return the input unchanged when `from == to`. `prepare` = `to_mono` → `resample` to 16 kHz → `trim_silence` → length check.
- [ ] **Step 4: Run `cargo test prep`.** Expected: PASS.
- [ ] **Step 5: Extend `record_demo`** to also write `debug/last-16k.wav` after `prepare`. Listen to it. Expected: the same words, the silence at both ends gone.
- [ ] **Step 6: Write `docs/learn/03-audio-prep.md`.** Cover: why models want 16 kHz mono; what resampling does (with a drawing of samples); RMS as "average loudness"; why padding stops words being clipped.
- [ ] **Step 7: Commit:** "Audio prep: mono, 16 kHz, silence trim".

---

### Task 4: Speech to text with Whisper

**Files:**
- Create: `src/stt/mod.rs`, `src/stt/whisper.rs`, `examples/transcribe_file.rs`, `docs/learn/04-speech-to-text.md`

**Interfaces:**
- Produces: `pub trait Transcriber: Send { fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String>; fn model_id(&self) -> &str; }`; `pub struct WhisperEngine`; `WhisperEngine::load(model_id: &str, path: &Path) -> anyhow::Result<Self>`.
- Whisper settings: language `"en"`, greedy sampling, `print_*` off, `no_context = true`, `single_segment = false`; join the segment texts with a space.

- [ ] **Step 1: Get a model by hand (Task 8 automates this later).** Download `ggml-base.en.bin` from `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin` into `models_dir()/whisper-base-en/` (about 148 MB; the owner OKs the download).
- [ ] **Step 2: Write the failing test.** It is ignored by default because it needs the model:

```rust
#[test] #[ignore = "needs models/whisper-base-en/ggml-base.en.bin"]
fn silence_gives_no_words() {
    let p = crate::paths::models_dir().join("whisper-base-en/ggml-base.en.bin");
    let mut e = WhisperEngine::load("whisper-base-en", &p).unwrap();
    let text = e.transcribe(&vec![0.0; 16_000]).unwrap();
    assert!(crate::typing::clean_text(&text).is_empty());
}
#[test]
fn missing_model_file_is_a_clear_error() {
    let err = WhisperEngine::load("x", Path::new("nope.bin")).err().unwrap();
    assert!(err.to_string().contains("Model file not found"));
}
```

(`clean_text` arrives in Task 5. Until then, assert on the raw text after trimming and removing `[BLANK_AUDIO]`, and switch to `clean_text` in Task 5.)

- [ ] **Step 3: Run `cargo test stt`.** Expected: FAIL.
- [ ] **Step 4: Implement it.** Add `whisper-rs` pinned. Check `path.exists()` first and return "Model file not found: {path}". Keep one `WhisperContext` and create a fresh state per call.
- [ ] **Step 5: Run `cargo test stt -- --include-ignored`.** Expected: PASS.
- [ ] **Step 6: Write `examples/transcribe_file.rs`** (`cargo run --release --example transcribe_file -- path.wav`). It reads the WAV with `hound`, calls `prepare`, then `transcribe`, and prints the text and the time taken. Run it on `debug/last.wav`. Expected: your sentence, and a time printed.
- [ ] **Step 7: Write `docs/learn/04-speech-to-text.md`.** Cover: what a model file is (learned numbers); what whisper.cpp does with our samples (spectrogram → encoder → decoder → words); why we set the language instead of letting it guess; what a trait is and why it lets us add Parakeet later without changing the rest.
- [ ] **Step 8: Commit:** "Speech to text: Whisper engine behind a Transcriber trait".

---

### Task 5: Typing the text

**Files:**
- Create: `src/typing.rs`, `docs/learn/05-typing.md`

**Interfaces:**
- Produces: `pub fn clean_text(raw: &str) -> String`; `pub fn type_text(text: &str) -> anyhow::Result<()>`.
- Clean rules: drop bracketed or parenthesised non-speech tags (`[BLANK_AUDIO]`, `[MUSIC]`, `(music)`, `(silence)`, any `[...]` in capitals); squash whitespace; trim. Don't change words or punctuation.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn removes_tags_and_spaces() {
    assert_eq!(clean_text("  [BLANK_AUDIO]  hello   world (music) "), "hello world");
}
#[test] fn keeps_normal_text() {
    assert_eq!(clean_text("Meet me at 5, okay?"), "Meet me at 5, okay?");
}
#[test] fn only_tags_becomes_empty() {
    assert_eq!(clean_text("[BLANK_AUDIO]"), "");
}
```

- [ ] **Step 2: Run `cargo test typing`.** Expected: FAIL.
- [ ] **Step 3: Implement `clean_text`.** Run it. Expected: PASS.
- [ ] **Step 4: Implement `type_text`.** With `arboard`: save the current clipboard text (it may be `None`); set ours; wait 30 ms; use `SendInput` to press and release **Left** Ctrl + V (Left Ctrl, so our own hotkey never sees it); wait 150 ms; restore the saved text, or clear the clipboard if there was none. Return early for empty text. Add a trailing space so the next dictation doesn't glue onto this one.
- [ ] **Step 5: Hand test.** Extend `transcribe_file` with a `--type` flag that waits 3 s and then calls `type_text`. Put the cursor in Notepad. Expected: the text appears, and the clipboard holds what it held before.
- [ ] **Step 6: Write `docs/learn/05-typing.md`.** Cover: why paste beats typing letter by letter (speed, emoji, non-English letters); the clipboard save and restore; `SendInput`; why Left Ctrl.
- [ ] **Step 7: Commit:** "Typing: clean text and paste at the cursor".

---

### Task 6: Wire it up

**Files:**
- Create: `src/pipeline.rs`, `docs/learn/06-wiring.md`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `hotkey::spawn_listener`, `Recorder`, `prepare`, `Transcriber`, `clean_text`, `type_text`.
- Produces: `pub struct Job { pub recording: Recording, pub started_at: std::time::Instant }`; `pub fn run_worker(rx: Receiver<Job>, engine: Box<dyn Transcriber>, sink: impl FnMut(Outcome)) -> JoinHandle<()>`; `pub enum Outcome { Typed { text: String, duration_ms: u64, latency_ms: u64 }, Skipped(&'static str), Failed(String) }`. `main` passes a sink that calls `type_text` (and, from Task 7, saves the row); tests pass a sink that collects into a `Vec`.

- [ ] **Step 1: Write the failing tests** (with a fake `Transcriber` that returns `"clip N"` and sleeps 50 ms):

```rust
#[test] fn jobs_run_in_order() {
    // send two 1 s speech-like jobs back to back; the sink must see "clip 1" then "clip 2"
}
#[test] fn pipeline_skips_short_audio() {
    // a 0.1 s job → sink gets Outcome::Skipped("too short"); the fake engine is never called
}
#[test] fn engine_error_does_not_stop_worker() {
    // the fake fails on job 1 and succeeds on job 2 → Failed(..) then Typed { "clip 2" }
}
```

- [ ] **Step 2: Run `cargo test pipeline`.** Expected: FAIL.
- [ ] **Step 3: Implement `run_worker`.** It loops `for job in rx`: `prepare` → `None` gives `Skipped("too short")`; otherwise `transcribe` → `clean_text` → empty gives `Skipped("no words")`, else `Typed`. Errors become `Failed`, and the loop keeps going.
- [ ] **Step 4: Run `cargo test pipeline`.** Expected: PASS.
- [ ] **Step 5: Write `main`.** Load the engine (Whisper base.en path for now). Spawn the listener. The main thread loops over key events: `Down` calls `recorder.start()`, and `Up` calls `stop()` and sends a `Job`. A failed `Recorder::open_default` prints the message and retries on the next `Down` instead of exiting. Print one line per `Outcome`.
- [ ] **Step 6: Real test.** Run `cargo run --release`. Dictate three sentences into Notepad, then one quick tap. Expected: three sentences typed, the tap prints "skipped: too short", and the time between letting go and the text appearing is printed.
- [ ] **Step 7: Write `docs/learn/06-wiring.md`.** Cover the whole journey of one Right Ctrl press across the three threads, as a timeline (the key moment in the lessons); what a channel is; why transcription can't run on the hotkey thread.
- [ ] **Step 8: Commit:** "Wire hotkey, mic, model and typing into one app".

---

### Task 7: Database

**Files:**
- Create: `src/db/mod.rs`, `src/db/repo.rs`, `docs/learn/07-database.md`
- Modify: `src/main.rs` (save each `Typed` outcome)

**Interfaces:**
- Produces: `db::open(path: &Path) -> anyhow::Result<rusqlite::Connection>` (runs migrations, sets `PRAGMA foreign_keys = ON` and `journal_mode = WAL`); in `repo`: `insert_transcript(conn, &NewTranscript) -> Result<i64>`, `recent_transcripts(conn, limit: u32) -> Result<Vec<Transcript>>`, `record_privacy(conn, host: &str, purpose: &str, detail: &str) -> Result<()>`, `get_setting(conn, key) -> Result<Option<serde_json::Value>>`, `set_setting(conn, key, &serde_json::Value) -> Result<()>`, `upsert_model(conn, &ModelRow, &[ModelFileRow]) -> Result<()>`, `installed_models(conn, language: &str) -> Result<Vec<ModelRow>>`.
- Migration 1 creates exactly the spec's tables: `meta`, `settings`, `models`, `model_files`, `transcripts`, `privacy_log`. Timestamps are UTC ISO-8601 text (`strftime('%Y-%m-%dT%H:%M:%SZ','now')`). `transcripts.model_id` references `models(id)` with `ON DELETE SET NULL`. Add an index on `transcripts(created_at)`.

- [ ] **Step 1: Write the failing tests** (each on a temp-folder file):

```rust
#[test] fn migrations_are_valid() { /* Migrations::validate() is Ok */ }
#[test] fn fresh_db_has_every_table_and_reopens() {
    // open twice; sqlite_master lists meta, settings, models, model_files, transcripts, privacy_log
}
#[test] fn transcript_round_trip() {
    // insert "hello world" → recent_transcripts(10)[0].text == "hello world"
}
#[test] fn setting_round_trip() {
    // set_setting("language", json!("en")) → get_setting == Some(json!("en")); a missing key → None
}
#[test] fn deleting_a_model_removes_its_files_rows() {
    // upsert a model with 2 files, DELETE FROM models → model_files count == 0
}
```

- [ ] **Step 2: Run `cargo test db`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** Add `rusqlite` (`bundled`), `rusqlite_migration` and `serde_json`, all pinned.
- [ ] **Step 4: Run `cargo test db`.** Expected: PASS.
- [ ] **Step 5: Connect it to `main`.** Open `db_path()` at start-up; each `Typed` outcome is saved with language `"en"`, the model id, the duration, the latency and the foreground app's exe name (`GetForegroundWindow` → `GetWindowThreadProcessId` → `QueryFullProcessImageNameW`; file name only).
- [ ] **Step 6: Real test.** Dictate twice, then open the database with `sqlite3` (or any SQLite viewer) and look at `transcripts`. Expected: two rows with sensible numbers.
- [ ] **Step 7: Write `docs/learn/07-database.md`.** Cover: what a table, row, primary key and foreign key are, using our tables as the examples; a drawing of how `models` → `model_files` and `models` → `transcripts` link; why migrations are append-only; why the database lives outside the repo.
- [ ] **Step 8: Commit:** "Database: clean schema, migrations, transcript history".

---

### Task 8: Model catalog, download and first run

**Files:**
- Create: `src/catalog.rs`, `src/download.rs`, `docs/learn/08-models-and-downloads.md`
- Modify: `src/main.rs`

**Interfaces:**
- Produces: `pub struct ModelFile { pub name: &'static str, pub url: &'static str, pub size_bytes: u64, pub sha256: &'static str }`; `pub struct ModelInfo { pub id, family, language, display_name, licence, credit: &'static str, recommended: bool, files: &'static [ModelFile] }`; `pub fn for_language(lang: &str) -> Vec<&'static ModelInfo>` (recommended first); `pub fn find(id: &str) -> Option<&'static ModelInfo>`; `download::download(info: &ModelInfo, dir: &Path, conn: &Connection, progress: impl FnMut(u64, u64)) -> Result<PathBuf>`; `download::verify(path: &Path, sha256: &str) -> Result<()>`.
- English entries (spec): `parakeet-tdt-0.6b-en` (recommended; enabled in Task 9), `whisper-small-en`, `whisper-base-en`. URLs are pinned to a commit (`/resolve/<commit>/…`, not `/main/`). Take `size_bytes` and `sha256` from the Hugging Face API (`/api/models/<repo>/tree/<commit>`, field `lfs.oid`) and copy them in by hand.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn english_shows_three_recommended_first() {
    let m = for_language("en");
    assert_eq!(m.len(), 3);
    assert!(m[0].recommended);
    assert!(m.iter().all(|x| x.language == "en"));
}
#[test] fn unknown_language_shows_nothing() { assert!(for_language("xx").is_empty()); }
#[test] fn catalog_has_no_handy_sources() {
    for m in for_language("en") { for f in m.files {
        assert!(!f.url.contains("handy") && !f.url.contains("musahyderr"));
        assert!(f.url.contains("/resolve/") && !f.url.contains("/resolve/main/"));
        assert_eq!(f.sha256.len(), 64);
    }}
}
#[test] fn tampered_file_fails_verify() {
    // write b"hello" to a temp file; verify(path, sha256_of(b"hellO")) is Err containing "fingerprint"
}
#[test] fn interrupted_download_leaves_no_file() {
    // a download from a local test server that closes the connection halfway → Err; neither name nor name.part remains
}
```

- [ ] **Step 2: Run `cargo test catalog download`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** `download` streams each file with `ureq` into `<name>.part` while hashing with `sha2`, then compares the hash with the catalog. On a match it renames to `<name>`; on a mismatch or a network error it deletes `.part` and returns the error. One `record_privacy(conn, host, "model download", model id)` per model. After all files are in, it calls `upsert_model`. `verify` re-hashes the whole file. The engine loaders call `verify` on every file before loading (fail closed).
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: First-run flow in `main`.** If the `language` setting is missing, ask in the console: "Which language will you speak? (only English for now) [en]". Save it. Show `for_language` as a numbered list with sizes and the recommended one marked, then download the chosen model with a progress line. On later runs, load the installed model for the saved language.
- [ ] **Step 6: Real test.** Delete `%LOCALAPPDATA%\mello` and run. Expected: the language question, exactly 3 models listed, a download with progress, one `privacy_log` row, and dictation working.
- [ ] **Step 7: Write `docs/learn/08-models-and-downloads.md`.** Cover: where models come from and their licences (credits for NVIDIA and OpenAI); what a sha256 fingerprint is and why we check it on every load; the `.part` trick; why users only see their own language.
- [ ] **Step 8: Commit:** "Model catalog, verified downloads, first-run language pick".

---

### Task 9: Parakeet

**Files:**
- Create: `src/stt/parakeet.rs`, `docs/learn/09-parakeet.md`
- Modify: `src/stt/mod.rs` (engine picker by family), `src/catalog.rs` (enable the Parakeet entry)

**Interfaces:**
- Consumes: `Transcriber`, `verify`, `ModelInfo`.
- Produces: `ParakeetEngine::load(model_id: &str, dir: &Path) -> Result<Self>` (expects `encoder.int8.onnx`, `decoder.int8.onnx`, `joiner.int8.onnx`, `tokens.txt`); `stt::load_engine(info: &ModelInfo, dir: &Path) -> Result<Box<dyn Transcriber>>`.

- [ ] **Step 1: Write the failing tests:** `load_engine_picks_by_family` (a whisper entry gives a `WhisperEngine`, a parakeet entry a `ParakeetEngine`; ignored without models), plus `parakeet_missing_file_is_clear_error` (an empty dir gives an error naming `encoder.int8.onnx`).
- [ ] **Step 2: Run `cargo test parakeet`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** Add `sherpa-rs` (pinned; use its prebuilt-binaries feature, so nothing extra needs compiling). Build a transducer recogniser with model type `nemo_transducer` and feed it the 16 kHz samples.
- [ ] **Step 4: Run the tests** (with `--include-ignored` once the model is downloaded through Task 8's flow). Expected: PASS.
- [ ] **Step 5: Compare.** Add `examples/compare.rs`. It runs one WAV through every installed English model and prints the text and the time for each. Run it on 3 of your own clips. Expected: Parakeet is the fastest of the three, with text as good or better.
- [ ] **Step 6: Write `docs/learn/09-parakeet.md`.** Cover: how Parakeet differs from Whisper (a transducer that emits words as it goes vs an encoder-decoder that writes them after); what ONNX is; how the trait made this a one-file addition.
- [ ] **Step 7: Commit:** "Parakeet engine, picked by model family". Push.

---

## Done when

- `cargo test` passes and `cargo test -- --include-ignored` passes with the models installed.
- From a fresh data folder: pick English, download Parakeet, hold Right Ctrl in any app, speak,
  release, and the words appear. Each one is in `transcripts`, the download is in `privacy_log`.
- `docs/learn/00` to `09` exist, and the owner has read each one.
- `git log -p` contains no database, audio, model or token. The pre-commit guard is installed.
