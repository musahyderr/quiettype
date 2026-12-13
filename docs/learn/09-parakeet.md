# Lesson 09: Parakeet, a second brain for English

Files: `src/stt/parakeet.rs`, `src/stt/mod.rs` (`load_engine`), `build.rs`, `examples/compare.rs`.
Compare models on your voice: `cargo run --release --example compare`

## Same recording, two models

This is your own 13-second clip, run through both:

```
parakeet  1826 ms  Hello, hello, hello. Is this working? Hi, I'm gonna go and buy a laptop at
                   5:30 tomorrow with Ali Heather. ... one, one, two, three, four, five, six,
                   seven, eight, one, one, one, one, one, one.
whisper   3139 ms  Hello hello hello is this working hi I am gonna go buy a laptop at 530
                   tomorrow with Ali Hither ... 1 1 2 3 4 5 6 1 8 1 1 1 1
```

Parakeet is faster **and** keeps what you actually said: every repeat, "5:30", "seven", the name.

## Why they behave differently

**Whisper is an encoder-decoder.** The *encoder* listens to the whole clip, then the *decoder*
**writes** a sentence about it, one word at a time, each word chosen partly by "what sentence
would sound right here?". That's why it tidies: it learned from subtitles, so a "nice" sentence
often wins over the exact one. Repeated words look like a mistake to it, so it merges them.

**Parakeet is a transducer.** It walks through the sound in small steps, and at each step a small
*joiner* decides "is a word piece being said right now, and which one?". It isn't composing a
sentence, it's **marking down what it hears as it goes**. So ten hellos give ten hellos.

That's why the model has three files:

| File | Job |
|---|---|
| `encoder.int8.onnx` (652 MB) | turns sound into a stream of "what's being said here" |
| `decoder.int8.onnx` (7 MB) | remembers what was written so far |
| `joiner.int8.onnx` (2 MB) | combines the two: next word piece, or nothing |
| `tokens.txt` | the list of word pieces, e.g. `▁hel`, `lo` |

`int8` means each number in the model is stored in 1 byte instead of 4. The file is 4× smaller
and runs faster, with almost no loss in accuracy.

Parakeet still adds commas and capitals, because it was trained on punctuated text. But it adds
them around **your** words; it doesn't swap the words.

## What ONNX is

Whisper runs on whisper.cpp, code written for that one model. Parakeet was made with NVIDIA's
own tools, then **exported to ONNX**: a standard file format for AI models, like PDF for
documents. Any ONNX "reader" can run it. We use **sherpa-onnx**, made by the same team that did
the export, which wraps Microsoft's **ONNX Runtime** (the reader itself).

## How the trait made this one file

Remember the `Transcriber` trait from lesson 04:

```rust
pub trait Transcriber: Send {
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String>;
    fn model_id(&self) -> &str;
}
```

`ParakeetEngine` just fills in those two functions:

```rust
fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String> {
    let stream = self.recognizer.create_stream();          // fresh for every clip
    stream.accept_waveform(16_000, audio_16k);             // hand over the samples
    self.recognizer.decode(&stream);                       // run the model
    let result = stream.get_result().ok_or_else(...)?;     // read the text
    Ok(result.text.trim().to_string())
}
```

And `load_engine` picks by the catalog's `family`:

```rust
match info.family {
    "whisper"  => Ok(Box::new(WhisperEngine::load(...)?)),
    "parakeet" => Ok(Box::new(ParakeetEngine::load(...)?)),
    ...
}
```

The hotkey, microphone, worker, typing and database didn't change at all. They only ever talk
to "a `Transcriber`". That's the payoff of designing the seam early.

## A Windows trap we hit (worth remembering)

Windows ships its own tiny, unrelated `System32\onnxruntime.dll`. Our test programs live in a
different folder from our real DLLs, so Windows picked the System32 one and the program
couldn't even start (error `0xc000007b`).

The fix is in `build.rs`: the sherpa-onnx DLL is **delay-loaded**. Windows only loads it the
first time Parakeet is used, and right before that, `point_windows_at_runtime()` tells Windows
exactly which folder to use (`SetDllDirectoryW`). Bonus: if you use Whisper, these DLLs are
never loaded at all.

The DLLs themselves come from sherpa-onnx's official GitHub release. The archive was checked
against the sha256 fingerprint GitHub publishes for it before the build was allowed to use it.

## Try it yourself

1. Close mello (Ctrl+C in its terminal).
2. Ask mello to let you choose the model again (your history is kept):

   ```powershell
   cargo run --release -- --choose-model
   ```

3. Press Enter for **Parakeet (recommended)**. It downloads
   about 660 MB once.
4. Close it, then run `cargo run --release --example compare`, hold Right Ctrl, and speak. You'll
   see both models' text and times for every clip.
