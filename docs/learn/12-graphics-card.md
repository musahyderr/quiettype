# Lesson 12: The graphics card

Files: `Cargo.toml` (`gpu` feature), `src/stt/mod.rs` (`Device`, `load_engine_on`),
`src/setup.rs` (`load_fastest`), `assets/timing-speech.pcm`, `scripts/build-gpu.cmd`,
`examples/device_check.rs`.

## Why

Whisper turbo is slow on a processor: about 11 s for a 10 s Hindi sentence on your laptop.
Most of that time goes on big multiplications of tables of numbers. A graphics card is built for
exactly that work, with hundreds of small cores side by side instead of 6 big ones.

mello talks to the card through **Vulkan**, a standard way to run work on graphics cards that
NVIDIA, AMD and Intel all support. (CUDA would only work on NVIDIA.)

## Two kinds of build

The graphics-card code is a Cargo **feature**: an optional part you switch on when building.

```toml
[features]
gpu = ["whisper-rs/vulkan"]
```

- `cargo build --release` gives the plain build. It runs everywhere and uses the processor.
- `scripts\build-gpu.cmd` gives the graphics-card build. It needs the Vulkan SDK on the
  building machine. That's the toolkit that turns the card's small programs ("shaders") into
  something the card can run.

Why a script and not just `cargo build --features gpu`? Two Windows surprises (see
`docs/LESSONS.md`):
1. Building the Vulkan part creates file paths over 263 characters long, and Windows' usual
   limit is 260. The script builds into a short folder (`%USERPROFILE%\mt`) with **Ninja**, a
   build runner that creates far fewer deep folders than Visual Studio's MSBuild.
2. Ninja needs Visual Studio's compiler settings loaded first, so the script calls `vcvars64.bat`.

## Faster isn't automatic

A graphics card isn't always faster. Measured on your laptop, with Hindi on Whisper turbo:

| Where | Time per 10 s clip | Words wrong |
|---|---|---|
| Processor, 8 threads | 11.0 s | 29.3% |
| Intel UHD (built-in graphics) | 15.5 s | 29.5% |

The built-in Intel chip is *slower* than the processor. A separate NVIDIA or AMD card would be
much faster. Your Quadro P620 can't be measured yet: Windows has switched it off with error 43.

So mello **measures** instead of guessing. The first time a Whisper model loads in a
graphics-card build, `setup::load_fastest`:

1. loads the model on the processor and times one sentence (after a warm-up run);
2. loads it on the graphics card and times the same sentence;
3. keeps the graphics card only if it is at least **10% faster** (`stt::faster`), because a near
   tie goes to the processor, the path every language was tested on;
4. saves the answer in `settings` as `device:<model id>`, so next time it just loads.

If there's no usable card, whisper.cpp quietly runs on the processor, both timings come out
about the same, and the processor wins.

## A lesson inside the lesson: time real speech

The first version timed a 5-second gliding tone. It said the Intel chip was **three times
faster** (5.6 s against 18.6 s). Real speech said the opposite (15.5 s against 11.0 s).

Why? Whisper is trained on speech. Given a tone, it invents long strings of text, and writing
text word by word (the "decoder") is the part that suits processors best. The tone measured
Whisper's confusion, not the device.

So mello now times with one real spoken sentence: 8.8 seconds, from the same FLEURS test set,
licensed CC BY 4.0 and credited in `assets/CREDITS.md`. With it, the check picks the processor
on your laptop, matching the full test.

**Rule:** benchmark with input shaped like the real thing.

## Overrides

- `MELLO_DEVICE=cpu` or `MELLO_DEVICE=gpu` forces one device, for testing, or for anyone whose
  card misbehaves.
- `cargo run --release --features gpu --example device_check -- whisper-large-v3-turbo-q8 hi`
  forgets the saved answer and runs the check again.

## Starting on PCs without Vulkan

The card build needs one function from `vulkan-1.dll`, a file that comes with graphics drivers.
Almost every PC has it, but an old PC or a virtual machine might not. Normally Windows loads
every needed DLL *before* a program starts, and a missing one means the program won't open.

So `build.rs` marks `vulkan-1.dll` as **delay-loaded** (the same trick used for Parakeet's DLL):
Windows loads it the first time it's needed, and asks mello first. Windows lets a program
answer through a hook with a fixed name, `__pfnDliNotifyHook2`; mello's is in
`src/stt/vulkan.rs`. It:

1. loads the real file only from Windows' own `System32` folder, never a stray copy;
2. if the file isn't there, or `MELLO_DEVICE=cpu` is set, hands whisper.cpp a **stand-in**
   that answers "Vulkan couldn't start". whisper.cpp already handles that answer: it skips the
   card and runs on the processor.

One subtle point: whisper.cpp asks for Vulkan while it starts up even when mello wants the
processor. Without the stand-in, a missing DLL would crash mello even on the CPU path.

How it was checked: `dumpbin /imports` lists `vulkan-1.dll` under "delay load imports". A
normal run loads it from `C:\Windows\System32`; a run with `MELLO_DEVICE=cpu` loads no
Vulkan file at all. That's the same path a PC without Vulkan takes. So `MELLO_DEVICE=cpu`
now also protects anyone whose graphics driver crashes: mello never touches the card.

## Not done yet

- **A real card's numbers.** Once the Quadro works (or someone with an NVIDIA or AMD card runs
  `language_check` on a graphics-card build), add the timings to `docs/languages.md`.
