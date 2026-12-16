//! Is the microphone switched off in Windows' privacy settings? Then Quiet Type hears only
//! silence, and turning the level up can't help: you have to allow it in Settings → Privacy →
//! Microphone. Windows keeps those switches in the registry as "Allow" or "Deny":
//! - for this device (`HKLM`, set by whoever runs the computer),
//! - for you (`HKCU`), and
//! - for desktop programs like Quiet Type (`HKCU\...\NonPackaged`).

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// Blocked if any of the switches says "Deny". Missing switches mean Windows' default: allowed.
pub fn blocked_by(switches: &[Option<String>]) -> bool {
    switches.iter().flatten().any(|v| v.eq_ignore_ascii_case("Deny"))
}

/// Whether Windows stops Quiet Type from hearing the microphone.
pub fn blocked() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        let nonpackaged = format!(r"{STORE}\NonPackaged");
        blocked_by(&[read(HKEY_LOCAL_MACHINE, STORE), read(HKEY_CURRENT_USER, STORE), read(HKEY_CURRENT_USER, &nonpackaged)])
    }
    // A Mac asks you once, the first time Quiet Type listens; a "no" is kept in System Settings.
    #[cfg(target_os = "macos")]
    {
        crate::mac::mic_blocked()
    }
    #[cfg(target_os = "linux")]
    {
        false
    }
}

#[cfg(windows)]
fn read(root: windows::Win32::System::Registry::HKEY, key: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide("Value"));
    let mut buf = [0u16; 32];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: the strings end in a zero; `bytes` is the buffer's size and Windows writes no more.
    let r = unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)) };
    if r.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_deny_blocks_and_missing_means_allowed() {
        assert!(!blocked_by(&[None, None, None]));
        assert!(!blocked_by(&[Some("Allow".into()), None, Some("Allow".into())]));
        assert!(blocked_by(&[Some("Allow".into()), Some("Deny".into()), None]));
        assert!(blocked_by(&[Some("deny".into())]));
    }
}
