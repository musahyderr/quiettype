//! The talk key on Linux (X11): the XInput2 extension sends Quiet Type a copy of every key
//! press ("raw" events) without taking anything from your apps. That is also its limit: a
//! talk key still reaches the app in front, which is why keys that type can't be picked here.

use std::ffi::CStr;
use std::os::raw::c_int;
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

use x11_dl::xinput2::{self, XIRawEvent, XInput2};
use x11_dl::xlib;

use super::Connection;
use crate::hotkey::{self, KeyEvent, KeyState};
use crate::keymap;

/// Starts listening for the talk key on a new thread. Never fails: without X11 (a Wayland-only
/// desktop) it says why and Quiet Type carries on without a talk key.
pub fn spawn_listener(tx: Sender<KeyEvent>) -> anyhow::Result<JoinHandle<()>> {
    let talk = hotkey::talk_key();
    let handle = std::thread::Builder::new().name("hotkey".into()).spawn(move || {
        if let Err(e) = listen(KeyState::new(talk), tx) {
            println!("Couldn't listen for the talk key: {e:#}");
        }
    })?;
    Ok(handle)
}

fn listen(mut state: KeyState, tx: Sender<KeyEvent>) -> anyhow::Result<()> {
    let x = Connection::open()?;
    let xi = XInput2::open().map_err(|e| anyhow::anyhow!("libXi isn't installed: {e}"))?;
    let (display, lib) = (x.display, &x.xlib);
    // SAFETY: X calls on the display this thread opened and alone uses. Event data X hands
    // over is read inside the GetEventData/FreeEventData pair.
    unsafe {
        let (mut opcode, mut first_event, mut first_error) = (0, 0, 0);
        if (lib.XQueryExtension)(display, c"XInputExtension".as_ptr(), &mut opcode, &mut first_event, &mut first_error) == 0 {
            anyhow::bail!("this X server has no XInput extension");
        }
        let (mut major, mut minor) = (2, 0);
        if (xi.XIQueryVersion)(display, &mut major, &mut minor) != 0 {
            anyhow::bail!("this X server's XInput is older than 2.0");
        }
        let ours = test_devices(&xi, display);
        let mut bits = [0u8; 4];
        for event in [xinput2::XI_RawKeyPress, xinput2::XI_RawKeyRelease] {
            bits[(event >> 3) as usize] |= 1 << (event & 7);
        }
        let mut mask = xinput2::XIEventMask { deviceid: xinput2::XIAllMasterDevices, mask_len: bits.len() as c_int, mask: bits.as_mut_ptr() };
        (xi.XISelectEvents)(display, (lib.XDefaultRootWindow)(display), &mut mask, 1);
        (lib.XFlush)(display);
        println!("Listening for the talk key (X11).");
        loop {
            let mut event: xlib::XEvent = std::mem::zeroed();
            (lib.XNextEvent)(display, &mut event);
            let cookie = &mut event.generic_event_cookie;
            if cookie.type_ != xlib::GenericEvent || cookie.extension != opcode {
                continue;
            }
            if (lib.XGetEventData)(display, cookie) == 0 {
                continue;
            }
            let down = cookie.evtype == xinput2::XI_RawKeyPress;
            if down || cookie.evtype == xinput2::XI_RawKeyRelease {
                let raw = &*(cookie.data as *const XIRawEvent);
                let sym = (lib.XkbKeycodeToKeysym)(display, raw.detail as u8, 0, 0);
                if let Some(vk) = keymap::x11_vk(sym) {
                    // Keys Quiet Type pressed itself (the paste) come from the XTEST device.
                    let injected = ours.contains(&raw.sourceid);
                    hotkey::feed(&mut state, &tx, vk, down, injected);
                }
            }
            (lib.XFreeEventData)(display, cookie);
        }
    }
}

/// Is this key down right now? None without X11. Asked 20 times a second while you hold the key,
/// so the connection stays open.
pub fn is_down(vk: u32) -> Option<bool> {
    thread_local! {
        static X: Option<Connection> = Connection::open().ok();
    }
    X.with(|x| {
        let x = x.as_ref()?;
        let mut keys = [0; 32]; // one bit for each of the 256 key codes
        // SAFETY: X calls on this thread's own open display; X fills in the 32 bytes.
        unsafe {
            (x.xlib.XQueryKeymap)(x.display, keys.as_mut_ptr());
            Some((8..=255u8).any(|code| {
                (keys[code as usize / 8] as u8) & (1 << (code % 8)) != 0
                    && keymap::x11_vk((x.xlib.XkbKeycodeToKeysym)(x.display, code, 0, 0)) == Some(vk)
            }))
        }
    })
}

/// The ids of X's "XTEST" devices: keys pressed by programs, such as Quiet Type's paste.
///
/// # Safety
/// `display` must be open.
unsafe fn test_devices(xi: &XInput2, display: *mut xlib::Display) -> Vec<c_int> {
    let mut count = 0;
    // SAFETY: X returns an array of `count` devices, freed below.
    unsafe {
        let devices = (xi.XIQueryDevice)(display, xinput2::XIAllDevices, &mut count);
        if devices.is_null() {
            return Vec::new();
        }
        let ids = std::slice::from_raw_parts(devices, count.max(0) as usize)
            .iter()
            .filter(|d| !d.name.is_null() && CStr::from_ptr(d.name).to_string_lossy().contains("XTEST"))
            .map(|d| d.deviceid)
            .collect();
        (xi.XIFreeDeviceInfo)(devices);
        ids
    }
}
