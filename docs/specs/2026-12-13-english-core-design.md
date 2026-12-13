# Phase 1: English core (design, 2026-12-13)

Status: **approved by the owner, 2026-12-13.** The owner's conditions: keep the database organised
and clean, teach every block, and never push anything private.

## Intent

Rebuild Quiet Type's heart from scratch, in code the owner understands line by line: hold
**Right Ctrl**, speak English, let go, and the words are typed where the cursor is. The owner
learns each block as it is built. Looks, themes, the mercury pill and other languages come later.

## Goals

- Works end to end for English on this Windows laptop, fully offline after one model download.
- Every block is small, runs on its own, and comes with a lesson in `docs/learn/`: what code runs,
  in what order, and why.
- A clean SQLite database from day one (schema below), upgraded only by numbered migrations.
- The user only ever sees the models for **their** language: about 3 per language, one marked
  recommended. Never a list of 50.

## Non-goals (for this phase)

- Visual design: settings window, themes, logo, pill (phase "Design", later).
- Languages other than English (phase 2).
- Translation and professional rewrite (phases 3 and 4).
- Encryption of history (comes back from the old design once history exists).
- An installer.

## Anti-goals (a failure even if it works)

- Any file, code or model conversion taken from Handy or transcribe.cpp.
- Any network use other than downloading a model the user chose, and every download is written
  to the privacy log.
- Code the owner can't follow: no big framework that hides what happens.

## Approaches considered

1. **Rust, command-line first, with libraries for each block** (chosen). A small program with no
   window at first: it starts, listens for Right Ctrl and types text. Each block is one Rust file.
   A window gets added later, in the Design phase. Easiest to learn from and to test.
2. **Rust + Tauri window from the start.** Looks finished sooner, but half the work goes into the
   web UI before speech even works, and that's the part the owner wants to leave for later.
3. **C# / .NET.** Very good Windows support, but the speech libraries are weaker and there's a
   memory-cleanup pause, which hurts a tool that has to start recording the instant a key goes down.

## The blocks, in build order

Each block is one lesson and one small, tested step.

| # | Block | What it does | Library |
|---|---|---|---|
| 1 | Hotkey | Sees Right Ctrl go down and up, in any app | `windows` (low-level keyboard hook) |
| 2 | Microphone | Records while the key is held; saves a WAV to check by ear | `cpal`, `hound` |
| 3 | Audio prep | Converts to 16 kHz mono and trims silence at both ends | `rubato`, our own energy check |
| 4 | Speech to text | Loads a model and turns a WAV into text | `whisper-rs` (whisper.cpp, MIT) |
| 5 | Typing | Puts the text at the cursor (clipboard + Ctrl+V, old clipboard restored) | `windows`, `arboard` |
| 6 | Wire it up | Blocks 1 to 5 on separate threads joined by channels, so the key never lags | std channels |
| 7 | Database | Opens `mello.db`, runs migrations, saves each transcript | `rusqlite`, `rusqlite_migration` |
| 8 | Model catalog + download | Shows the models for the chosen language, downloads one, checks its fingerprint | `ureq`, `sha2` |
| 9 | Parakeet | Adds NVIDIA Parakeet (fast, accurate English) beside Whisper | `sherpa-rs` (sherpa-onnx, Apache-2.0) |

## English models offered (from the original makers only)

| Model | Size | Why |
|---|---|---|
| Parakeet TDT 0.6B (sherpa-onnx int8 export of NVIDIA's release) | ~640 MB | **Recommended:** fastest and most accurate |
| Whisper small.en (official whisper.cpp file) | ~490 MB | Good fallback |
| Whisper base.en (official whisper.cpp file) | ~150 MB | Small and quick, for weak laptops |

Whisper comes first (block 4) because it's the simplest to learn on. Parakeet joins in block 9.

## Database (`mello.db`, phase 1 tables)

```
meta         key TEXT PRIMARY KEY, value TEXT
settings     key TEXT PRIMARY KEY, value_json TEXT
models       id TEXT PRIMARY KEY, family, language, display_name, file_name, size_bytes,
             sha256, licence, source_url, recommended INTEGER, installed_at
transcripts  id INTEGER PRIMARY KEY, created_at, duration_ms, language, model_id,
             text, latency_ms, app_name
privacy_log  id INTEGER PRIMARY KEY, at, host, purpose, detail
```

A model can be several files (Parakeet is four: encoder, decoder, joiner, tokens), so the file
list sits in its own table instead of in `models`:

```
model_files  model_id TEXT REFERENCES models(id) ON DELETE CASCADE, file_name, size_bytes, sha256,
             PRIMARY KEY (model_id, file_name)
```

Later phases add `modes`, `app_profiles` and `vocabulary`, and move `text` into encrypted fields.

## Nothing private in git

- Never committed: databases, recordings (`.wav`), model files, build output, `.env`, tokens.
- A local pre-commit check (`scripts/check-private.ps1`) blocks any of those, any file over 5 MB,
  and any text that looks like a token, key or personal email address.
- All app data lives in `%LOCALAPPDATA%\mello\`, outside the repo. Tests use a temp folder and
  never touch the real microphone, clipboard or data folder.
The `sha256` is checked again every time a model loads, never trusted from the table.

## Where things live

- Code: `C:\Users\Dell\mello` → private GitHub repo `musahyderr/mello`. Push after every session.
- Lessons: `docs/learn/01-hotkey.md`, `02-microphone.md`, and so on.
- Data: `%LOCALAPPDATA%\mello\` (`mello.db`, `models\`).

## Left to the builder

Thread layout details, error messages, the silence threshold (tuned by ear in block 3), and
how lessons are worded.
