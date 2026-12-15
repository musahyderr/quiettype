//! "Start with Windows": a line in your own part of the registry
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value "Quiet Type") that Windows reads
//! when you sign in. It names the program without `--open`, so Quiet Type starts quietly by the
//! clock. The same value the 1.0.0 installer's tick made, so the uninstaller removes it too.

use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Quiet Type";

/// The command Windows runs at sign-in: the program's path in quotes (it has a space in it).
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether Quiet Type starts when you sign in.
pub fn is_on() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
        use windows::core::PCWSTR;
        let (key, value) = (wide(RUN_KEY), wide(VALUE));
        // SAFETY: both strings end in a zero; no buffer is passed, so this only asks whether it's there.
        let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, None, None) };
        found.is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Turns starting with Windows on (for this program, wherever it is installed) or off.
pub fn set(on: bool) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
        use windows::core::PCWSTR;
        let (key, value) = (wide(RUN_KEY), wide(VALUE));
        if on {
            let data = wide(&command_for(&std::env::current_exe()?));
            let bytes = (data.len() * 2) as u32;
            // SAFETY: the strings end in a zero and `bytes` is the size of `data`, zero included.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), REG_SZ.0, Some(data.as_ptr().cast()), bytes) }.ok()?;
        } else if is_on() {
            // SAFETY: both strings end in a zero.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr())) }.ok()?;
        }
    }
    #[cfg(not(windows))]
    let _ = on;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Only the pure part is tested: tests never change this laptop's sign-in programs.
    #[test]
    fn the_path_is_quoted_because_it_has_spaces() {
        let exe = Path::new(r"C:\Users\A\AppData\Local\Programs\Quiet Type\Quiet Type.exe");
        assert_eq!(command_for(exe), r#""C:\Users\A\AppData\Local\Programs\Quiet Type\Quiet Type.exe""#);
    }
}
