# Lesson 08: Choosing and downloading models, safely

Files: `src/catalog.rs` (the list), `src/download.rs` (the downloader), `src/setup.rs` (first run),
`src/stt/mod.rs` (`load_engine`).

## The first run, from your side

```
Which language will you speak?
  1. English
Choose a number [1]:

Choose a speech model (downloaded once, then mello works offline):
  1. Whisper small (English), 488 MB
     Good all-rounder if Parakeet struggles with your voice.
  2. Whisper base (English), already downloaded
     Small and quick download, for older or slower laptops.
Choose a number [1]:
```

Your answers are saved in the `settings` table (lesson 07), so the next start skips straight to
`Ready`. You see only models for **your** language, never a list of 50+.

Parakeet, the recommended English model, is in the catalog but **not offered yet**: mello only
offers models it can actually run (`stt::can_run`), and Parakeet's engine arrives in Task 9.
Without that rule, pressing Enter would download 660 MB you couldn't use.

## The catalog: a fixed list with fingerprints

Each model in `catalog.rs` says exactly where every file comes from and what it must be:

```rust
ModelFile {
    name: "ggml-base.en.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c…/ggml-base.en.bin",
    size_bytes: 147_964_211,
    sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
}
```

- **Pinned URL.** `resolve/5359861c…` names one exact version. `resolve/main` would mean "whatever
  is there today", which could change under us. A test refuses `main`.
- **sha256 fingerprint.** A 64-character code computed from every byte of the file. Change one
  byte and the fingerprint changes completely. It's how mello knows the file is the real one.
- **Original makers only.** Whisper comes from the whisper.cpp project; Parakeet is NVIDIA's,
  exported by sherpa-onnx. A test makes sure no Handy source ever slips in.
- **Credit.** Parakeet's licence (CC BY 4.0) requires naming its makers, so each model carries a
  `credit` line that mello prints after downloading.

## The downloader: four rules

```
 1. Already here and fingerprint matches? → done, no internet used.
 2. Write a line to privacy_log  ("huggingface.co · model download · whisper-small-en")
 3. Stream into  ggml-small.en.bin.part, hashing every chunk as it arrives
 4. Size right AND fingerprint right? → rename .part to the real name
    Anything wrong?                   → delete the .part, report the error
```

So a file under its **real name is always complete and correct**. If the Wi-Fi drops halfway, or
a server sends the wrong file, nothing broken is left for mello to load. The tests cover each
case with a tiny pretend web server on your own laptop: interrupted download, wrong fingerprint,
server error ("404"), and a file that's already there.

Two extra guards:
- If a server sends **more** bytes than the catalog says, the download stops at once. It can't
  fill your disk.
- The privacy line is written **before** the first byte is fetched, so the receipt can never
  miss a download, even one that later fails.

## Checked again every time it loads

```rust
pub fn load_engine(info: &ModelInfo, dir: &Path) -> anyhow::Result<Box<dyn Transcriber>> {
    for f in info.files {
        verify(&dir.join(f.name), f.sha256)?;   // re-read the whole file, every start
    }
    ...
}
```

mello never trusts "it was fine last time". If the file got damaged on disk (remember the D:
drive), it refuses to load it and says so, instead of crashing or typing nonsense. Re-reading
148 MB takes about half a second at start-up, which is worth it.

## Try it yourself

1. Close mello if it's running, then start it: `cargo run --release`.
2. Answer `1` for English. Pick **2. Whisper base**: it says *already downloaded*, so it starts
   straight away with no internet.
3. Close and start again: no questions this time.
4. Curious? Run `cargo run --example history` to see your dictations, now saved.
