# 26. Quiet Type on a Mac and on Linux

Quiet Type was written for Windows. Most of it doesn't care which system it runs on: the
microphone (cpal), the voices (sherpa-onnx, whisper.cpp), the database, the pages in the
window. A handful of small parts talk to Windows directly. Each one gets a Mac and a Linux
version behind the same few functions, so the rest of the app never asks "which system?".

## What changes, part by part

| Part | Windows today | Mac | Linux (X11) |
|---|---|---|---|
| Talk key (`hotkey`) | keyboard hook | a CoreGraphics "event tap" (needs Accessibility) | XInput2 raw key events, listen only |
| Typing (`typing`) | clipboard + Ctrl+V via SendInput | clipboard + Cmd+V via CoreGraphics | clipboard + Ctrl+V via XTest |
| Keeping your clipboard | every Windows format | every pasteboard type of every item | text and pictures |
| Front app (`foreground`) | process file name | the app's name (NSWorkspace) | `_NET_ACTIVE_WINDOW` → its process name |
| Start at sign-in (`autostart`) | HKCU Run key | `~/Library/LaunchAgents/…plist` | `~/.config/autostart/quiet-type.desktop` |
| Mic blocked (`mic_access`) | privacy registry | AVFoundation's permission answer | (nothing blocks it) |
| One copy only (`instance`) | named mutex | a locked file | a locked file |
| Sounds (`app::sound`) | PlaySound | cpal output | cpal output |
| Mic level slider | Windows' endpoint volume | hidden | hidden |
| Data folder (`paths`) | `%LOCALAPPDATA%\Quiet Type` | `~/Library/Application Support/Quiet Type` | `~/.local/share/quiet-type` |
| Downloads folder | asked of Windows | `~/Downloads` | `XDG_DOWNLOAD_DIR`, else `~/Downloads` |
| App language (`i18n`) | Windows' UI language | the Mac's preferred languages | `LANGUAGE` / `LANG` |
| Pill window | Win32 window styles | tao: no focus, clicks pass through | the same |
| Packaging | Inno Setup installer | unsigned `Quiet Type.app` in a `.dmg` | `.tar.gz` |

Keys stay as Windows' key numbers inside Quiet Type on every system (that is what's saved in
settings and what the window's key picker sends). The Mac and Linux listeners translate their
own key codes to those numbers, and the names shown change per system: Right Option and
Command on a Mac.

## New libraries

None from outside the current build. The Mac code uses `objc2`, `objc2-foundation` and
`objc2-app-kit`, and the Linux code `x11-dl`: all already in `Cargo.lock` (tao, wry and arboard
use them), now named directly with the same pinned versions. The CoreGraphics and
ApplicationServices calls are a few hand-written `extern "C"` lines.

## Honest limits

- **Wayland** (the default on new Ubuntu and Fedora): apps can't listen for keys in other apps
  or press keys in them. Quiet Type works in X11 sessions; under Wayland only while an X11
  (XWayland) app is in front. The window says so.
- **Mac permissions:** the talk key and the paste need Accessibility; the microphone asks on
  first use. The app isn't signed by Apple (that costs money every year), so the first open
  needs Open Anyway in System Settings → Privacy & Security, and the Accessibility tick may need redoing after an update.
- **Linux terminals** paste with Ctrl+Shift+V, so words typed into a terminal won't arrive.

## How it is checked

This laptop runs Windows, so the Mac and Linux builds are built and tested by GitHub Actions
on real Mac and Ubuntu machines for every pull request. Platform code sits behind small
functions; the parts that decide things (key codes → key numbers, file contents, folder
rules) are plain functions with unit tests that run on all three systems. What only a person
can check (a key press in another app, a paste, the menu bar icon) is listed in the pull
request for a Mac owner to try.

The first CI run passed everywhere: Windows 218 tests, macOS 218, Linux 221 (Linux has a few
extra tests for reading `/proc/meminfo` and the Downloads folder setting).

## What surprised us

- **`.cargo/config.toml` is shared by every system.** Its compiler flags were written for
  Microsoft's compiler (`-nologo -MD`) and would break clang and gcc. A setting made by the
  system itself wins over that file, so the Mac and Linux jobs (and the README) set the normal
  `-O3` flags first.
- **A Mac app is a folder.** `Quiet Type.app/Contents/` holds the program, its libraries, an icon
  and an `Info.plist`. Without `NSMicrophoneUsageDescription` in that file, macOS closes the app
  the moment it asks for the microphone.
- **Unsigned means "ask once".** Without an Apple certificate the app gets an ad-hoc signature.
  macOS blocks the first open; since macOS 15 the only way past is *Open Anyway* under
  Privacy & Security (right-click → Open no longer works). A file fetched with `curl` isn't marked
  "from the internet", which is why the one-line installer skips the warning. Accessibility permission
  is tied to that signature, so after each update it must be ticked again.
- **Linux clipboards belong to a running program.** On X11 the copied text lives inside the app
  that copied it. Quiet Type keeps one clipboard handle open for its whole life, or the text it
  puts back after pasting would vanish.
- **Wayland keeps apps apart on purpose.** One app can't hear another's keys or type into it, so
  Quiet Type says so plainly instead of failing silently.
