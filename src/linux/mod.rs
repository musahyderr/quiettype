//! Linux's own parts of Quiet Type, for X11 desktops: the talk key, the paste, and the app in
//! front. The X11 libraries are loaded when needed (x11-dl), so Quiet Type still opens on a
//! computer without them and only these parts stop working.
//!
//! Wayland (the default on new Ubuntu and Fedora) doesn't let one app hear or press keys in
//! another. There, these work only while an X11 app (one running through XWayland) is in front.

pub mod keys;

use std::ffi::c_ulong;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use anyhow::Context;
use x11_dl::xlib::{self, Display, Xlib};

/// An open connection to the X server, closed when dropped.
struct Connection {
    xlib: Xlib,
    display: *mut Display,
}

impl Connection {
    fn open() -> anyhow::Result<Self> {
        let xlib = Xlib::open().context("libX11 isn't installed")?;
        // SAFETY: opens the display named by $DISPLAY (null means that one).
        let display = unsafe { (xlib.XOpenDisplay)(null()) };
        if display.is_null() {
            anyhow::bail!("there is no X11 display (DISPLAY isn't set)");
        }
        Ok(Self { xlib, display })
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: opened in `open`, closed once.
        unsafe { (self.xlib.XCloseDisplay)(self.display) };
    }
}

/// True in a Wayland session, where the talk key and the paste only reach X11 apps.
pub fn on_wayland() -> bool {
    is_wayland(std::env::var("XDG_SESSION_TYPE").ok().as_deref(), std::env::var_os("WAYLAND_DISPLAY").is_some())
}

fn is_wayland(session_type: Option<&str>, wayland_display: bool) -> bool {
    session_type.map_or(wayland_display, |t| t.eq_ignore_ascii_case("wayland"))
}

/// Presses Ctrl+V in the app in front, through the XTest extension (as if typed).
pub fn press_paste() -> anyhow::Result<()> {
    let x = Connection::open()?;
    let xtest = x11_dl::xtest::Xf86vmode::open().context("libXtst isn't installed")?;
    // SAFETY: plain X calls on the open display; key codes come from the server itself.
    unsafe {
        let ctrl = (x.xlib.XKeysymToKeycode)(x.display, 0xffe3); // Control_L
        let v = (x.xlib.XKeysymToKeycode)(x.display, 0x76); // v
        if ctrl == 0 || v == 0 {
            anyhow::bail!("this keyboard layout has no Ctrl or V key");
        }
        for (key, down) in [(ctrl, 1), (v, 1), (v, 0), (ctrl, 0)] {
            (xtest.XTestFakeKeyEvent)(x.display, key as u32, down, 0);
        }
        (x.xlib.XFlush)(x.display);
    }
    Ok(())
}

/// The program in front (its process name, e.g. "firefox"), from the window manager's
/// `_NET_ACTIVE_WINDOW` and that window's `_NET_WM_PID`.
pub fn front_app() -> Option<String> {
    let x = Connection::open().ok()?;
    // SAFETY: X property reads on the open display; every buffer X returns is freed.
    let pid = unsafe {
        let root = (x.xlib.XDefaultRootWindow)(x.display);
        let window = read_number(&x, root, c"_NET_ACTIVE_WINDOW", xlib::XA_WINDOW)?;
        read_number(&x, window, c"_NET_WM_PID", xlib::XA_CARDINAL)?
    };
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_lowercase())
}

/// The window in front, as the window manager tells it (`_NET_ACTIVE_WINDOW`), or `None` if it
/// doesn't say or a Wayland app is in front.
pub fn front_window() -> Option<isize> {
    let x = Connection::open().ok()?;
    // SAFETY: an X property read on the open display; the buffer X returns is freed.
    unsafe { read_number(&x, (x.xlib.XDefaultRootWindow)(x.display), c"_NET_ACTIVE_WINDOW", xlib::XA_WINDOW) }.map(|w| w as isize)
}

/// The first number in a window's property, or `None` if it isn't set.
///
/// # Safety
/// `x` must be open and `window` a window id (a stale one only makes X return nothing).
unsafe fn read_number(x: &Connection, window: c_ulong, name: &std::ffi::CStr, kind: c_ulong) -> Option<c_ulong> {
    let (mut actual, mut format, mut count, mut after) = (0, 0, 0, 0);
    let mut data: *mut u8 = null_mut();
    // SAFETY: as the caller promised; X allocates `data`, freed below.
    unsafe {
        let atom = (x.xlib.XInternAtom)(x.display, name.as_ptr(), 1);
        if atom == 0 {
            return None;
        }
        let status = (x.xlib.XGetWindowProperty)(x.display, window, atom, 0, 1, 0, kind, &mut actual, &mut format, &mut count, &mut after, &mut data);
        if data.is_null() {
            return None;
        }
        // 32-bit X properties are handed back as C longs.
        let value = (status == 0 && count > 0 && format == 32).then(|| *(data as *const c_ulong));
        (x.xlib.XFree)(data.cast());
        value.filter(|&v| v != 0)
    }
}

/// Opens a file, folder or web address in the program the desktop picks for it.
pub fn open(target: &Path) -> anyhow::Result<()> {
    std::process::Command::new("xdg-open").arg(target).spawn().context("Couldn't run xdg-open")?;
    Ok(())
}

/// The memory this computer has, in bytes (from /proc/meminfo).
pub fn total_ram() -> Option<u64> {
    ram_from_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

fn ram_from_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Your Downloads folder: `XDG_DOWNLOAD_DIR` from `~/.config/user-dirs.dirs` (it is named in
/// your language, and people move it), else `~/Downloads`.
pub fn downloads_folder() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    Some(download_dir_from(&dirs, &home))
}

fn download_dir_from(user_dirs: &str, home: &Path) -> PathBuf {
    for line in user_dirs.lines() {
        let Some(value) = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=") else { continue };
        let value = value.trim().trim_matches('"');
        if let Some(rest) = value.strip_prefix("$HOME") {
            return home.join(rest.trim_start_matches('/'));
        }
        if value.starts_with('/') {
            return PathBuf::from(value);
        }
    }
    home.join("Downloads")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_is_told_from_the_session() {
        assert!(is_wayland(Some("wayland"), true));
        assert!(!is_wayland(Some("x11"), true), "an X11 session with a Wayland socket around");
        assert!(is_wayland(None, true));
        assert!(!is_wayland(None, false));
    }

    #[test]
    fn memory_is_read_from_meminfo() {
        assert_eq!(ram_from_meminfo("MemTotal:       16303428 kB\nMemFree: 1 kB\n"), Some(16_303_428 * 1024));
        assert_eq!(ram_from_meminfo("nothing here"), None);
    }

    #[test]
    fn downloads_follow_user_dirs() {
        let home = Path::new("/home/a");
        assert_eq!(download_dir_from("XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n", home), home.join("Téléchargements"));
        assert_eq!(download_dir_from("# comment\nXDG_DOWNLOAD_DIR=\"/data/dl\"", home), PathBuf::from("/data/dl"));
        assert_eq!(download_dir_from("", home), home.join("Downloads"));
    }
}
