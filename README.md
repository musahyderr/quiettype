# Quiet Type

Voice typing for Windows, macOS and Linux that stays on your computer. Hold Right Ctrl (Right Option
on a Mac), speak, let go, and your words are typed wherever your cursor is: in any app.

- **Private by design.** Speech is turned into text on your own computer. Quiet Type goes online
  only to download a voice you choose and, once a day, to ask GitHub whether a new version is out
  (switch that off in Settings). Every download is fingerprint-checked. Nothing you say is sent
  anywhere.
- **Updates from inside the app** (from 1.1.0): About → Check for updates, then Update. Every
  release is signed with the owner's update key, and Quiet Type refuses anything that isn't
  ([how it works](docs/learn/27-updates.md)).
- **32 languages**, each voice tested on real speech before it is offered.
- **History** of your last 7 dictations, with their sound: play back, save, copy or delete.
  Deleted dictations are overwritten on disk.
- **No account, no tracking, free.**

**Download:** [quiet-type.pages.dev](https://quiet-type.pages.dev) or the
[latest release](https://github.com/musahyderr/quiettype/releases/latest) (Windows 10 and 11, 64-bit).

### Mac and Linux (new, not yet tested widely)

- **Mac** (Apple silicon, macOS 11 or newer): open `QuietType-<version>-mac-arm64.dmg` and drag
  *Quiet Type* onto Applications. The first time you open it, macOS says it can't check the app:
  open System Settings → Privacy & Security, scroll down and click **Open Anyway**. Then allow
  the **Microphone** and, under Privacy & Security → **Accessibility**, tick Quiet Type so it can
  hear your talk key and paste. After an update, tick it again. It lives in the menu bar.

  **Or with one line**, if you don't mind Terminal: it downloads the latest version, checks its
  fingerprint, installs it and opens it, without the warning
  ([read the script first](scripts/install-mac.sh)):

  ```
  curl -fsSL https://raw.githubusercontent.com/musahyderr/quiettype/main/scripts/install-mac.sh | sh
  ```

  *Why the warning?* Quiet Type is free and has no company behind it, so it isn't signed by Apple
  (that costs $99 a year). Its code is all here, CI builds every release from it, and each
  download's SHA-256 fingerprint is in `SHA256SUMS.txt` next to it.
- **Linux** (64-bit, X11): open `quiet-type_<version>_amd64.deb` to install it
  (Ubuntu, Debian, Mint; or `sudo apt install ./quiet-type_<version>_amd64.deb`), then find it in your apps menu.
  Works fully on X11 sessions. On **Wayland**, the talk key and typing work only while an X11
  (XWayland) app is in front; elsewhere your words are copied and you press Ctrl+V. Pick an X11
  session at sign-in (such as "Ubuntu on Xorg") for every app. In terminals, paste is Ctrl+Shift+V.

## Languages and voices

**32 languages:** Arabic, Bulgarian, Cantonese, Chinese (Mandarin), Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French, German, Greek, Gujarati, Hindi, Hungarian, Indonesian, Italian, Japanese, Korean, Polish, Portuguese, Russian, Slovak, Slovenian, Spanish, Telugu, Thai, Turkish, Ukrainian, Urdu.

Each voice was tested on real speech before it was offered, and the app shows how it scored.
You pick a voice in the app; it downloads once from its makers' published files and is checked
by fingerprint. The voices are not part of this repository and keep their own licences:

| Voice | Made by | Languages | Licence |
|---|---|---|---|
| [Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | NVIDIA | English and 15 European languages | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Whisper](https://github.com/openai/whisper) | OpenAI | English, Arabic, Danish, Greek, Hungarian, Indonesian, Korean, Slovenian, Thai, Urdu | [MIT](https://github.com/openai/whisper/blob/main/LICENSE) |
| [SenseVoice](https://github.com/FunAudioLLM/SenseVoice) | Alibaba (FunAudioLLM) | Chinese, Cantonese, Japanese | [FunASR Model License 1.1](https://github.com/modelscope/FunASR/blob/main/MODEL_LICENSE) |
| [Dolphin](https://github.com/DataoceanAI/Dolphin) | DataoceanAI and Tsinghua University | Thai | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [Omnilingual ASR](https://github.com/facebookresearch/omnilingual-asr) | Meta | Arabic, Gujarati, Hindi, Telugu, Turkish | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |

Voice files are converted by the [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and
[whisper.cpp](https://github.com/ggml-org/whisper.cpp) projects. The full list, with every file's
address and fingerprint, is in [`src/catalog.rs`](src/catalog.rs).

## How it's built

Quiet Type (code name *mello*) is written from scratch in Rust. Speech recognition runs through
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and [whisper.cpp](https://github.com/ggml-org/whisper.cpp);
the window is a WebView2 page (`ui/`); history lives in a local SQLite file.

Every part is explained in plain words in [`docs/learn/`](docs/learn), one lesson per block, and
what went wrong along the way (and the rule that prevents it now) is in [`docs/LESSONS.md`](docs/LESSONS.md).

### Build it yourself

Needs Rust, the Visual Studio C++ build tools, CMake, LLVM (for libclang) and
[Inno Setup 6](https://jrsoftware.org/isinfo.php).

```
cargo test --release
cargo run --release -- --open
powershell -File scripts\build-installer.ps1
```

On macOS or Linux (needs Rust, CMake, clang; on Linux also the WebKitGTK, GTK, Ayatana
AppIndicator, ALSA, X11/XInput/XTest development packages listed in the
[workflow](.github/workflows/build.yml)). `.cargo/config.toml` holds Windows compiler flags, so set
these first:

```
export CMAKE_C_FLAGS_RELEASE="-O3 -DNDEBUG" CMAKE_CXX_FLAGS_RELEASE="-O3 -DNDEBUG"
export CMAKE_C_FLAGS_RELWITHDEBINFO="-O2 -g -DNDEBUG" CMAKE_CXX_FLAGS_RELWITHDEBINFO="-O2 -g -DNDEBUG"
cargo test --release
bash scripts/package-unix.sh
```

On Windows, the last line writes `target\installer\QuietType-<version>-x64-setup.exe` and its SHA-256 fingerprint
(see [`docs/learn/22-the-installer.md`](docs/learn/22-the-installer.md)). Official releases are built by
[GitHub Actions](.github/workflows/build.yml) from this repository, not on a personal computer.

## Code signing policy

See [`CODE-SIGNING-POLICY.md`](CODE-SIGNING-POLICY.md).

## Licence

Quiet Type is free software under the [GNU General Public License v3.0 or later](LICENSE).
The libraries it uses keep their own licences; the installer carries all of them in
`THIRD-PARTY-NOTICES.txt`.
