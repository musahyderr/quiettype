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
- **Why:** Claude's commands run in a sandbox that keeps its own private copy of `AppData\Local` for writes. Files written there never reached the real folder. Files inside the repo folder, a tools folder in the home folder and `~/.cargo` were real.
- **Fix:** downloaded again through the owner's own terminal (`target\get-whisper-base-en.ps1`).
- **Rule:** anything mello's data folder must hold is written by mello itself or from the owner's terminal, then checked from the owner's terminal, not only from Claude's.

## 2026-12-14: Windows' own onnxruntime.dll stub broke the tests (0xc000007b)
- **What happened:** after adding sherpa-onnx (Parakeet), every test program exited with
  `0xc000007b` before running a single test.
- **Root cause:** Windows ships an unrelated 2.8 KB `System32\onnxruntime.dll`. Cargo runs test
  programs from a deeper folder than the one the DLLs are copied to, so Windows fell back to
  System32 and loaded the stub. (PATH comes after System32, so adding to PATH doesn't help.)
- **Fix:** `build.rs` delay-loads `sherpa-onnx-c-api.dll`; `stt::parakeet` calls `SetDllDirectoryW`
  with the folder holding the real DLLs before the first sherpa-onnx call.
- **Rule:** any native DLL whose name might also exist in System32 must be delay-loaded from an
  explicit folder. Never rely on the default DLL search order.

## 2026-12-14: Final review found four real gaps
- **Padding inflated a threshold.** The "at least 0.3 s of speech" check ran *after* 150 ms of
  padding was added on each side, so a 40 ms click passed. **Rule:** measure a quantity before
  any padding or decoration is added to it; test with a short burst inside a long silence.
- **Stored install state trusted over the files.** A model marked "installed" in the database
  was reused even when its file was damaged, so mello failed on every start. **Rule:** when a
  stored "it's fine" disagrees with the files, the files win; repair automatically, once.
- **"Dead mic" check missed the empty case.** An unplugged mic sends *no* samples, not zeros, and
  the reopen check only looked for zeros. **Rule:** list every way a source can fail (zeros,
  nothing, an error callback) and test each one.
- **Clipboard history leak.** Pasting via the clipboard put every dictation into Win+V history
  and cloud clipboard sync. **Rule:** clipboard text that's only a vehicle must be marked
  "exclude from monitoring".

## 2026-12-14: The Vulkan build hit Windows' 260-character path limit
- **What happened:** `cargo build --features gpu` failed inside whisper.cpp's Vulkan part with
  MSBuild errors MSB3491/MSB4018 ("exceeds the OS max path limit"). A shorter build folder alone
  wasn't enough.
- **Root cause:** whisper.cpp builds a helper program (`vulkan-shaders-gen`) as a nested CMake
  project. MSBuild's tracking files under it reach 263+ characters under `C:\Users\<name>\<repo>\target`.
- **Fix:** `scripts/build-gpu.cmd` builds with Ninja (`CMAKE_GENERATOR=Ninja`, after `vcvars64.bat`)
  into `%USERPROFILE%\mt`. After switching generator, delete `<target>\release\build\whisper-rs-sys`
  (CMake remembers the old generator).
- **Rule:** on Windows, native builds with nested CMake projects need a short build folder and
  Ninja; check path lengths before blaming the toolchain.

## 2026-12-14: A synthetic test sound picked the wrong device
- **What happened:** timing Whisper on a gliding tone said the Intel graphics chip was 3x faster
  than the processor; real speech showed it was 40% slower.
- **Root cause:** Whisper invents long text for non-speech, so the timing measured its
  word-by-word decoding (which suits processors), not the real workload.
- **Fix:** time with one real spoken sentence (`assets/timing-speech.pcm`, FLEURS, CC BY 4.0).
- **Rule:** benchmark with input shaped like the real thing; cross-check a quick timing against
  the full measurement before trusting it.

## 2026-12-14: The disk filled up twice during testing
- **What happened:** the NVIDIA installer couldn't unpack, and later a build failed with "No space
  left on device".
- **Root cause:** test build caches (`target\debug` 9.8 GB), test models (3.6 GB), the Vulkan SDK and
  a second build folder, on a 119 GB disk that was already nearly full.
- **Fix:** removed the test build cache and the test models not needed any more.
- **Rule:** check free space (`df -h /c`) before big downloads or builds; prefer one build
  folder; delete test models that aren't needed for the current measurement.

## 2026-12-14: The graphics-card build could not start without Vulkan
- **What happened:** `dumpbin` showed the `gpu` build loading `vulkan-1.dll` at start-up, so on a
  PC without it mello would not open, not even to use the processor.
- **Root cause:** whisper.cpp links Vulkan normally, and asks for it while starting up even
  when the card isn't wanted.
- **Fix:** delay-load `vulkan-1.dll`. A delay-load hook loads it only from System32, and when it
  is missing (or `MELLO_DEVICE=cpu` is set) hands over a stand-in that says "Vulkan couldn't
  start", which whisper.cpp already handles.
- **Rule:** an optional hardware library must never be a start-up dependency. Check with
  `dumpbin /imports`, and test the "missing" path by watching which DLLs the process loads.

## 2026-12-15: A test ran an old mello.exe and started a 661 MB download
- **What happened:** to try `mello --words` I ran `target\release\mello.exe` straight after
  `cargo test`. That file was from before the change, so it didn't know `--words`. It started
  first-run setup in the scratch data folder and began downloading Parakeet onto a nearly full disk.
- **Root cause:** `cargo test` builds the test programs, not the `mello.exe` you run.
- **Fix:** stopped it, deleted the partial download, ran `cargo build --release --bin mello`, and
  tried again.
- **Rule:** build the exact program before running it by path; when trying it, use a run that
  can't download (or check the program's date first).

## 2026-12-15: The word-list decoder costs time, so use it only when needed
- **What happened:** Parakeet's hotwords need "modified beam search". With 4 guesses open it was
  about 0.4 s slower per short sentence than the usual greedy search, even with an empty list.
- **Fix:** 2 guesses fixed the same words for half the cost, and the beam decoder is built only
  while the list has words. An empty list keeps the old speed.
- **Rule:** a feature most people don't use yet mustn't slow everyone down. Measure the
  feature's cost with it switched off, not just on.

## The pill "lagged": it was the words, not the drawing (2026-12-15)
- **What happened:** the owner said the pill lagged badly. I first slowed the animation and
  cut the model's threads, guessing the drawing was starved.
- **Root cause:** measuring showed the pill held 60 frames a second the whole time, even with
  the model running flat out. The lag was the pause after letting go: a 6-second preview was
  still running (about 0.8 s) and the final transcription had to wait behind it. A separate,
  one-time 83 ms hitch came from the graphics card preparing the shimmering word's effects the
  first time they appeared.
- **Fix:** 4-second previews (half a second at most to wait); a finishing animation so the
  wait reads as work; the effects drawn once, invisibly, when the pill loads.
- **Rule:** measure before changing anything that "feels slow". `MELLO_PILL_STATS=1` prints
  frames a second, stalls (frames over 50 ms late) and how late each preview arrives.

## The pill showed words you never said (2026-12-15)
- **What happened:** while speaking, the pill's live words jumped about and showed phrases that didn't match, though the typed text was right.
- **Root cause:** each preview transcribed only the last 4 s of what wasn't in a finished piece yet. That window started mid-word and left out the speech between the last piece and it, so whole stretches vanished from the pill and the cut-off start was misheard. Separately, the pill's word-by-word reveal could queue 1.2 s behind, on top of a once-a-second preview.
- **Fix:** previews cover everything not yet in a piece; to keep that short, a piece is cut between two words (the quietest slice) once about 7 s is waiting with no pause (`pieces::find_cut_within`). Previews every 0.6 s; the reveal never queues more than 0.32 s.
- **Rule:** a live preview must be built from the same audio the final uses, never a clipped window of it. Replay a real recording (`examples/preview_check`) and compare every preview with the final text.

## Cantonese "failed" though it was heard right (2026-12-15)
- **What happened:** SenseVoice scored 35% character errors on Cantonese.
- **Root cause:** it writes Simplified characters; the test sentences (and Hong Kong) use Traditional. The words were right, the script was not.
- **Fix:** Cantonese output goes through OpenCC's Simplified → Traditional tables (`stt::traditional`): 3.4%.
- **Rule:** before accepting a failing score, read a few said/heard pairs. Fix a systematic difference only when users would want the fix too (Hong Kong users do write Traditional); never loosen the scorer to make a number pass.

## More cuts, worse typed text (2026-12-15)
- **What happened:** after pieces were also cut between words (to keep the pill's preview short), a dictation came out garbled.
- **Root cause:** each cut leaves the model less context around the words next to it. On 80 s of unbroken speech, typed text cut only at pauses had 3.3% words wrong; also cut between words, 4.7–5.2%.
- **Fix:** two kinds of cut. Pieces (typed) only at real pauses; glimpses (pill only) between words. A glimpse never reaches the typed text.
- **Rule:** a speed-up for the preview must never change the audio the final text is made from. Score the typed text against what was said (`preview_check … said.txt`) before and after.

## Live words in the pill were guesses you never said (2026-12-15)
- **What happened:** even after the glimpse fix, the pill showed words that were never spoken, and stayed up too long.
- **Root cause:** a guess made while you are mid-word is often wrong ("No, hell no, hello" for "Hello, hello, hello"). No cutting rule fixes that; it is what guessing half a word looks like. Running the model during speech also takes the processor from the microphone, and a preview still running when you let go delays the text.
- **Fix:** the pill no longer shows live words (`control::LIVE_WORDS = false`): it listens, says "Transcribing", then "Done", and leaves in 1.25 s instead of 2 s. Pieces are still cut at pauses for long dictations. I also tried reading anything up to 15 s in one go: it did not change the 9 s test and made the 80 s one worse (4.7% against 3.3%), so it was dropped.
- **Then:** the words in the pill were missed (they show what mello heard while you speak), so they came back as a Settings switch, "Show your words" (on by default). A word now appears only when two guesses in a row agree on it. On the replay the pill went drop, drop, "No,", "Hello,", then the sentence, instead of "This", "No, hell no, hello.", "No, when I'm just playing it as".
- **Rule:** show the user only words the model is settled on; a single guess is not one. Measure a "context helps" idea before keeping it; one example is not proof.

## Text waited behind the pill's guess (2026-12-15)
- **What happened:** with words in the pill, letting go took about 2 s before the text was typed; with them off, 0.76 s.
- **Root cause:** a guess was asked for every 0.6 s, and each took up to 1.1 s, so the model was always busy. When you let go, your text waited for the running guess to finish.
- **Fix:** a new guess is asked for only once the last one has finished (`pipeline::guessing`). Tried and dropped: cutting the pill's text into short stretches between words so each guess is quick. Guesses fell to a few ms, but one bad cut fixed "No, hello well" in the pill for good.
- **Rule:** anything that runs on the same model as the final text must leave the model free when the user lets go. Count how busy it keeps the model, not just how long one run takes.

## The microphone dropped bits of speech (2026-12-15)
- **What happened:** the console printed "buffer underrun or overrun" warnings all the time, even with mello idle.
- **Root cause:** cpal asks Windows for the smallest microphone buffer (about 10 ms) unless told otherwise. When the capture thread was a moment late, Windows threw sound away (the warning is its "data discontinuity" flag). `mic_check`, 8 s with the model busy: 98.2–99.6% of the sound arrived, in 4–17 dropouts. Each dropout is a small hole cut out of a word.
- **Fix:** ask for a 100 ms buffer (`MELLO_MIC_BUFFER_MS`, default 100). Sound is still collected every 10 ms, so nothing waits longer. Same test: 100% arrived and no warnings in all five runs.
- **Rule:** a warning printed "all the time" is not harmless until it is measured. Count what actually arrives against what should have.

## Speaking from a distance jumbled words (2026-12-15)
- **What happened:** close to the laptop dictation was good; a little further away words came out jumbled.
- **Root cause:** not the model. Copies of an 80 s test made to sound far away (quieter, room noise, echo) showed it: quieter alone changed nothing (3.8% words wrong); with room noise mello typed 7.6%, while the model reading the same audio in one go got 3.8%. The pause-finder only counted a moment as a pause below 15% of the speaking level. From a distance the room's noise is above that, so no pause counted, and long dictations were cut every 20 s at a forced point inside a word. It also measured "the room" from the quietest fifth of the audio, which for someone who barely pauses is soft speech.
- **Fix:** a pause is below 35% of the speaking level, and the room is measured from the quietest twentieth. Far with noise 7.6% → 5.7%, with echo 6.6% → 5.2%, close up unchanged; far-away dictations also finish faster. A plain 35% without the new room measure made close-up worse (5.7%).
- **Rule:** when results depend on distance or noise, make copies that sound that way and score each one, close up included. Compare against the model reading the whole recording in one go: that gap is mello's own doing.

## A model newer than the engine (2026-12-15)
- **What happened:** Cohere Transcribe 2.0 nano (955 MB) downloaded and loaded, then gave an empty result for every Korean and Arabic clip: "invalid dimensions for input: in_n_layer_self_k_cache".
- **Root cause:** the export was made with a new script on 2026-12-12; sherpa-onnx added runtime support the same day, after its newest release (2.0.4, 2026-12-09). The pinned engine only knows the first Cohere version.
- **Fix:** download deleted; the engine code (`stt::cohere`) stays; the catalog entry waits for a sherpa-onnx release after 2.0.4.
- **Rule:** before downloading a model, compare the date it was exported with the date of the pinned engine release, and look for a "runtime support" change in between.

## A very quiet microphone lost words (2026-12-15)
- **What happened:** asked "what if a new user's microphone is set to 30?", copies of an 80 s test were made 30, 40 and 50 dB quieter and scored.
- **Root cause:** 30 and 40 dB quieter were fine (3.8% words wrong, as normal). At 50 dB (loudest moment 0.0016) mello typed 14.7%, while the model read the same audio in one go at 6.2%: the boost stopped at 30x, so speech stayed under the fixed silence line (0.01) and quiet words at the edges of each piece were trimmed off.
- **Fix:** the boost may go up to 300x (still only when a voice stands 8x above the room's hiss). 50 dB down: 4.7%; normal and far-with-noise unchanged.
- **Rule:** any fixed loudness line (silence, speech) must sit after the boost, and the boost must reach it for every level a real microphone can give. Test at the extremes, not just the usual level.

## The pill ignored the colour theme (2026-12-15)
- **What happened:** picking a colour theme changed the app window, but the pill at the bottom of the screen always showed the Original rainbow.
- **Root cause:** the pill is a separate page with its own hard-coded copy of the colours; nothing told it which theme was picked.
- **Fix:** Rust gives the pill the saved theme when it is made and passes on every change (`pill.theme`). Its glow and glass tint follow the theme; a test checks its colours match the window's.
- **Rule:** when two pages show the same design, one setting must drive both, and a test must compare their copies of shared values.

## A voice's line spoke about a voice that wasn't there (2026-12-15)
- **What happened:** Whisper (high precision) said "The same Whisper, less compressed", but for Arabic the other Whisper isn't offered; SenseVoice claimed Korean, which it failed; Parakeet said 24 languages where mello offers 16.
- **Root cause:** the lines were written per model, while the lists are shown per language and filtered by the test results.
- **Fix:** every line stands alone and claims only what passed; each voice now also shows its tested accuracy for the chosen language.
- **Rule:** text shown in a filtered list must make sense with any of its neighbours missing; check it against the list each language really gets.

## The setup checklist ticked steps it wasn't doing (2026-12-15)
- **What happened:** the welcome's "Check its fingerprint" and "Find the fastest way to run it" lit up together, and setting up a voice that was already downloaded took about 17 seconds.
- **Root cause:** Rust sent one "check" message for two steps. The files were also fingerprinted four times: by the download, by the check, and once for each of the two timing loads (processor, then graphics card).
- **Fix:** separate download, verify and load messages, with bytes checked as progress. The files are read once with visible progress, and the timing loads reuse that check. About 6 seconds now.
- **Rule:** a progress step must map to one piece of real work that reports its own progress; if two steps tick together, one of them is a label, not a step. Before adding a check, look for the same check further down the call chain.

## Filler sounds were removed only for English-only voices (2026-12-15)
- **What happened:** Parakeet v3, set to Spanish, typed "Uh it's really bad. Uh just make sure…".
- **Root cause:** hesitation sounds were dropped only when the model's id ended in "-en".
- **Fix:** sounds no language writes (uh, hmm, erm…) go for every voice; "um" and "er" go only in English, because they are words in German and Portuguese.
- **Rule:** clean-up rules belong to the language spoken, not to the model's name.

## A hidden element still showed (2026-12-15)
- **What happened:** the welcome's language popup and the empty "In use" labels stayed on screen after being set `hidden`.
- **Root cause:** a class rule such as `.applangs { display: flex }` beats the browser's own `[hidden] { display: none }`, so `hidden` did nothing on those elements.
- **Fix:** one global rule, `[hidden] { display: none !important; }`, right at the top of the page's style.
- **Rule:** any page that sets `display` on classes needs that global rule; check a hidden element is really gone, not just marked.

## A placeholder name was the start of another name (2026-12-15)
- **What happened:** the page placeholder `APP_LANG` would also have replaced the start of `APP_LANGS`, the list of app languages, breaking the page.
- **Root cause:** placeholders are filled with plain text replacement, which matches inside longer words.
- **Fix:** renamed it `START_APP_LANGUAGE`, which is no prefix of anything.
- **Rule:** a text placeholder must not be a prefix or part of any other word in the file; grep for it before choosing it.

## Decoration made scrolling stutter on slower laptops (2026-12-15)
- **What happened:** the animated backgrounds (shader, aurora, particles, butterflies) painted every frame while you scrolled, so scrolling felt heavy on 4-thread laptops.
- **Root cause:** the scenes ran at full resolution and 60 frames a second whatever the laptop, and kept painting during scrolls.
- **Fix:** a Background motion setting (Auto, Full, Light, Still). Auto picks Light on small laptops and steps down by itself if frames drop; painting pauses while you scroll; the butterflies are gone.
- **Rule:** decoration must measure itself and give way: pause while the user scrolls, and step down when frames drop.

## A sentence split around a key can't be translated (2026-12-15)
- **What happened:** "Click in the box, hold [Right Ctrl], say something, and let go." was three pieces of text, so a language with another word order (Hindi, Urdu, German) couldn't place the key correctly.
- **Root cause:** the key was an element in the middle of the sentence, so each piece was translated on its own.
- **Fix:** such sentences are written once with `{0}` for the key (`data-key-line`), translated whole, and the key is put where `{0}` lands.
- **Rule:** never translate pieces of one sentence; a sentence with something inside it is one text with a blank.

## The new talk key only showed after leaving the window (2026-12-15)
- **What happened:** after Change and a key press, the window kept saying "Press a key…" until you switched away from it or closed it. Rust had the key at once ("Talk key: Q" in the log).
- **Root cause:** the key went hook thread → main event loop → window. The event loop (tao) holds back a message that arrives at the wrong moment until the window gets its next event, and switching away was that event. It never showed while debugging tools were attached, because they kept the window busy.
- **Fix:** the window catches the key itself (as Handy-style apps do) and shows it at once; the hook stands aside while you pick and Rust only saves the key. Rust sends the window every key's name and note at start, so both use the same words.
- **Rule:** show the user's own input from the page that received it; don't route it out and back through another thread to display it. And don't trust a test that only passes with debugging tools attached.

## Changing the key during a dictation left the pill up for good (2026-12-15)
- **What happened:** you pressed K (press to start and stop), then picked Right Ctrl while it listened. The dictation waited for K to stop it, but K was no longer the talk key, so the pill stayed.
- **Fix:** clicking Change while mello is listening cancels that dictation first, like the ×.
- **Rule:** when a setting changes what ends an action, end or cancel any action already running under the old setting.

## "White lines under the drop" were a shooting star (2026-12-15)
- **What happened:** you saw short white dashes under the Talk page's drop. Reading the drop's code found nothing, and frames taken while it ran showed nothing either.
- **Root cause:** the night-sky theme sent a thin shooting star across the window every 5–11 s. It passes in under a second, so in a screenshot it shows as a broken white line near the drop. Frames taken right after the page loaded caught it.
- **Fix:** the night sky has no shooting star now. Stars and rising motes stay.
- **Rule:** when a glitch can't be found in the code under suspicion, photograph the real window over time (several frames, including just after it opens) before changing anything. And a moving effect that only lasts a moment must still look right frozen in a screenshot.

## The program carried the build computer's folders (2026-12-15)
- **What happened:** before publishing the installer, a search of the program found `C:\Users\<name>\...` hundreds of times: paths to the Rust libraries and the C/C++ code.
- **Root cause:** compilers record source paths for error messages. Rust's `--remap-path-prefix` fixes Rust's own paths, but the C/C++ parts (aws-lc, whisper.cpp) are compiled by other tools that ignore it, and aws-lc's build sees through folder links to the real path.
- **Fix:** the installer build runs from neutral folders under `C:\Users\Public\qtb`, with the library sources unpacked into a real folder there, and Rust's paths remapped.
- **Rule:** before publishing any build, search every shipped file for the user name, email and home folder. A clean setup file proves nothing: it's compressed, so search what's inside it.

## A class name the page already used hid the logo's name (2026-12-15)
- **What happened:** on the site, the new "Quiet Type" beside the logo was invisible.
- **Root cause:** the class `qt-word` was already the demo pill's word, which starts at `opacity: 0`.
- **Fix:** renamed it `qt-name`.
- **Rule:** before naming a new class, search the stylesheets for it.

## Dictating erased a copied picture (2026-12-16)
- **What happened:** typing pastes through the clipboard and put back only text, so a copied picture, file or formatted text was lost after a dictation.
- **Fix:** a snapshot of every clipboard format, restored byte for byte. Tested on the real clipboard with a custom format and a picture.
- **Rule:** when borrowing something of the user's (clipboard, focus, volume), give back all of it, not the part that's easy to read.

## "Downloads" was not the user's Downloads (2026-12-16)
- **What happened:** saved recordings went to `%USERPROFILE%\Downloads`; on the build laptop Downloads had been moved to another drive.
- **Fix:** ask Windows (`SHGetKnownFolderPath(FOLDERID_Downloads)`).
- **Rule:** never build a user folder's path by hand; ask Windows for known folders.

## Deleted dictations were still in the database file (2026-12-16)
- **What happened:** the last-7 rule deleted older dictations, but SQLite only marks deleted rows free; the words stayed readable in mello.db. A test that searched the raw file found them.
- **Fix:** `secure_delete` on, the write-ahead log emptied after a delete, and old free space rewritten once at start.
- **Rule:** "deleted" must mean unreadable on disk. Prove it by searching the raw file, and check the test fails without the fix.

## GitHub ran out of build minutes on the private repo (2026-12-16)

- **What happened:** a PR's build failed in 2 seconds with no steps. The note said the job wasn't
  started because of the spending limit.
- **Root cause:** private repos get 2,000 free Actions minutes a month, and Windows minutes count
  double. Each ~20-minute installer build used ~40; many pushes to one PR used them all.
- **Fix:** the repo went public (free minutes) as planned. A $0 budget meant nothing was charged.
- **Rule:** a build that fails before any step ran is not a code failure: read the check's
  annotation first. On private repos, batch commits before pushing and cancel runs that a newer
  push makes pointless.

## Windows-only build settings hid in a shared file (2026-12-16)

- **What happened:** planning the Mac and Linux builds, `.cargo/config.toml` turned out to set
  MSVC-only compiler flags (`-nologo -MD /utf-8`) for every system.
- **Root cause:** the file was written when Windows was the only target; cargo applies `[env]` on
  every system.
- **Fix:** the Mac and Linux CI jobs set the CMake flags as system variables, which win over the
  file; the README tells local builders to do the same.
- **Rule:** before adding a new system, read every shared build file for settings that only fit
  the old one.


## The 1.0.1 release came out named 1.0.0 (2026-12-16)

- **What happened:** the v1.0.1 tag built `QuietType-1.0.0-x64-setup.exe`, though Cargo.toml
  and the installer script both said 1.0.1.
- **Root cause:** the installer takes its version from mello.exe's built-in version label, and
  that label was typed by hand into `assets/quiet-type.rc` (still 1.0.0). A third copy of the
  version that nobody bumped.
- **Fix:** build.rs now fills the label in from Cargo.toml, so there is only one place to bump.
- **Rule:** keep one source for a version number and generate every other copy from it; check
  the built file's name and version before calling a release ready.

## A silent install would have left Quiet Type closed (2026-12-16)

- **What happened:** the updater was planned on the belief that the installer "closes and reopens
  Quiet Type". Reading `quiet-type.iss` showed the reopen line has `skipifsilent`, so the silent
  install the updater runs would close Quiet Type and never open it again.
- **Root cause:** the flag was right for a hand-run silent install (no surprise windows) and
  nobody had needed the other case.
- **Fix:** a second `[Run]` line opens Quiet Type only when the updater passes `/RELAUNCH=1`.
- **Rule:** before relying on what a script or installer "already does", read the exact lines
  and flags for the way you'll run it (silent, elevated, from another program).

## The same crypto library built in the app but not in the signing tool (2026-12-16)

- **What happened:** `tools/update-key` names `aws-lc-rs` exactly as the app does, yet its first
  build failed with "NASM command not found".
- **Root cause:** in the app, rustls switches on aws-lc-rs's `prebuilt-nasm` feature, so the
  ready-made assembly is used. The tool has no rustls, so nothing switched it on.
- **Fix:** both Cargo.toml files list `prebuilt-nasm` themselves.
- **Rule:** when a second project reuses a library, copy the features the first one gets
  through other libraries too (`cargo tree -e features -i <crate>` shows them).

## The Mac build was cancelled twice with no code run (2026-12-16)

- **What happened:** PR #11's Mac job ended "cancelled" after exactly 15 minutes, twice, with no
  steps and no runner name. Windows and Linux passed on the same commit.
- **Root cause:** GitHub had too few macOS arm64 machines. The check's note said "The job was not
  acquired by Runner of type hosted even after multiple attempts" and warned of capacity limits.
  The repo is public, so build minutes were not the cause.
- **Fix:** the PR was merged on the strength of the green commit before it (the last commit only
  added a text file); the v1.1.0 tag build then got a Mac machine and passed.
- **Rule:** a job with no steps and no runner never ran our code: read its annotations
  (`gh api repos/<owner>/<repo>/check-runs/<id>/annotations`) before blaming the code. Re-run
  only the failed job, and remember the release job waits for every build, so a missing Mac
  machine delays a release but can never publish a broken one.

## The pill showed no live words with any voice but Parakeet (2026-12-16)

- **What happened:** with Whisper small, the pill stayed empty while you spoke, and one
  dictation took 7.7 s to type after you let go. Parakeet worked, so it looked like a broken pill.
- **Root cause:** the pill's guesses use short bits of sound (half a second and up). On those,
  Whisper made up text ("turn off on the hardware", ">> >>") until its limit of about 224
  tokens, then started over: 12 to 24 s for one guess. It arrived after you'd stopped talking,
  and your text waited behind it. The live words had only ever been measured with Parakeet.
- **Fix:** Whisper may write at most 12 tokens per second of sound, plus 16. The slowest
  guess fell from 12.3 s to 1.8 s, and the typed text is unchanged. `preview_check` now takes
  `MELLO_VOICE` and loads voices the way the app does.
- **Rule:** a feature that runs on every voice is measured on every installed voice, not
  just the default one. A warm-up was tried first and measured; it made no difference, so it
  was taken out again.

## Quiet Type didn't come back after a restart (2026-12-19)
- **What happened:** after a restart the talk key did nothing until Quiet Type was opened by hand.
- **Root cause:** "Start with Windows" was a switch in Settings that was off by default, and nothing turned it on, so most people never had it.
- **Fix:** finishing the welcome turns it on; the switch still turns it off.
- **Rule:** a background tool must be running before its key can work; decide the start-at-sign-in default on purpose, not by leaving it off.

## Opening Quiet Type from the Start menu did nothing (2026-12-19)
- **What happened:** with Quiet Type already waiting in the tray (for example after starting with Windows), clicking it in the Start menu showed nothing.
- **Root cause:** the second copy saw the first one's lock and quietly quit; it never told the first copy to show its window. Starting with Windows (1.1.2) made this the usual case.
- **Fix:** the running copy listens for an "open" signal (a named event on Windows, a socket on Mac and Linux); a second copy sends it, then quits.
- **Rule:** a single-instance app must hand a second launch over to the first copy, never drop it.

## The window lagged on PCs without a usable graphics chip (2026-12-19)
- **What happened:** on another PC every tab switch lagged, despite plenty of memory.
- **Root cause:** the moving background is drawn by the graphics chip; where WebView2 can't use one, the processor drew it every frame. Auto only stepped down to Light, which still moves.
- **Fix:** Auto picks Still when WebGL is missing or software-drawn, and steps Full → Light → Still when frames keep dropping.
- **Rule:** decide effects by what the machine can draw, not by memory or core count; always have a no-motion floor.

## Quiet Type took about ten seconds to appear (2026-12-20)
- **What happened:** clicking Quiet Type in the Start menu showed nothing for around ten seconds, so it felt broken.
- **Root cause:** the saved voice (660 MB for Parakeet) was fingerprint-checked and loaded before the tray and window were made.
- **Fix:** the window and tray appear at once (1.4 s measured); the voice is checked and loaded in a background thread and swapped in when ready. Pressing the key before then says the voice is still getting ready.
- **Rule:** never do slow work before the first thing a person sees; show the window, then load.

## Moving slow work to the background brought four new bugs (2026-12-20, caught in review)
- **What happened:** loading the voice in the background (for a fast window) was reviewed before release, and four problems were found.
- **Root causes:** (1) a failed load left the "still getting ready" stand-in in place forever, with the error shown only on a window that might not be open; (2) a Mac never starts a second copy, it sends the running one a "reopen" event, which wasn't handled; (3) the window's smoothness watcher counted the load's busy seconds against the graphics and stepped down for good; (4) SQLite connections had no busy timeout, so two threads writing at once failed with "database is locked".
- **Fix:** a stand-in that says why the voice failed, every time, plus a pill message; `Event::Reopen` opens the window; the watcher pauses while a voice is set up; `busy_timeout(5 s)` on every connection. Tests for the stand-in and for two connections writing at once.
- **Rule:** when work moves to a background thread, check what happens when it fails, who else is busy meanwhile, and who shares its resources (database, processor).
