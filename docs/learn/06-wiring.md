# Lesson 06: Wiring it up: the whole journey of one Right Ctrl press

Files: `src/main.rs`, `src/pipeline.rs`, `src/instance.rs`, `src/audio/mute.rs`.
Run it: `cargo run --release`

This is the lesson where every block comes together. Read it slowly: once this timeline makes
sense, you understand mello.

## Three threads, two channels

```
 ┌──────────────┐   KeyEvent    ┌──────────────┐     Job      ┌──────────────────────────┐
 │ hotkey thread│ ────────────► │ main thread  │ ───────────► │ worker thread            │
 │ (lesson 01)  │  key channel  │ mic on / off │  job channel │ prep → Whisper → clean   │
 └──────────────┘               └──────────────┘              │ → paste (lessons 03-05)  │
                                                              └──────────────────────────┘
```

- **Why not do it all on one thread?** Whisper takes about 2 seconds. If the thread watching
  the keyboard were busy transcribing, it couldn't notice your next press, and Windows would
  even remove our keyboard hook for being too slow (lesson 01).
- **Why channels?** A channel is a queue between threads. If you dictate twice quickly, the
  second recording **waits in the job channel** until the worker finishes the first, so it's
  never lost or mixed in. Test: `jobs_run_in_order`.

## The timeline of one press

```
 time   thread   what happens                                         code
 ─────  ───────  ───────────────────────────────────────────────────  ─────────────────────────
 0 ms   hotkey   Windows calls keyboard_hook (Right Ctrl down)        hotkey.rs
        hotkey   KeyState says "new press" → send KeyEvent::Down      tx.send(event)
 ~0 ms  main     receives Down → recorder.start() (switch on)         main.rs: KeyEvent::Down
        audio    cpal fills the buffer ~100 times a second            capture.rs: build()
  ...   (you talk)
 4 s    hotkey   Right Ctrl up → send KeyEvent::Up
        main     recorder.stop() → takes all the samples              main.rs: KeyEvent::Up
        main     pure zeros? → explain (muted?) and reopen the mic    explain_silence()
        main     otherwise → job_tx.send(Job { recording, ... })
        worker   receives the Job                                     pipeline.rs: run_worker
        worker   prepare: mono → 16 kHz → trim silence               prep.rs
        worker   Whisper turns the samples into text (~1-2 s)         whisper.rs
        worker   clean_text removes [BLANK_AUDIO] etc.                typing.rs
 ~6 s   worker   type_text: clipboard → Left Ctrl+V → restore         typing.rs
        Notepad  your words appear
```

The number printed after `typed in` is the time from letting go of the key to the text being
ready: your waiting time.

## `pipeline.rs`: the worker, and why it never crashes

```rust
pub enum Outcome {
    Typed { text, duration_ms, latency_ms, model_id },
    Skipped(&'static str),   // "too short", "silent", "no words"
    Failed(String),          // something went wrong with this clip only
}
```

`process()` turns every possible problem into an `Outcome` instead of crashing. A failed clip
prints `failed: …` and the very next press works normally. Test: `engine_error_does_not_stop_worker`.

**The trick that made it testable:** `run_worker` doesn't type or print anything itself. It
hands each `Outcome` to a `sink`, a function passed in from outside. The real app's sink pastes
the text; the tests' sink just collects outcomes into a list. And the tests use a **pretend
engine** (`Fake`) that answers "clip 1", "clip 2"… instantly, so the pipeline's logic is tested
without loading Whisper. That's the payoff of the `Transcriber` trait from lesson 04.

## The three safety nets (from what went wrong earlier)

Earlier you ran into two copies of the demo recording at once, and a muted microphone. The app
now handles both:

1. **Only one copy** (`instance.rs`). On start, mello asks Windows for a *named mutex*, a lock
   with a name that every copy asks for. The first copy gets it; a second copy is told "that
   name already exists", prints *mello is already running* and quits. When the first copy
   exits, Windows frees the lock automatically.
2. **"Your microphone is muted"** (`audio/mute.rs`). mello asks Windows' audio system
   (`IAudioEndpointVolume::GetMute`) whether the default microphone is muted, at start-up and
   whenever a recording comes back as pure zeros.
3. **A dead microphone stream gets reopened.** If a recording is exact zeros and the mic
   *isn't* muted, the stream has died, so mello opens the microphone again.

Plus a fourth, smaller one: microphone warnings are printed **at most once every 10 seconds**
with a count, instead of hundreds of lines.

## Try it yourself

1. Make sure no old copies are running (close any `record_demo` windows).
2. Run:

   ```powershell
   cd C:\Users\Dell\mello; cargo run --release
   ```

3. Click into Notepad. Hold Right Ctrl, say a sentence, let go. Watch it appear.
4. Experiments:
   - Dictate twice in a row quickly: both appear, in order.
   - Tap Right Ctrl briefly: the terminal says `skipped: too short`.
   - Copy some text first (Ctrl+C), dictate, then paste (Ctrl+V): your copied text is still there.
   - Open a second terminal and run `cargo run --release` again: *mello is already running*.
   - Mute the mic, then dictate: you get the "muted" message.
