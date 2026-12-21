# 21. The Quiet Type name and logo

**What people see is now called Quiet Type.** The window title, the logo text, the tray menu
("Open Quiet Type", "Quit Quiet Type"), the status tooltip, every message and all ten app
languages say Quiet Type. Inside, the code is still called mello: the program file, the settings
and the links. Renaming those would break links, and nobody sees them. The data folder was
`%LOCALAPPDATA%\mello` too until 1.1.4, which moves it to `%LOCALAPPDATA%\Quiet Type` (and
`mello.db` to `quiet-type.db`) on its first start, keeping everything: see `src/paths.rs`.

**The logo** is a face made of flat facets, with a finger to its lips: quiet. It replaces the
little drawn drop in three places:

- the logo next to the name in the window, and in the welcome;
- the window's icon in the taskbar;
- the tray icon by the clock.

**The tray still shows what Quiet Type is doing.** The old tray icon was a coloured dot: ink
when ready, red when listening, amber while writing, grey when paused. Now the logo shows when
it's ready. While it listens, writes or is paused, a small dot of that colour sits in its
bottom-right corner (`tray::logo_with_dot`).

**No image library was added.** The window gets the logo as a picture built into the page,
like the fonts. The icons need raw pixels, so the 32×32 logo is stored ready-made as
`assets/logo/quiet-type-32.rgba` (32 × 32 × 4 bytes) and read in with `include_bytes!`.
