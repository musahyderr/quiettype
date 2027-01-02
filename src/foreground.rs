//! Which app is in front (the one your words get typed into), e.g. "notepad.exe" (on a Mac
//! "safari", on Linux "firefox"). Saved with each dictation so history can say where you said it.

#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
#[cfg(windows)]
use windows::core::PWSTR;

/// The name of the app in front, or `None` if the system won't say.
#[cfg(target_os = "macos")]
pub fn foreground_app() -> Option<String> {
    crate::mac::front_app()
}

/// The name of the app in front, or `None` if the system won't say (or it is a Wayland app).
#[cfg(target_os = "linux")]
pub fn foreground_app() -> Option<String> {
    crate::linux::front_app()
}

/// When Quiet Type can't type into the app in front, why (in English; the caller translates
/// it). The words are then left on the clipboard for you to paste.
pub fn why_you_must_paste() -> Option<&'static str> {
    #[cfg(windows)]
    if front_app_is_admin() {
        return Some("That app runs as administrator, so Windows won't let Quiet Type type into it. Your words are copied: press Ctrl+V.");
    }
    #[cfg(target_os = "macos")]
    if !crate::hotkey::allowed() {
        return Some("Quiet Type isn't allowed to type yet: tick it in System Settings → Privacy & Security → Accessibility. Your words are copied: press Cmd+V.");
    }
    #[cfg(target_os = "linux")]
    if crate::linux::on_wayland() && foreground_app().is_none() {
        return Some("Wayland doesn't let Quiet Type type into this app. Your words are copied: press Ctrl+V.");
    }
    None
}

/// The window in front, to notice later that you switched to another one. 0 if unknown. On a
/// Mac it is the app in front: two windows of one app look the same.
pub fn front_window() -> isize {
    #[cfg(windows)]
    // SAFETY: a plain Win32 call.
    return unsafe { GetForegroundWindow() }.0 as isize;
    #[cfg(target_os = "macos")]
    return crate::mac::front_app_id().unwrap_or(0);
    #[cfg(target_os = "linux")]
    crate::linux::front_window().unwrap_or(0)
}

/// Is `window` still in front? While one window hands over to the next there is none at all for
/// a moment, so that is waited out.
pub fn still_in_front(window: isize) -> bool {
    if window == 0 {
        return true; // it wasn't known, so there is nothing to compare
    }
    for _ in 0..10 {
        match front_window() {
            0 => std::thread::sleep(std::time::Duration::from_millis(20)),
            now => return now == window,
        }
    }
    false
}

/// The file name of the app in front, or `None` if Windows won't say.
#[cfg(windows)]
pub fn foreground_app() -> Option<String> {
    // SAFETY: plain Win32 calls; the process handle is closed before returning.
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        file_name(&path)
    }
}

/// "C:\Windows\notepad.exe" → "notepad.exe" (lowercase, so names compare cleanly).
#[cfg_attr(not(windows), allow(dead_code))]
fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['\\', '/']).next()?.trim();
    (!name.is_empty()).then(|| name.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_file_name() {
        assert_eq!(file_name(r"C:\Windows\System32\Notepad.exe").as_deref(), Some("notepad.exe"));
        assert_eq!(file_name(r"C:\Program Files\Google\Chrome\Application\chrome.exe").as_deref(), Some("chrome.exe"));
        assert_eq!(file_name(""), None);
    }

    #[test]
    fn another_window_is_noticed() {
        assert!(still_in_front(0), "nothing to compare with");
        assert!(!still_in_front(-12345), "not the window in front");
    }

    #[test]
    fn asking_never_panics() {
        let _ = foreground_app(); // may be None in a test runner; must not crash
    }
}

/// True when the app in front runs as administrator and Quiet Type doesn't. Windows then
/// silently drops the keys Quiet Type sends it (a protection called UIPI), so the words must
/// be pasted by you instead. Windows also refuses to show us such an app's details: that
/// refusal is the sign.
#[cfg(windows)]
pub fn front_app_is_admin() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // SAFETY: plain Win32 calls; every handle opened here is closed before returning.
    unsafe {
        let elevated = |process: HANDLE| -> Option<bool> {
            let mut token = HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
            let mut info = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, Some((&mut info as *mut TOKEN_ELEVATION).cast()), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
            let _ = CloseHandle(token);
            ok.ok()?;
            Some(info.TokenIsElevated != 0)
        };
        if elevated(GetCurrentProcess()) == Some(true) {
            return false; // Quiet Type itself runs as administrator: nothing is blocked
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        // Can't read its token: it runs above us (administrator). Can read it: ask directly.
        let answer = elevated(process).unwrap_or(true);
        let _ = CloseHandle(process);
        answer
    }
}
