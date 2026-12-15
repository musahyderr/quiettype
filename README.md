# mello

The code behind **Quiet Type**: hold Right Ctrl, speak, and your words are typed wherever your cursor is.
Everything runs on your own computer.

Written from scratch in Rust. Start with `docs/LESSONS.md` and `docs/learn/`.

## Build the installer

Needs Rust, the Visual Studio C++ build tools and [Inno Setup 6](https://jrsoftware.org/isinfo.php):

```
powershell -File scripts\build-installer.ps1
```

It writes `target\installer\QuietType-<version>-x64-setup.exe` and its SHA-256 fingerprint.
See `docs/learn/22-the-installer.md`.
