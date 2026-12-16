//! The terminal window mello prints to.
//!
//! Quiet Type is a windowed program, so opening it never pops up a black terminal window.
//! When it is started from a terminal, `attach` borrows that terminal for its messages.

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

/// Started from a terminal? Then print there. Started from the Start menu? Nothing to do.
pub fn attach() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: a plain Win32 call; without a parent terminal it fails and messages go nowhere.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

/// A terminal window of its own, for the questions `--choose-language` asks: a borrowed one
/// can't be typed into, because the shell that started us reads the keys too.
pub fn open_own() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{AllocConsole, FreeConsole};
        // SAFETY: plain Win32 calls; if they fail, the questions just can't be answered.
        unsafe {
            let _ = FreeConsole();
            let _ = AllocConsole();
        }
    }
}

/// Shows a problem in a plain Windows message box: the only place a windowed program can
/// tell you something went wrong before its own window exists.
pub fn show_problem(text: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::PCWSTR;
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (body, title) = (wide(text), wide("Quiet Type"));
        // SAFETY: both strings end in a zero and live until the box is closed.
        unsafe { MessageBoxW(None, PCWSTR(body.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONERROR) };
    }
    // A Mac: the system's own alert, through AppleScript. The text is passed as an argument,
    // never written into the script, so nothing in it can be run.
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e", "display alert \"Quiet Type\" message (item 1 of argv) as critical", "-e", "end run", text])
            .status();
    }
    // Linux: zenity's box when it is installed (most GNOME desktops); else the message only
    // reaches a terminal.
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("zenity").args(["--error", "--title=Quiet Type", "--no-markup", "--text", text]).status();
    }
}
