//! The few CoreGraphics, CoreFoundation and Accessibility calls Quiet Type makes, declared by
//! hand from Apple's headers. Pointers to Apple's objects are kept as `*mut c_void`.

use std::ffi::c_void;

pub type Ref = *mut c_void;
pub type TapCallback = extern "C" fn(proxy: Ref, kind: u32, event: Ref, user: Ref) -> Ref;

/// `kCGSessionEventTap`: keys as the logged-in user's session sees them.
pub const SESSION_TAP: u32 = 1;
/// `kCGHIDEventTap`: where a posted key enters, as if typed on the keyboard.
pub const HID_TAP: u32 = 0;
/// `kCGHeadInsertEventTap`: ahead of other listeners.
pub const HEAD_INSERT: u32 = 0;
/// `kCGEventTapOptionDefault`: may keep a key from apps (needs Accessibility).
pub const TAP_DEFAULT: u32 = 0;
/// `kCGEventTapDisabledByTimeout` / `…ByUserInput`: the system switched the tap off.
pub const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
pub const TAP_DISABLED_BY_USER: u32 = 0xFFFF_FFFF;
/// `kCGKeyboardEventKeycode`: which key.
pub const FIELD_KEYCODE: u32 = 9;
/// `kCGEventSourceUserData`: a number the sender of an event may attach.
pub const FIELD_USER_DATA: u32 = 42;
/// `kCGEventSourceStateHIDSystemState`.
pub const SOURCE_HID: i32 = 1;
/// `kCGEventFlagMaskCommand`.
pub const FLAG_COMMAND: u64 = 0x0010_0000;
/// `kVK_ANSI_V`.
pub const KEY_V: u16 = 0x09;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: TapCallback, user: Ref) -> Ref;
    pub fn CGEventTapEnable(tap: Ref, enable: bool);
    pub fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    pub fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    pub fn CGEventGetFlags(event: Ref) -> u64;
    pub fn CGEventSetFlags(event: Ref, flags: u64);
    pub fn CGEventSourceCreate(state: i32) -> Ref;
    pub fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    pub fn CGEventPost(tap: u32, event: Ref);
    pub fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFMachPortCreateRunLoopSource(allocator: Ref, port: Ref, order: isize) -> Ref;
    pub fn CFRunLoopGetCurrent() -> Ref;
    pub fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    pub fn CFRunLoopRun();
    pub fn CFRelease(object: Ref);
    pub fn CFDictionaryCreate(allocator: Ref, keys: *const Ref, values: *const Ref, count: isize, key_callbacks: *const c_void, value_callbacks: *const c_void) -> Ref;
    pub static kCFRunLoopCommonModes: Ref;
    pub static kCFBooleanTrue: Ref;
    pub static kCFTypeDictionaryKeyCallBacks: c_void;
    pub static kCFTypeDictionaryValueCallBacks: c_void;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
    pub static kAXTrustedCheckOptionPrompt: Ref;
}
