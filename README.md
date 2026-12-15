# Quiet Type

Voice typing for Windows that stays on your computer. Hold Right Ctrl, speak, let go, and your
words are typed wherever your cursor is: in any app.

- **Private by design.** Speech is turned into text on your own computer. Quiet Type goes online
  only to download a voice you choose, and every download is fingerprint-checked. Nothing you say
  is sent anywhere.
- **32 languages**, each voice tested on real speech before it is offered.
- **History** of your last 7 dictations, with their sound: play back, save, copy or delete.
  Deleted dictations are overwritten on disk.
- **No account, no tracking, free.**

**Download:** [quiet-type.pages.dev](https://quiet-type.pages.dev) or the
[latest release](https://github.com/musahyderr/quiettype/releases/latest) (Windows 10 and 11, 64-bit).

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

The last line writes `target\installer\QuietType-<version>-x64-setup.exe` and its SHA-256 fingerprint
(see [`docs/learn/22-the-installer.md`](docs/learn/22-the-installer.md)). Official releases are built by
[GitHub Actions](.github/workflows/build.yml) from this repository, not on a personal computer.

## Code signing policy

See [`CODE-SIGNING-POLICY.md`](CODE-SIGNING-POLICY.md).

## Licence

Quiet Type is free software under the [GNU General Public License v3.0 or later](LICENSE).
The libraries it uses keep their own licences; the installer carries all of them in
`THIRD-PARTY-NOTICES.txt`.
