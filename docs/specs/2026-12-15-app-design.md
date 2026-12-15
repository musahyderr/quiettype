# mello: the app (design phase)

Date: 2026-12-15. Branch: `app-design` (from `word-list`).

## What this phase gives you

Today mello is a black console window. After this phase it's a normal Windows app:

1. **Tray icon** by the clock: shows idle, listening or working, with a menu (Open mello,
   Pause, Quit).
2. **The pill**: a small glass capsule at the bottom centre of the screen while you dictate, in
   the Quiet Type design (soft grey glass, living rainbow glow, silver mercury bead). It shows
   your voice level while you speak, "working" while the model runs, then the typed words
   for a moment.
3. **The app window**, in the Quiet Type site's style (Manrope and Instrument Serif, paper colours):
   - **Setup** on first run: pick your language and model, with a download progress bar.
     This replaces the questions in the console.
   - **Home**: status, the hotkey, and your recent dictations, each with a copy button.
   - **Words**: your word list, edited in the window, not Notepad.
   - **Model**: change language or model, see what's downloaded, and the graphics-card choice.
   - **About**: version, privacy (nothing leaves the laptop), licences and credits, links.
4. **Installer**: `mello-setup.exe` installs for your user only (no admin), adds a Start-menu
   entry and an optional "start with Windows", and uninstalls cleanly. Your data and models stay
   unless you tick "remove my data".
5. **Website link**: the site's Download button points at the installer on a GitHub release.

## How it's built

- **Windows drawn as web pages** through WebView2, the Edge engine built into Windows 10 and 11.
  Crates: `tao` (windows and the event loop), `wry` (the web view inside a window) and
  `tray-icon`, all pinned with `=`. These are the small pieces Tauri itself is made of, without
  Tauri's framework, so every step stays visible in our code.
- **Pages are our own HTML, CSS and JS** in `ui/`, built into `mello.exe` (no files to lose, no
  local web server). The pill's look comes from the user's own `quiet-type-site` (its CSS and
  canvas glow), not from Handy or Orbit Voice code. Fonts: Manrope and Instrument Serif (SIL OFL,
  credited in About).
- **Threads:**
  - The **main thread** runs the window event loop (Windows requires this).
  - The hotkey and microphone control move to a **control thread**.
  - The **worker thread** is unchanged.
  - Each sends small messages to the main thread ("listening", level, "working", "typed: …",
    "failed: …").
- **The page and Rust talk by messages.** The page sends JSON requests (`{"do": "save_words",
  ...}`). Rust answers by running a small script in the page. Every message type is listed in one
  Rust enum, so nothing is hidden.
- **The pill must never take focus.** If it did, Windows would paste your words into the pill
  instead of your app. It's created with `WS_EX_NOACTIVATE` (never activated) and
  `WS_EX_TRANSPARENT` (clicks pass through), and this is tested.
- **No console** in the installed app (`windows_subsystem = "windows"`). Messages go to a log
  file in the data folder, which About can open.
- **One app, one data folder.** Same database, models and `words.txt` as now.

## Not in this phase

- Words appearing *while* you speak: that needs streaming transcription. The pill shows your
  voice level while you speak, and the words once they're typed.
- The word list's accuracy fixes. Parked; but its page in the app fixes the "→" typing problem
  by giving fix lines their own two boxes.
- Themes beyond the site's paper look, a code-signed installer, auto-updates.

## Open choices (asked when we get there)

- **Installer tool:** Inno Setup (free, small, simple script) needs installing once on this laptop.
- **Where the installer is published:** the `mello` repo is private, so its releases can't be
  downloaded by visitors. Either publish releases to a public repo, or keep the link private for
  now.

## Order of work, each tested and committed

1. Event loop on the main thread, tray icon, control thread. mello still works as now.
2. The pill (with the focus test).
3. App window: Setup, then Home, Words, Model, About.
4. Installer, then a GitHub release and the site link.
5. Full check: every button and link, install, dictate, uninstall; a lesson for each block.

## Risks

- **Disk space.** 4.6 GB is free, and the new crates need about 1 GB while building. Deleting the
  graphics-card build folder `%USERPROFILE%\mt` (2.1 GB, rebuilt by `scripts\build-gpu.cmd`) would
  make room.
- **WebView2 missing.** Windows 10 normally has it; if it's missing, mello says so and keeps
  working without windows (tray and hotkey only).
