//! Which app is in front (the one your words get typed into), e.g. "notepad.exe".
//! Saved with each dictation so history can say where you said it.

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PWSTR;

/// The file name of the app in front, or `None` if Windows won't say.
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
    fn asking_never_panics() {
        let _ = foreground_app(); // may be None in a test runner; must not crash
    }
}
