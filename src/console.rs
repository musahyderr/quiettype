//! The terminal window mello prints to.

/// Switches the console to UTF-8, so Hindi, Arabic, Chinese… print as letters, not "?".
/// Windows consoles start in an old code page (often 437 or 1252) that has no such letters.
pub fn use_utf8() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::SetConsoleOutputCP;
        const UTF8: u32 = 65001;
        // SAFETY: a plain Win32 call; failing just leaves the old code page (only the display suffers).
        let _ = unsafe { SetConsoleOutputCP(UTF8) };
    }
}
