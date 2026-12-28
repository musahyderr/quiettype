//! The talk key on a Mac: an "event tap" sees every key press in every app, as the keyboard
//! hook does on Windows. macOS allows that only to apps you tick in System Settings →
//! Privacy & Security → Accessibility, so until then the listener asks once and waits.

use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::Duration;

use super::cg::*;
use crate::hotkey::{self, KeyEvent, KeyState};
use crate::keymap;

thread_local! {
    // The tap's callback gets no context of ours, so its state lives on the tap's thread.
    static STATE: RefCell<Option<(KeyState, Sender<KeyEvent>)>> = const { RefCell::new(None) };
}

/// The tap, so the callback can switch it back on if macOS switches it off.
static TAP: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());

/// Whether Quiet Type may listen to keys and press them (ticked under Accessibility).
pub fn allowed() -> bool {
    // SAFETY: a plain query with no arguments.
    unsafe { AXIsProcessTrusted() }
}

/// Shows macOS's own "Quiet Type would like to control this computer" request, which leads
/// to the Accessibility list. Asking again while it is open does nothing.
pub fn ask_for_access() {
    // SAFETY: a one-entry dictionary of Apple's own constants, released after the call.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let options = CFDictionaryCreate(
            null_mut(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        AXIsProcessTrustedWithOptions(options);
        if !options.is_null() {
            CFRelease(options);
        }
    }
}

/// Is this key down right now, as the keyboard itself says?
pub fn is_down(vk: u32) -> Option<bool> {
    let code = (0..=0x7F).find(|&code| keymap::mac_vk(code) == Some(vk))?;
    // SAFETY: a plain query about one key.
    Some(unsafe { CGEventSourceKeyState(SOURCE_HID, code) })
}

/// macOS calls this for every key press, release and modifier change.
extern "C" fn on_key(_proxy: Ref, kind: u32, event: Ref, _user: Ref) -> Ref {
    if kind == TAP_DISABLED_BY_TIMEOUT || kind == TAP_DISABLED_BY_USER {
        let tap = TAP.load(Ordering::Relaxed);
        if !tap.is_null() {
            // SAFETY: our own live tap.
            unsafe { CGEventTapEnable(tap, true) };
        }
        return event;
    }
    // SAFETY: `event` is the live keyboard event macOS passed in.
    let (code, flags, mark) = unsafe {
        (
            CGEventGetIntegerValueField(event, FIELD_KEYCODE) as u16,
            CGEventGetFlags(event),
            CGEventGetIntegerValueField(event, FIELD_USER_DATA),
        )
    };
    let Some((vk, down)) = keymap::mac_event(kind, code, flags) else { return event };
    let injected = mark == super::OUR_KEYS;
    let keep = STATE.with(|cell| match cell.borrow_mut().as_mut() {
        Some((state, tx)) => hotkey::feed(state, tx, vk, down, injected),
        None => false,
    });
    // Returning nothing keeps the key from your apps (a talk key that would type).
    if keep { null_mut() } else { event }
}

/// Starts listening for the talk key on a new thread. Never fails: without Accessibility it
/// asks once, then waits for the tick and starts by itself (no restart needed).
pub fn spawn_listener(tx: Sender<KeyEvent>) -> anyhow::Result<JoinHandle<()>> {
    let talk = hotkey::talk_key();
    let handle = std::thread::Builder::new().name("hotkey".into()).spawn(move || {
        STATE.with(|cell| *cell.borrow_mut() = Some((KeyState::new(talk), tx)));
        let mask = (1u64 << keymap::MAC_KEY_DOWN) | (1 << keymap::MAC_KEY_UP) | (1 << keymap::MAC_FLAGS_CHANGED);
        let mut asked = false;
        loop {
            // SAFETY: creates a tap owned by this thread for the rest of the program.
            let tap = unsafe { CGEventTapCreate(SESSION_TAP, HEAD_INSERT, TAP_DEFAULT, mask, on_key, null_mut()) };
            if !tap.is_null() {
                TAP.store(tap, Ordering::Relaxed);
                println!("Listening for the talk key.");
                // SAFETY: the tap and its run-loop source live until the program ends.
                unsafe {
                    let source = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
                    CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
                    CGEventTapEnable(tap, true);
                    CFRunLoopRun();
                }
                return;
            }
            if !asked {
                println!("Quiet Type needs Accessibility (System Settings → Privacy & Security) to hear the talk key.");
                ask_for_access();
                asked = true;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    })?;
    Ok(handle)
}
