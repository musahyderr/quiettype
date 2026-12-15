# 22. The installer

**Quiet Type now comes as one file: `QuietType-1.0.0-x64-setup.exe`.** Anyone can download it,
run it and have the app, without Rust, Visual Studio or this repo.

## What's in it

- `Quiet Type.exe`: the program (`mello.exe`, renamed on install).
- The four speech-engine DLLs (sherpa-onnx and ONNX Runtime).
- Microsoft's C++ runtime DLLs (`msvcp140.dll`, `vcruntime140*.dll`). Without them the program
  won't start on a computer that has never had Visual Studio. Microsoft lets apps ship them.
- `THIRD-PARTY-NOTICES.txt`: the licence of every library inside the program. Most open-source
  licences (MIT, Apache, BSD) say their text must travel with the program, so it does.

No voices are inside: people pick one in the app, and it downloads and is checked then.

## How it's made

`scripts/build-installer.ps1` does it all:

1. **Build the program.** A fresh release build in its own folder (`target\dist`).
2. **Write the notices.** `scripts/notices.py` asks cargo which libraries the program really
   uses on Windows (185 of them), and copies each one's licence file. Six libraries ship no
   licence file; for those it writes the standard text of the licence they declare.
3. **Copy the C++ runtime** from the Visual Studio build tools.
4. **Run Inno Setup** (`installer/quiet-type.iss`), a free installer maker, which packs all of
   it into one setup file with the logo.
5. **Write its SHA-256 fingerprint**, so people can check their download is the real one.

## The icon and version inside the program

`assets/quiet-type.rc` is a Windows *resource script*: it puts the logo (`quiet-type.ico`, nine
sizes from 16 to 256 pixels) and a version block (name "Quiet Type", version 1.0.0) inside the
exe. `build.rs` compiles it with the `embed-resource` crate. That's what Explorer, the taskbar
and Task Manager read.

## What the installer does on someone's computer

- Installs **for that user only**, in `%LOCALAPPDATA%\Programs\Quiet Type`. No administrator
  password needed.
- **No pages to click through:** double-click, a progress bar, and Quiet Type opens on its
  welcome. It adds a Start-menu shortcut and a desktop icon. (Version 1.0.0 had pages with
  ticks for these; every extra click is a place people give up.)
- **No black terminal window.** The program is built as a windowed program
  (`windows_subsystem = "windows"` in `src/main.rs`). Started from a terminal, it borrows that
  terminal for its messages (`console::attach`).
- On uninstall, closes Quiet Type, removes it, and **asks** before deleting settings, voices and
  history (default: keep them).

## No trace of the computer that built it

A compiled program quietly records the folders it was built in, for error messages. Ours
would have carried `C:\Users\<name>\...` hundreds of times. So the build runs through neutral
folders under `C:\Users\Public\qtb`:

- Rust's own paths are rewritten with `--remap-path-prefix`.
- The C and C++ parts (whisper.cpp, the aws-lc crypto library) ignore that flag, and one of
  their build tools sees through folder links. So the library sources are unpacked into a
  real folder there, from the local download cache (`--offline`: nothing is downloaded).

Then every file is searched for the user name, email and home folder before anything is
published.

## Not signed yet

Windows trusts installers signed with a paid certificate. Ours isn't signed yet, so Windows
SmartScreen says "Windows protected your PC" the first time: **More info → Run anyway**. The
download page says so.
