# Lesson 02: The microphone: catching your voice

File: `src/audio/capture.rs`. Try it: `cargo run --example record_demo`.

## What sound looks like to a computer

A microphone measures air pressure many thousands of times a second. Each measurement is one
number, called a **sample**, between -1.0 (pushed one way) and 1.0 (pushed the other). Silence
is a row of numbers near 0. A loud "Hello!" is numbers swinging far from 0.

```
silence:  0.00  0.01 -0.00  0.01  0.00 ...
speech:   0.12  0.40  0.31 -0.22 -0.45 ...
```

- **Sample rate**: how many samples per second. Your mic probably uses 48 000 (shown when the
  demo saves).
- **Channels**: 1 = mono, 2 = stereo. In stereo the numbers take turns: left, right, left, right...

So 3 seconds of stereo at 48 000 Hz is 3 × 48 000 × 2 = **288 000 numbers**. That's all a
recording is: a long list of `f32` (decimal numbers).

## The library: `cpal`

`cpal` talks to Windows' sound system for us. We say "open the default microphone", and from
then on cpal **calls our function about 100 times a second**, each time handing over the latest
small batch of samples. We don't ask for sound; sound arrives and our function decides what to
do with it.

## The code, piece by piece

### 1. A clear error instead of a crash

```rust
fn pick_input(device: Option<cpal::Device>) -> anyhow::Result<cpal::Device> {
    device.ok_or_else(|| anyhow::anyhow!("No microphone found. Plug one in or check Windows sound settings."))
}
```

`Option` means "maybe there's one, maybe not". Windows might have no microphone at all.
`ok_or_else` turns "not" into a friendly error. The test `no_device_is_an_error_not_a_panic`
checks exactly this.

### 2. Open the microphone once, record with a switch

```rust
pub struct Recorder {
    _stream: cpal::Stream,          // the open microphone
    buffer: Arc<Mutex<Vec<f32>>>,   // where samples pile up
    recording: Arc<AtomicBool>,     // the on/off switch
    ...
}
```

Opening a microphone takes a moment (sometimes 100+ ms). If we opened it each time you pressed
the key, your first word would be cut off. So we **open it once at start-up and leave it
running**, and only *save* samples while the switch is on:

```rust
move |data: &[T], _info| {
    if recording.load(Ordering::Relaxed) {        // switch on?
        let mut buf = buffer.lock()...;           // take the buffer
        buf.extend(data.iter().map(|s| s.to_sample::<f32>()));   // add this batch, as f32
    }
}
```

That closure is the function cpal calls about 100 times a second.

### 3. Sharing between threads: `Arc`, `Mutex`, `AtomicBool`

cpal calls our closure on **its own thread** (the audio thread), while `start()` and `stop()`
run on the **main thread**. Two threads touching the same data need care:

| Tool | Plain words |
|---|---|
| `Arc<...>` | "Shared ownership": both threads hold the same buffer and switch, and it's freed only when both are done. |
| `Mutex<...>` | A lock: only one thread can touch the buffer at a time, so the main thread never reads it half-written. |
| `AtomicBool` | A true/false that both threads can read and flip safely without a lock. Perfect for a switch. |

### 4. Start and stop

```rust
pub fn start(&mut self) { buffer.clear(); recording = true; }
pub fn stop(&mut self) -> Recording { recording = false; take the buffer; }
```

`std::mem::take` grabs the whole list and leaves an empty one behind, which is fast and copies nothing.

### 5. Different microphones, different number formats

Some microphones give decimals (`f32`), others whole numbers (`i16` from -32768 to 32767, and so on).
`build::<T>` is **generic**: one function written once, used for any format `T`. The line
`f32: FromSample<T>` means "only for formats that can be converted to f32", and
`to_sample::<f32>()` does the conversion. Everything after this block only deals with `f32`.

## How it joins block 1

In `examples/record_demo.rs`:

```
Right Ctrl Down ──► recorder.start()      switch on, buffer cleared
   (you talk)       cpal fills the buffer, ~100 batches a second
Right Ctrl Up   ──► recorder.stop()       switch off, take the samples
                    save_wav(...)         write them to last.wav so you can listen
```

## Try it yourself

1. Close the old Quiet Type and Handy if they're running again.
2. `cargo run --example record_demo`
3. Click into Notepad, hold Right Ctrl, say a sentence, let go. The terminal prints something
   like `Saved 3.2 s (48000 Hz, 2 channel(s)) to C:\Users\Dell\AppData\Local\mello\debug\last.wav`.
4. Open that file (paste the path into File Explorer's address bar) and listen. Your voice should
   be clear and at normal speed.
5. Work it out: if it says 3.2 s at 48 000 Hz in stereo, how many numbers did we save?
   (Answer: 3.2 × 48 000 × 2 = 307 200.)
