//! Starting Quiet Type when you sign in ("Start with Windows"; "Open at login" on a Mac).
//!
//! - **Windows:** a line in your own part of the registry
//!   (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value "Quiet Type") that Windows
//!   reads when you sign in. The same value the 1.0.0 installer's tick made, so the uninstaller
//!   removes it too.
//! - **Mac:** a small "launch agent" file in your own `~/Library/LaunchAgents`.
//! - **Linux:** a `quiet-type.desktop` file in `~/.config/autostart`, which every desktop
//!   (GNOME, KDE, Xfce…) reads at sign-in.
//!
//! Each names the program without `--open`, so Quiet Type starts quietly in the tray or menu bar.

use std::path::{Path, PathBuf};

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "Quiet Type";

/// The Mac launch agent's name (also its file name, with `.plist`).
pub const MAC_LABEL: &str = "io.github.musahyderr.quiettype";

/// The command Windows runs at sign-in: the program's path in quotes (it has a space in it).
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether this copy runs from where it will still be at the next sign-in. On a Mac it may not:
/// opened from the disk image, or from the hidden place macOS runs a fresh download in.
pub fn settled() -> bool {
    !cfg!(target_os = "macos") || std::env::current_exe().is_ok_and(|exe| lasting(&exe))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn lasting(mac_exe: &Path) -> bool {
    !mac_exe.starts_with("/Volumes") && !mac_exe.to_string_lossy().contains("/AppTranslocation/")
}

/// Whether a sign-in file starts `exe`, and not a copy that has since been moved or removed.
#[cfg_attr(windows, allow(dead_code))]
fn starts(file: &str, exe: &Path) -> bool {
    let wanted = if file.starts_with("<?xml") {
        // The path is the second <string> of the launch agent made here.
        launch_agent(exe).lines().map(str::trim).filter(|l| l.starts_with("<string>")).nth(1).map(str::to_string)
    } else {
        desktop_entry(exe).lines().find(|l| l.starts_with("Exec=")).map(str::to_string)
    };
    wanted.is_some_and(|wanted| file.lines().any(|l| l.trim() == wanted))
}

/// The Mac launch agent: run the program once at sign-in.
pub fn launch_agent(exe: &Path) -> String {
    let xml = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{MAC_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#,
        xml(&exe.to_string_lossy())
    )
}

/// The Linux autostart entry. `Exec` quotes the path the way the desktop-entry rules ask.
pub fn desktop_entry(exe: &Path) -> String {
    let mut quoted = String::from("\"");
    for c in exe.to_string_lossy().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    format!(
        "[Desktop Entry]\nType=Application\nName=Quiet Type\nComment=Offline voice typing\nExec={quoted}\nIcon=quiet-type\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// Where the Mac or Linux sign-in file goes (`None` on Windows, or without a home folder).
#[cfg(not(windows))]
fn sign_in_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/LaunchAgents").join(format!("{MAC_LABEL}.plist")));
    }
    if cfg!(target_os = "linux") {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        return Some(config.join("autostart/quiet-type.desktop"));
    }
    None
}

/// The program to start: the running one (on Linux, the AppImage file if it is one, since the
/// running path inside it disappears when it closes).
#[cfg_attr(windows, allow(dead_code))]
fn program() -> std::io::Result<PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(image) if cfg!(target_os = "linux") => Ok(PathBuf::from(image)),
        _ => std::env::current_exe(),
    }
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
        let Some(file) = sign_in_file().and_then(|f| std::fs::read_to_string(f).ok()) else { return false };
        program().is_ok_and(|exe| starts(&file, &exe))
    }
}

/// Turns starting at sign-in on (for this program, wherever it is installed) or off.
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
    {
        let file = sign_in_file().ok_or_else(|| anyhow::anyhow!("no home folder"))?;
        if on {
            let exe = program()?;
            let text = if cfg!(target_os = "macos") { launch_agent(&exe) } else { desktop_entry(&exe) };
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&file, text)?;
        } else if file.is_file() {
            std::fs::remove_file(&file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Only the pure parts are tested: tests never change this computer's sign-in programs.
    #[test]
    fn the_path_is_quoted_because_it_has_spaces() {
        let exe = Path::new(r"C:\Users\A\AppData\Local\Programs\Quiet Type\Quiet Type.exe");
        assert_eq!(command_for(exe), r#""C:\Users\A\AppData\Local\Programs\Quiet Type\Quiet Type.exe""#);
    }

    #[test]
    fn the_mac_launch_agent_runs_the_app_at_sign_in() {
        let plist = launch_agent(Path::new("/Applications/Quiet Type.app/Contents/MacOS/mello"));
        assert!(plist.contains("<string>/Applications/Quiet Type.app/Contents/MacOS/mello</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(plist.contains(MAC_LABEL));
        assert!(launch_agent(Path::new("/tmp/a&b<c")).contains("/tmp/a&amp;b&lt;c"), "XML-safe");
    }

    #[test]
    fn a_sign_in_file_for_a_copy_that_moved_doesnt_count() {
        let (image, installed) = (Path::new("/Volumes/Quiet Type/Quiet Type.app/Contents/MacOS/mello"), Path::new("/Applications/Quiet Type.app/Contents/MacOS/mello"));
        for file in [launch_agent, desktop_entry] {
            assert!(starts(&file(installed), installed));
            assert!(!starts(&file(image), installed), "it would start nothing");
        }
        assert!(lasting(installed) && !lasting(image));
        assert!(!lasting(Path::new("/private/var/folders/x/T/AppTranslocation/1/d/Quiet Type.app/Contents/MacOS/mello")));
        assert!(!starts("", installed));
    }

    #[test]
    fn the_linux_apps_menu_opens_the_window_but_signing_in_doesnt() {
        assert!(include_str!("../installer/linux/quiet-type.desktop").contains("\nExec=quiet-type --open"));
        assert!(!desktop_entry(Path::new("/opt/quiet-type/quiet-type")).contains("--open"));
    }

    #[test]
    fn the_linux_entry_quotes_the_path() {
        let entry = desktop_entry(Path::new("/home/a/Quiet Type/mello"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/home/a/Quiet Type/mello\"\n"));
        assert!(desktop_entry(Path::new("/opt/$x/m\"o")).contains(r#"Exec="/opt/\$x/m\"o""#));
    }
}
