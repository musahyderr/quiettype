//! The Mac's own parts of Quiet Type: the talk key, the paste, the pasteboard, and a few
//! questions about the system. Everything else is shared with Windows and Linux.

mod cg;
pub mod keys;
pub mod pasteboard;

use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;

use anyhow::Context;
use cg::*;

/// The number Quiet Type attaches to the keys it presses, so its own listener ignores them.
pub(crate) const OUR_KEYS: i64 = 0x5154_7970; // "QTyp"

/// Presses Cmd+V in the app in front, as if from the keyboard.
pub fn press_paste() -> anyhow::Result<()> {
    if !keys::allowed() {
        anyhow::bail!("Quiet Type isn't allowed to type yet. Tick it in System Settings → Privacy & Security → Accessibility.");
    }
    // SAFETY: every object made here is released before returning.
    unsafe {
        let source = CGEventSourceCreate(SOURCE_HID);
        for down in [true, false] {
            let key = CGEventCreateKeyboardEvent(source, KEY_V, down);
            if key.is_null() {
                continue;
            }
            CGEventSetFlags(key, FLAG_COMMAND);
            CGEventSetIntegerValueField(key, FIELD_USER_DATA, OUR_KEYS);
            CGEventPost(HID_TAP, key);
            CFRelease(key);
        }
        if !source.is_null() {
            CFRelease(source);
        }
    }
    Ok(())
}

/// The name of the app in front, e.g. "safari" (lowercase, so names compare cleanly).
pub fn front_app() -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: NSWorkspace may be asked from any thread.
        let app = unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }?;
        let name = unsafe { app.localizedName() }?.to_string();
        (!name.trim().is_empty()).then(|| name.trim().to_lowercase())
    })
}

/// The number of the app in front (its process), to notice that you went to another app.
pub fn front_app_id() -> Option<isize> {
    use objc2_app_kit::NSWorkspace;
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: NSWorkspace may be asked from any thread; the process number is a plain int.
        let app = unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }?;
        let pid: i32 = unsafe { objc2::msg_send![&*app, processIdentifier] };
        (pid > 0).then_some(pid as isize)
    })
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static objc2_foundation::NSString;
}

/// Whether macOS has refused Quiet Type the microphone (you said no, or a profile forbids it).
/// Not asked yet counts as allowed: macOS asks you the first time Quiet Type listens.
pub fn mic_blocked() -> bool {
    use objc2::runtime::AnyClass;
    let Some(class) = AnyClass::get(c"AVCaptureDevice") else { return false };
    // SAFETY: +[AVCaptureDevice authorizationStatusForMediaType:] takes a media type string and
    // returns a plain number: 0 not asked, 1 restricted, 2 denied, 3 allowed.
    let status: isize = unsafe { objc2::msg_send![class, authorizationStatusForMediaType: AVMediaTypeAudio] };
    matches!(status, 1 | 2)
}

/// The Mac's preferred languages, most wanted first (e.g. "de-DE", "en-GB").
pub fn preferred_languages() -> Vec<String> {
    use objc2::runtime::AnyClass;
    use objc2_foundation::{NSArray, NSString};
    objc2::rc::autoreleasepool(|_| {
        let Some(class) = AnyClass::get(c"NSLocale") else { return Vec::new() };
        // SAFETY: +[NSLocale preferredLanguages] returns an array of strings.
        let list: objc2::rc::Retained<NSArray<NSString>> = unsafe { objc2::msg_send![class, preferredLanguages] };
        list.iter().map(|s| s.to_string()).collect()
    })
}

unsafe extern "C" {
    fn sysctlbyname(name: *const c_char, old: *mut c_void, old_len: *mut usize, new: *const c_void, new_len: usize) -> i32;
}

/// The memory this Mac has, in bytes.
pub fn total_ram() -> Option<u64> {
    let name: &CStr = c"hw.memsize";
    let mut bytes = 0u64;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: hw.memsize is one 64-bit number; `len` says how much room there is.
    let ok = unsafe { sysctlbyname(name.as_ptr(), (&raw mut bytes).cast(), &mut len, null_mut(), 0) } == 0;
    ok.then_some(bytes)
}

/// Opens a file, folder, web address or System Settings page with the Mac's `open`.
pub fn open(target: &str) -> anyhow::Result<()> {
    std::process::Command::new("/usr/bin/open").arg(target).spawn().context("Couldn't run open")?;
    Ok(())
}
