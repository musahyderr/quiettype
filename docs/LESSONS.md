# Lessons

One entry per surprise: what happened, why, the fix, and the rule that prevents it next time.

## 2026-12-13: lost the D: drive
- **What happened:** the D: drive died and took the local Quiet Type checkout and its build files with it.
- **Why:** the only local copy lived on one disk.
- **Fix:** the code was on GitHub, so nothing was lost.
- **Rule:** push at the end of every working session. Never keep the only copy on one disk.

## 2026-12-13: Cargo still pointed at the dead drive
- **What happened:** the first `cargo test` failed with "Cannot create a file when that file already exists".
- **Why:** `~/.cargo/registry` and `~/.cargo/git` were junctions (folder shortcuts) to `D:\cargo-cache`, which died with the D: drive.
- **Fix:** removed the two junctions. Cargo recreated them as normal folders on C:.
- **Rule:** after losing a drive, search for links and settings that point at it (`Get-ChildItem -Force | Where LinkType`) before blaming the code.

## 2026-12-13: whisper-rs's ready-made bindings don't fit Windows
- **What happened:** with `WHISPER_DONT_GENERATE_BINDINGS` set, the build failed with "attempt to compute `12_usize - 16_usize`, which would overflow".
- **Why:** the bundled `bindings.rs` was generated on Linux, where some C types (like `fpos_t`) have different sizes than on Windows.
- **Fix:** installed LLVM (for libclang) so the bindings are generated on this machine.
- **Rule:** bundled C bindings are platform-specific; on Windows, generate them.

## 2026-12-13: whisper.cpp built with optimisation OFF (14 s for 9 s of speech)
- **What happened:** transcription took 14 s; one thread took 73 s for 5 s of audio.
- **Why:** the `cmake` crate overwrites `CMAKE_C_FLAGS_RELEASE` with its own list, which has no `-O2` on MSVC, so Visual Studio compiled with `<Optimization>Disabled</Optimization>`.
- **Fix:** `.cargo/config.toml` sets the RELEASE and RELWITHDEBINFO flags back to `-O2`. Now 1.9 s.
- **Rule:** when native code is slow, check the actual compiler flags (CMakeCache / vcxproj) before tuning anything else.

## 2026-12-13: Whisper hears "you" in silence
- **What happened:** the test `silence_gives_no_words` got "you" from one second of zeros.
- **Why:** Whisper was trained on subtitles, and on empty audio it guesses common filler words.
- **Fix:** drop any segment whose `no_speech_probability` is above 0.6 (plus silence trimming before the model).
- **Rule:** never trust a speech model's output on silence; test it explicitly.

## 2026-12-13: a download "succeeded" but the app couldn't find it
- **What happened:** the Whisper model was downloaded and its fingerprint checked from Claude's tools, yet `transcribe_file` in the owner's terminal said "Model file not found".
- **Why:** Claude's commands run in a sandbox that keeps its own private copy of `AppData\Local` for writes. Files written there never reached the real folder. Files inside the repo folder, `C:\Users\Dell\tools` and `~/.cargo` were real.
- **Fix:** downloaded again through the owner's own terminal (`target\get-whisper-base-en.ps1`).
- **Rule:** anything mello's data folder must hold is written by mello itself or from the owner's terminal, then checked from the owner's terminal, not only from Claude's.
