//! Asking the system to open things: a web page, a folder, a settings page, a text file.
//! Windows uses Explorer, a Mac `open`, Linux `xdg-open`. Each returns at once.

use std::path::Path;

/// What can be opened.
pub enum Place<'a> {
    /// A web address (checked by the caller: https only).
    Web(&'a str),
    /// A folder, in the file manager.
    Folder(&'a Path),
    /// A file, shown selected in its folder.
    FileInFolder(&'a Path),
    /// A text file, in a text editor.
    TextFile(&'a Path),
    /// The microphone's privacy switches.
    MicPrivacy,
    /// The sound settings (microphone level).
    SoundSettings,
    /// The Mac's Accessibility list (where Quiet Type is allowed to hear and press keys).
    Accessibility,
}

/// Opens `place`. Places a system doesn't have (a Mac's Accessibility on Windows) do nothing.
pub fn open(place: Place) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use std::process::Command;
        match place {
            Place::Web(url) => Command::new("explorer.exe").arg(url).spawn()?,
            Place::Folder(dir) => Command::new("explorer.exe").arg(dir).spawn()?,
            Place::FileInFolder(file) => Command::new("explorer.exe").arg(format!("/select,{}", file.display())).spawn()?,
            Place::TextFile(file) => Command::new("notepad.exe").arg(file).spawn()?,
            Place::MicPrivacy => Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn()?,
            Place::SoundSettings => Command::new("explorer.exe").arg("ms-settings:sound").spawn()?,
            Place::Accessibility => return Ok(()),
        };
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        const SETTINGS: &str = "x-apple.systempreferences:com.apple.preference";
        match place {
            Place::Web(url) => crate::mac::open(url),
            Place::Folder(dir) => crate::mac::open(&dir.to_string_lossy()),
            Place::FileInFolder(file) => {
                std::process::Command::new("/usr/bin/open").arg("-R").arg(file).spawn()?;
                Ok(())
            }
            Place::TextFile(file) => {
                std::process::Command::new("/usr/bin/open").arg("-t").arg(file).spawn()?;
                Ok(())
            }
            Place::MicPrivacy => crate::mac::open(&format!("{SETTINGS}.security?Privacy_Microphone")),
            Place::SoundSettings => crate::mac::open(&format!("{SETTINGS}.sound?input")),
            Place::Accessibility => crate::mac::open(&format!("{SETTINGS}.security?Privacy_Accessibility")),
        }
    }
    #[cfg(target_os = "linux")]
    {
        match place {
            Place::Web(url) => crate::linux::open(Path::new(url)),
            Place::Folder(dir) | Place::TextFile(dir) => crate::linux::open(dir),
            Place::FileInFolder(file) => crate::linux::open(file.parent().unwrap_or(file)),
            // Every desktop has its own settings app; there is no common address for these.
            Place::MicPrivacy | Place::SoundSettings | Place::Accessibility => Ok(()),
        }
    }
}
