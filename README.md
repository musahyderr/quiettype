<p align="center">
  <a href="https://quiet-type.pages.dev"><img alt="Quiet Type: your voice never leaves your computer. quiet-type.pages.dev" src="docs/images/banner.jpg" width="100%"></a>
</p>

<p align="center">
  <a href="https://github.com/musahyderr/quiettype/releases/latest/download/QuietType-setup-x64.exe"><img alt="Download for Windows" src="https://img.shields.io/badge/download-Windows-30363d?style=flat-square&logo=windows&logoColor=white&labelColor=0d1117"></a>
  <a href="https://github.com/musahyderr/quiettype/releases/latest/download/QuietType-mac-arm64.dmg"><img alt="Download for Mac" src="https://img.shields.io/badge/download-Mac-30363d?style=flat-square&logo=apple&logoColor=white&labelColor=0d1117"></a>
  <a href="https://github.com/musahyderr/quiettype/releases/latest/download/quiet-type-linux-amd64.deb"><img alt="Download for Linux" src="https://img.shields.io/badge/download-Linux-30363d?style=flat-square&logo=linux&logoColor=white&labelColor=0d1117"></a>
  <br>
  <a href="https://github.com/musahyderr/quiettype/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/musahyderr/quiettype?label=release&style=flat-square&labelColor=0d1117&color=30363d"></a>
  <a href="https://github.com/musahyderr/quiettype/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/musahyderr/quiettype/total?label=downloads&style=flat-square&labelColor=0d1117&color=30363d"></a>
  <a href="LICENSE"><img alt="Licence: GPL-3.0-or-later" src="https://img.shields.io/badge/licence-GPL--3.0--or--later-30363d?style=flat-square&labelColor=0d1117"></a>
</p>

**Quiet Type puts a keyboard in your voice.** Hold Right Ctrl (Right Option on a Mac), say what you
want to write, and let go: the words land wherever your cursor is, in any app. The speech
recognition runs on your own computer, so what you say is never uploaded, stored by anyone else or
used to train anything.

Free, with no account, in 35 languages. Website: **[quiet-type.pages.dev](https://quiet-type.pages.dev)**.

---

## Contents

- [Download](#download)
- [What you get](#what-you-get)
- [Privacy, in detail](#privacy-in-detail)
- [Languages and voices](#languages-and-voices)
- [Mac and Linux notes](#mac-and-linux-notes)
- [Building from source](#building-from-source)
- [How the repository is laid out](#how-the-repository-is-laid-out)
- [Bugs, ideas and security](#bugs-ideas-and-security)
- [Licences](#licences)

## Download

| System | File | Notes |
| --- | --- | --- |
| Windows 10 and 11, 64-bit | [`QuietType-setup-x64.exe`](https://github.com/musahyderr/quiettype/releases/latest/download/QuietType-setup-x64.exe) | Installs for you only; no administrator rights needed |
| Mac, Apple silicon, macOS 11+ | [`QuietType-mac-arm64.dmg`](https://github.com/musahyderr/quiettype/releases/latest/download/QuietType-mac-arm64.dmg) | Lives in the menu bar. See [Mac notes](#mac-and-linux-notes) |
| Linux, 64-bit (Ubuntu, Debian, Mint) | [`quiet-type-linux-amd64.deb`](https://github.com/musahyderr/quiettype/releases/latest/download/quiet-type-linux-amd64.deb) | Best on X11. See [Linux notes](#mac-and-linux-notes) |

Every release is built by [GitHub Actions](.github/workflows/build.yml) from the code in this
repository, never on a personal computer. Each file's SHA-256 fingerprint is listed in
`SHA256SUMS.txt` beside it, and every file carries a signature that the app checks before it
installs an update.

## What you get

| | |
| --- | --- |
| **Typing in any app** | Email, chat, documents, code editors, browsers: if it has a cursor, Quiet Type can type into it. |
| **Two ways to talk** | Hold the key while you speak, or tap it once to keep listening hands-free. |
| **Live words** | A small pill at the bottom of the screen shows what it heard while you are still speaking. |
| **Tidy Up** | Drops the ums and repeats, and when you change your mind it types what you meant. It runs on your computer and is optional. English, Spanish, Portuguese and French, with Hindi still early; on a Mac it needs macOS 13.3 or newer. |
| **Your own word list** | Names, jargon and spellings you want it to get right every time. |
| **History** | Your last 7 dictations, with their sound: play back, copy, save or delete. Deleting one removes its text and its sound, and overwrites the text on disk. |
| **Signed updates** | About → Check for updates. Anything not signed with the Quiet Type update key is refused. |
| **Fast on modest laptops** | It times your processor and graphics chip once and uses whichever is quicker. |

## Privacy, in detail

Quiet Type goes online for exactly two things:

1. **Downloading a voice you choose, or Tidy Up**, once, from the internet address built into the app.
   The file is checked against a fingerprint built into the app before it is used. A
   missing or damaged voice is downloaded again by itself.
2. **Asking GitHub once a day whether a new version exists.** You can switch this off in Settings.
   The new version itself is downloaded only when you click Update.

That's all. There is no account, no analytics and no telemetry. Your speech, the text it becomes
and your history stay in a folder on your computer (`%LOCALAPPDATA%\Quiet Type` on Windows,
`~/Library/Application Support/Quiet Type` on a Mac, `~/.local/share/quiet-type` on Linux), and
every trip online is logged there too, so you can check.

## Languages and voices

**35 languages:** Arabic, Bulgarian, Cantonese, Chinese (Mandarin), Croatian, Czech, Danish, Dutch,
English, Estonian, Finnish, French, German, Greek, Gujarati, Hindi, Hungarian, Indonesian, Italian,
Japanese, Korean, Polish, Portuguese, Romanian, Russian, Slovak, Slovenian, Spanish, Swedish,
Telugu, Thai, Turkish, Ukrainian, Urdu, Vietnamese.

Every voice was scored on real recorded speech before it was offered, and the app shows you that
score. Voices are downloaded separately and are not part of this repository:

| Voice | Made by | Languages | Licence |
| --- | --- | --- | --- |
| [Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | NVIDIA | English and 15 European languages | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Cohere Transcribe 2 Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) | Cohere Labs | English (on a Mac: macOS 13.3 or newer) | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Cohere Transcribe 2](https://huggingface.co/CohereLabs/cohere-transcribe-2.0) | Cohere Labs | English (on a Mac: macOS 13.3 or newer) | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Whisper](https://github.com/openai/whisper) | OpenAI | 23 languages, among them English, Arabic, Korean, Swedish, Urdu and Vietnamese | [MIT](https://github.com/openai/whisper/blob/main/LICENSE) |
| [SenseVoice](https://github.com/FunAudioLLM/SenseVoice) | Alibaba (FunAudioLLM) | Chinese, Cantonese, Japanese | [FunASR Model License 1.1](https://github.com/modelscope/FunASR/blob/main/MODEL_LICENSE) |
| [Dolphin](https://github.com/DataoceanAI/Dolphin) | DataoceanAI and Tsinghua University | Thai | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Omnilingual ASR](https://github.com/facebookresearch/omnilingual-asr) | Meta | Arabic, Gujarati, Hindi, Telugu, Turkish | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |

The exact address and fingerprint of every voice file is in [`src/catalog.rs`](src/catalog.rs).

## Mac and Linux notes

The Mac and Linux versions are newer than the Windows one and have had less testing.
[Reports](#bugs-ideas-and-security) are very welcome.

**Mac.** Open the `.dmg` and drag Quiet Type onto Applications. Quiet Type isn't signed by Apple
(that costs $99 a year and it has no company behind it), so the first time macOS says it can't
check the app: open System Settings → Privacy & Security and click **Open Anyway**. Then allow the
**Microphone**, and under Privacy & Security → **Accessibility** tick Quiet Type so it can hear the
talk key and type. Tick it again after each update.

Prefer Terminal? This downloads the latest version, checks its fingerprint and installs it, without
the warning ([read the script first](scripts/install-mac.sh)):

```sh
curl -fsSL https://raw.githubusercontent.com/musahyderr/quiettype/main/scripts/install-mac.sh | sh
```

**Linux.** Open the `.deb`, or run `sudo apt install ./quiet-type-linux-amd64.deb`, then start it
from your apps menu. Everything works in an X11 session. Under Wayland, the talk key and typing work
only while an X11 (XWayland) app is in front; elsewhere your words are copied for you to paste
with Ctrl+V. To use it everywhere, choose an X11 session at sign-in (for example "Ubuntu on Xorg").

**Removing it from a Mac or Linux.** First switch off "Open at login" (on Linux, "Start when you
sign in") in Settings, then quit Quiet Type from its icon. On a Mac, move it from
Applications to the Bin; on Linux, run `sudo apt remove quiet-type`. Your settings, history and voices
stay, in case you install it again. To remove those too, delete `~/Library/Application Support/Quiet Type`
on a Mac, or `~/.local/share/quiet-type` on Linux.

## Building from source

Quiet Type is written in Rust. Speech recognition runs through
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and [whisper.cpp](https://github.com/ggml-org/whisper.cpp),
the window is a web page shown by the system's web view, and history is a local SQLite file.

**Windows** needs Rust, the Visual Studio C++ build tools, CMake, LLVM (for libclang) and
[Inno Setup 6](https://jrsoftware.org/isinfo.php):

```powershell
cargo test --release
cargo run --release -- --open
powershell -File scripts\build-installer.ps1
```

The last line writes `target\installer\QuietType-<version>-x64-setup.exe` and its fingerprint.

**Mac and Linux** need Rust, CMake and clang; Linux also needs the WebKitGTK, GTK, Ayatana
AppIndicator, ALSA and X11/XInput/XTest development packages listed in the
[build workflow](.github/workflows/build.yml). `.cargo/config.toml` holds Windows compiler flags,
so set these first:

```sh
export CMAKE_C_FLAGS_RELEASE="-O3 -DNDEBUG" CMAKE_CXX_FLAGS_RELEASE="-O3 -DNDEBUG"
export CMAKE_C_FLAGS_RELWITHDEBINFO="-O2 -g -DNDEBUG" CMAKE_CXX_FLAGS_RELWITHDEBINFO="-O2 -g -DNDEBUG"
# The engine for the Cohere voices and Tidy Up, checked before use (Linux; for a Mac see below)
engine=llama-b13649-bin-ubuntu-vulkan-x64.tar.gz
curl -fLO "https://github.com/ggml-org/llama.cpp/releases/download/b13649/$engine"
echo "5a67cb2a91366ca88588556c617c9e20e8c60df2fcd021057c97c5df0f54e4c4  $engine" | shasum -a 256 -c - && bash scripts/engine-unix.sh "$engine"
cargo fetch --locked
cargo test --release --locked
bash scripts/package-unix.sh
```

On a Mac the engine is `llama-b13649-bin-macos-arm64.tar.gz`,
with the fingerprint `fe30049dd00c8a732a3e0896d658db499bc75bfb32a274fac4675ed90f1ac466`.

## How the repository is laid out

| Folder | What's in it |
| --- | --- |
| [`src/`](src) | The app. Its internal code name is *mello*, which you'll see in file and type names. |
| [`ui/`](ui) | The window and the live-words card: HTML, CSS and JavaScript, plus their fonts. |
| [`installer/`](installer) | The Windows installer script (Inno Setup). |
| [`scripts/`](scripts) | Packaging for each system, the Mac install script and the licence-notice generator. |
| [`tools/update-key/`](tools/update-key) | Signs each release and checks the signatures. |
| [`assets/`](assets) | The logo, the Chinese character tables and a short timing clip ([sources](assets/CREDITS.md)). |
| [`docs/learn/`](docs/learn) | How every part works, explained in plain words, one lesson per part. |
| [`docs/LESSONS.md`](docs/LESSONS.md) | Every mistake made while building it, and the rule that now prevents it. |
| [`examples/`](examples) | Small developer tools for testing the microphone, voices and history. |

## Bugs, ideas and security

- **Found a bug or have an idea?** [Open an issue](https://github.com/musahyderr/quiettype/issues/new/choose).
  Say which system you're on and which voice you use.
- **Found a security problem?** Please don't post it publicly; see [SECURITY.md](SECURITY.md).
- **Want to change the code?** Read [CONTRIBUTING.md](CONTRIBUTING.md) first.

How releases are built, approved and signed is set out in the
[code signing policy](CODE-SIGNING-POLICY.md).

## Licences

Quiet Type is free software: you can use, study, share and change it under the
[GNU General Public License, version 3 or later](LICENSE). The parts it is built from keep their
own licences:

| Part | Licence | Where |
| --- | --- | --- |
| Quiet Type's own code | GPL-3.0-or-later | [`LICENSE`](LICENSE) |
| Rust libraries compiled into the app | Each library's own licence (MIT, Apache 2.0 and others) | `THIRD-PARTY-NOTICES.txt` in every release, generated by [`scripts/notices.py`](scripts/notices.py) |
| sherpa-onnx speech engine and the parts inside it | Apache 2.0 and others | [`assets/sherpa-licences.txt`](assets/sherpa-licences.txt) |
| whisper.cpp speech engine | MIT | `THIRD-PARTY-NOTICES.txt` |
| llama.cpp engine and the parts inside it | MIT and others | [`assets/engine-licences.txt`](assets/engine-licences.txt) |
| [Tidy Up](https://huggingface.co/musahyderr/tidy-up) (our own model), made from [Qwen3.5 0.8B](https://huggingface.co/Qwen/Qwen3.5-0.8B) (Alibaba Cloud), partly with [Disfl-QA](https://github.com/google-research-datasets/Disfl-QA) (Google) and [MASSIVE](https://github.com/alexa/massive) (Amazon), which builds on [SLURP](https://github.com/pswietojanski/slurp) (all CC BY 4.0) | Apache 2.0 | Downloaded separately |
| ONNX Runtime (Microsoft) | MIT | `THIRD-PARTY-NOTICES.txt` |
| Hedvig Letters Serif and Schibsted Grotesk fonts | SIL Open Font License 1.1 | [`ui/fonts/`](ui/fonts) |
| OpenCC character tables | Apache 2.0 | [`assets/opencc/LICENSE`](assets/opencc/LICENSE) |
| Timing clip from FLEURS (Google) | CC BY 4.0 | [`assets/CREDITS.md`](assets/CREDITS.md) |
| Voices (downloaded separately) | Each voice's own licence | [Languages and voices](#languages-and-voices) |

The installer copies `THIRD-PARTY-NOTICES.txt` onto your computer with the app.
