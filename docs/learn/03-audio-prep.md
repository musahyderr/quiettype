# Lesson 03: Audio prep: getting the recording ready for the model

File: `src/audio/prep.rs`. Try it: `cargo run --example record_demo` (it now saves two files).

## Why the recording needs preparing

Your microphone records **stereo at 48 000 samples a second**. Speech models were trained on
**mono at 16 000 samples a second**, and they hear anything else wrongly: too fast, too slow, or
garbled. Models also *invent* words from long silence (Whisper famously "hears" "Thank you."
in an empty room). So before a recording reaches the model, three things happen:

```
 Recording (48 kHz, stereo, with silence at both ends)
     │
     ├─ 1. to_mono        two channels → one
     ├─ 2. resample       48 000 → 16 000 samples a second
     ├─ 3. trim_silence   cut the quiet parts at the start and end
     └─ 4. length check   less than 0.3 s left? It was a tap: skip it
     ▼
 16 kHz mono speech, ready for the model
```

All four are in one function, `prepare`. It returns `Option`: `Some(samples)` means "ready",
`None` means "too short, don't bother the model".

## 1. Stereo to mono

```rust
samples.chunks_exact(ch).map(|frame| frame.iter().sum::<f32>() / ch as f32).collect()
```

Stereo numbers alternate `L R L R ...`. `chunks_exact(2)` groups them into pairs `[L, R]`, and
for each pair we take the average. Read it left to right: *split into pairs → for each pair,
add up and divide by 2 → collect into a new list.* This chain style (`.map().collect()`)
appears all over Rust.

## 2. Resampling: changing the sample rate

```
48 000 Hz: ● ● ● ● ● ● ● ● ● ● ● ●    (12 dots for some stretch of time)
16 000 Hz: ●     ●     ●     ●          (4 dots for the same stretch)
```

Going from 48 000 to 16 000 means keeping one number for every three, but not by simply
throwing two away. That would let high-pitched noise fold back into the speech as a hiss
(called *aliasing*). The `rubato` library does it properly: it filters out the sounds too
high for 16 kHz to hold, then computes the new samples. One second stays one second; only
the number of dots changes. The tests check this for both 48 000 Hz and 44 100 Hz microphones.

## 3. Trimming silence

How does the computer know what's "quiet"? It measures loudness in small slices:

```rust
let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
rms >= threshold_rms     // loud enough to be speech?
```

**RMS** ("root mean square") is the standard way to measure average loudness:
1. square every number (so negative swings count too),
2. average them,
3. take the square root.

We cut the sound into **20 ms slices**, find the first and last slice louder than `0.01`, and
keep everything between them, plus **150 ms of padding** on each side:

```
 quiet quiet quiet [pad| h e l l o   t h e r e |pad] quiet quiet
                    ▲ first loud slice  last loud ▲
```

Without the padding, soft word edges ("**h**ello", "the**re**") would be clipped off, and the
model would mishear them.

`let (Some(&first), Some(&last)) = (...) else { return Vec::new(); };` is Rust for: "if there's
a first and last loud slice, name them; otherwise there was no speech, so return an empty list."

## 4. The length check

Less than 0.3 s of speech after trimming is almost always an accidental tap, so `prepare`
returns `None`, and the model is never woken up for nothing. Test: `too_short_is_skipped`.

## The numbers we chose (and can tune later)

| Setting | Value | If too low | If too high |
|---|---|---|---|
| `DEFAULT_SILENCE_RMS` | 0.01 | background noise counts as speech | quiet speech gets cut |
| `PAD_SECS` | 0.150 | word edges clipped | more silence left in |
| `MIN_SPEECH_SECS` | 0.3 | taps get sent to the model | short words like "yes" get skipped |

## Try it yourself

1. `cargo run --example record_demo`, then click into Notepad.
2. Hold Right Ctrl, **wait two seconds in silence**, say a sentence, wait two seconds, let go.
3. Open `%LOCALAPPDATA%\mello\debug` and play both files:
   - `last.wav`: everything, silence included.
   - `last-16k.wav`: just your sentence. It sounds a bit duller, because 16 kHz can't hold the
     highest sounds, but it's perfectly clear speech.
4. Tap Right Ctrl quickly. It should say *too short … would be skipped*.

If you ever see `microphone error: A buffer underrun or overrun occurred`, Windows' sound
system briefly couldn't keep up (often right at start-up). If your recordings still sound
right, it's harmless.
