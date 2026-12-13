# Lesson 04: Speech to text: Whisper turns sound into words

Files: `src/stt/mod.rs`, `src/stt/whisper.rs`.
Try it: `cargo run --release --example transcribe_file` (uses your last recording).

## What a model file is

`ggml-base.en.bin` (148 MB) is **about 74 million numbers** that OpenAI's computers tuned by
listening to hundreds of thousands of hours of speech with matching text. There's no "if the
sound looks like this, write *hello*" rule anywhere in it. Those numbers *are* the knowledge.
Running the model means pushing your audio through a long chain of multiplications with those
numbers, and words come out the other end.

- **whisper.cpp** is the engine: fast C++ code that does those multiplications.
- **whisper-rs** is the bridge that lets our Rust code call whisper.cpp.
- The model came from the **official whisper.cpp page** on Hugging Face, pinned to one exact
  version (commit `5359861c`), and its **sha256 fingerprint** was checked after download.

## What Whisper does with our samples

```
16 kHz samples ──► spectrogram ──► encoder ──► decoder ──► "Hello, this is me..."
                  (a picture of     (understands  (writes text one
                   pitch over time)  the sound)    word-piece at a time)
```

1. **Spectrogram:** the sound becomes a picture: time left to right, pitch bottom to top,
   loudness as brightness. Speech has a very recognisable "look".
2. **Encoder:** reads the whole picture and builds an understanding of it.
3. **Decoder:** writes the text one small piece ("token") at a time, each time asking "given
   the sound and what I've written so far, what comes next?"

## The trait: one shape for every engine

```rust
pub trait Transcriber: Send {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String>;
    fn model_id(&self) -> &str;
}
```

A **trait** is a promise: "anything that is a `Transcriber` can do these two things". Whisper
keeps that promise now; Parakeet will keep it in lesson 09. The rest of mello only ever talks
to "a `Transcriber`", so adding an engine never means changing the hotkey, typing or database code.

`Send` means "can be handed to another thread", which we'll need when transcription runs on
its own thread (lesson 06).

## The code, piece by piece

### Loading, once

```rust
if !path.exists() { anyhow::bail!("Model file not found: {}", path.display()); }
let ctx = WhisperContext::new_with_params(path_str, WhisperContextParameters::default())?;
```

Loading reads the 148 MB into memory (about 0.3 s). We do it **once at start-up**, never per
key press.

### Using the right number of CPU cores

```rust
let threads = cores.saturating_sub(1).clamp(1, 8) as i32;
```

Your i7 has 12 "logical cores". We use all but one (so the laptop stays responsive), capped at
8, because beyond that more cores barely help.

### Telling Whisper what we already know

```rust
params.set_language(Some("en"));   // don't guess the language: guessing costs time and mistakes
params.set_no_context(true);       // each clip stands alone; don't carry the last clip's words over
```

### A fresh "state" for each clip

```rust
let mut state = self.ctx.create_state()?;
state.full(params, audio_16k)?;
```

The **context** (`ctx`) holds the model's numbers and never changes. A **state** is the
scratch paper for one clip. A new state per clip means nothing from the last clip leaks into this one.

### Not believing words in silence

```rust
if segment.no_speech_probability() > NO_SPEECH_LIMIT { continue; }
```

Whisper learned from TV subtitles, and when it hears *nothing* it often writes something anyway
(our test got **"you"** from one second of silence). Whisper also scores each piece of text for
"how likely is it that nobody was speaking?" Above 0.6, we throw that piece away. Together with
the silence trimming from lesson 03, phantom words almost never get through.

## What went wrong while building this (and what it teaches)

1. **Ready-made bindings didn't fit Windows.** A C *type* can have different sizes on Linux and
   Windows. The bindings shipped with whisper-rs were made on Linux, so we installed LLVM and let
   it generate Windows-correct ones.
2. **It was 7× slower than it should be.** The first build took 14 s for 9 s of speech. The
   cause was that whisper.cpp had been compiled with *optimisation switched off*, because a
   build tool had replaced the usual flags. We put `-O2` back in `.cargo/config.toml`, and now
   it takes 1.9 s. The lesson: when native code is slow, look at the actual compiler flags first.

Both are written up in `docs/LESSONS.md`.

## Try it yourself

```powershell
cd C:\Users\Dell\mello
cargo run --release --example transcribe_file
```

It transcribes your last recording and prints the time taken. Then record something new with
`record_demo` (lesson 02) and run it again. Try:

- a sentence with a **number** ("meet me at 5:30"),
- a **name** (Whisper base.en may misspell it: it wrote "Musahedr" for your name),
- **mumbling** quietly, to see where it starts to fail.

`--release` matters: it builds the fast version of the code. Without it, Rust's own code runs
unoptimised too.
