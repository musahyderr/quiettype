//! Block 1: the hotkey. Notices when the talk key (Right Ctrl unless you pick another in
//! Settings) goes down and up, in any app, and tells the rest of mello through a channel.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use crate::keymap::{self, Os};

/// Right Ctrl's Windows "virtual key" number: the talk key on Windows and Linux unless you
/// pick another.
pub const VK_RCONTROL: u32 = 0xA3;
/// Right Option on a Mac (Windows' number for Right Alt, the key in the same place).
pub const VK_ROPTION: u32 = 0xA5;
/// The talk key until you pick another: Right Option on a Mac (many Macs have no Right
/// Control), Right Ctrl elsewhere.
pub const DEFAULT_KEY: u32 = if matches!(keymap::CURRENT, Os::Mac) { VK_ROPTION } else { VK_RCONTROL };
/// The saved setting for the talk key (its virtual key number).
pub const TALK_KEY_SETTING: &str = "talk_key";

/// The talk key now. The hook reads it on every key, so a change works at once.
static TALK_KEY: AtomicU32 = AtomicU32::new(DEFAULT_KEY);
/// Set while Settings waits for you to press the new talk key. The window catches that key
/// itself (as Handy-style apps do), so meanwhile the hook stands aside: no dictation starts
/// and no key is kept from the window.
static PICKING: AtomicBool = AtomicBool::new(false);
/// Set while Quiet Type is paused: a talk key that types (P, say) then types again.
static PAUSED: AtomicBool = AtomicBool::new(false);
pub fn set_paused(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}
/// Set when the talk key turned out to be up although its release never reached us.
static RELEASED_UNSEEN: AtomicBool = AtomicBool::new(false);

/// Is the talk key up right now? The lock screen, a permission prompt or an app run as
/// administrator can swallow the release; without this Quiet Type would listen on and on.
/// Only a key your apps get as well can be asked about (on Linux, every key); for others "no".
pub fn is_up() -> bool {
    #[cfg(windows)]
    {
        let key = talk_key();
        // SAFETY: a plain query; the top bit says whether the key is down.
        passes_through(key) && unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key as i32) } >= 0
    }
    #[cfg(target_os = "macos")]
    {
        let key = talk_key();
        up_for_sure(key, passes_through(key).then(|| crate::mac::keys::is_down(key)).flatten(), &SEEN_DOWN)
    }
    #[cfg(target_os = "linux")]
    {
        let key = talk_key();
        up_for_sure(key, crate::linux::keys::is_down(key), &SEEN_DOWN)
    }
}

/// The talk key the system has once told us is down. Until it has, its "up" isn't believed: a
/// system that can't tell would otherwise end every dictation at once.
#[cfg(not(windows))]
static SEEN_DOWN: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(windows, allow(dead_code))]
fn up_for_sure(key: u32, down: Option<bool>, seen_down: &AtomicU32) -> bool {
    match down {
        Some(true) => {
            seen_down.store(key, Ordering::Relaxed);
            false
        }
        Some(false) => seen_down.load(Ordering::Relaxed) == key,
        None => false,
    }
}

/// Forget that the key is held, so the next press counts as a new one.
pub fn release_unseen() {
    RELEASED_UNSEEN.store(true, Ordering::Relaxed);
}
/// When standing aside ends by itself (ms on `now_ms`'s clock), so a forgotten "Change" can
/// never leave the talk key off.
static PICK_UNTIL: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the hotkey first asked: a clock that only goes forward.
fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn talk_key() -> u32 {
    TALK_KEY.load(Ordering::Relaxed)
}

pub fn set_talk_key(vk: u32) {
    TALK_KEY.store(vk, Ordering::Relaxed);
}

/// The window is waiting for the new talk key: for up to 10 s the hook lets every key through.
pub fn pick_next_key() {
    PICK_UNTIL.store(now_ms() + 10_000, Ordering::Relaxed);
    PICKING.store(true, Ordering::Relaxed);
}

/// The window has the new key (or you gave up): the talk key works again.
pub fn stop_picking() {
    PICKING.store(false, Ordering::Relaxed);
}

/// Whether the hook stands aside now (while picking, until the deadline).
fn standing_aside(now: u64) -> bool {
    if !PICKING.load(Ordering::Relaxed) {
        return false;
    }
    if now > PICK_UNTIL.load(Ordering::Relaxed) {
        PICKING.store(false, Ordering::Relaxed);
        return false;
    }
    true
}

/// Every key mello can name, with its name and what to say if it is picked: the window uses
/// this to show a key the moment you press it, with the same words Rust uses.
pub fn key_table() -> Vec<(u32, String, Option<String>, Option<&'static str>)> {
    key_table_on(keymap::CURRENT)
}

fn key_table_on(os: Os) -> Vec<(u32, String, Option<String>, Option<&'static str>)> {
    (0x01..=0xFE)
        .filter(|&vk| !key_name_on(vk, os).starts_with("Key ") && keymap::can_report(vk, os))
        .map(|vk| (vk, key_name_on(vk, os), talk_key_note_on(vk, os), cannot_be_talk_key_on(vk, os)))
        .collect()
}

/// Ctrl, Alt and Shift keep working while they are the talk key (Right Ctrl+C still copies),
/// and so does Command on a Mac. Every other talk key is kept from your apps, so holding P
/// doesn't type ppppp.
pub fn passes_through(vk: u32) -> bool {
    passes_through_on(vk, keymap::CURRENT)
}

fn passes_through_on(vk: u32, os: Os) -> bool {
    matches!(vk, 0xA0..=0xA5) || (os == Os::Mac && matches!(vk, 0x5B | 0x5C))
}

/// Why this key can't be the talk key, if it can't.
pub fn cannot_be_talk_key(vk: u32) -> Option<&'static str> {
    cannot_be_talk_key_on(vk, keymap::CURRENT)
}

fn cannot_be_talk_key_on(vk: u32, os: Os) -> Option<&'static str> {
    match vk {
        VK_ESCAPE => Some("Esc cancels a dictation, so it can't also start one."),
        0x01..=0x06 => Some("That's a mouse button. Pick a key on the keyboard."),
        // Linux lets an app listen to keys but not keep them from other apps.
        _ if os == Os::Linux && (types_text(vk) || vk == VK_DELETE) => {
            Some("On Linux the talk key still reaches your apps, so pick one that doesn't type, such as Right Ctrl or F8.")
        }
        _ => None,
    }
}

/// Keys that type something in an app (letters, digits, Space, Enter…).
fn types_text(vk: u32) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

/// A note for a talk key that normally types something: it won't while it's the talk key.
pub fn talk_key_note(vk: u32) -> Option<String> {
    talk_key_note_on(vk, keymap::CURRENT)
}

fn talk_key_note_on(vk: u32, os: Os) -> Option<String> {
    (types_text(vk) && os != Os::Linux)
        .then(|| format!("While it's your talk key, {} won't type in your apps.", key_name_on(vk, os)))
}

/// The key's name as people know it, e.g. "Right Ctrl", "F8", "P" (on a Mac, "Right Option").
pub fn key_name(vk: u32) -> String {
    key_name_on(vk, keymap::CURRENT)
}

fn key_name_on(vk: u32, os: Os) -> String {
    let on_this_system = match (os, vk) {
        (Os::Mac, 0x08) => "Delete",
        (Os::Mac, 0x0D) => "Return",
        (Os::Mac, 0x2D) => "Help",
        (Os::Mac, 0x2E) => "Forward Delete",
        (Os::Mac, 0x5B) => "Left Command",
        (Os::Mac, 0x5C) => "Right Command",
        (Os::Mac, 0xA2) => "Left Control",
        (Os::Mac, 0xA3) => "Right Control",
        (Os::Mac, 0xA4) => "Left Option",
        (Os::Mac, 0xA5) => "Right Option",
        (Os::Linux, 0x5B) => "Left Super",
        (Os::Linux, 0x5C) => "Right Super",
        _ => "",
    };
    if !on_this_system.is_empty() {
        return on_this_system.to_string();
    }
    let named = match vk {
        0x08 => "Backspace", 0x09 => "Tab", 0x0D => "Enter", 0x13 => "Pause", 0x14 => "Caps Lock", 0x1B => "Esc",
        0x20 => "Space", 0x21 => "Page Up", 0x22 => "Page Down", 0x23 => "End", 0x24 => "Home",
        0x25 => "Left arrow", 0x26 => "Up arrow", 0x27 => "Right arrow", 0x28 => "Down arrow",
        0x2C => "Print Screen", 0x2D => "Insert", 0x2E => "Delete",
        0x5B => "Left Windows", 0x5C => "Right Windows", 0x5D => "Menu",
        0x90 => "Num Lock", 0x91 => "Scroll Lock",
        0xA0 => "Left Shift", 0xA1 => "Right Shift", 0xA2 => "Left Ctrl", 0xA3 => "Right Ctrl",
        0xA4 => "Left Alt", 0xA5 => "Right Alt",
        0xBA => ";", 0xBB => "=", 0xBC => ",", 0xBD => "-", 0xBE => ".", 0xBF => "/", 0xC0 => "`",
        0xDB => "[", 0xDC => "\\", 0xDD => "]", 0xDE => "'", 0xE2 => "\\ (extra)",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x60..=0x69 => format!("Numpad {}", vk - 0x60),
        0x6A => "Numpad *".into(), 0x6B => "Numpad +".into(), 0x6D => "Numpad -".into(),
        0x6E => "Numpad .".into(), 0x6F => "Numpad /".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("Key {vk:#04X}"),
    }
}
/// Escape: cancels a dictation (mello only listens; the key still reaches your app).
const VK_ESCAPE: u32 = 0x1B;
const VK_DELETE: u32 = 0x2E;

// The four Windows messages a keyboard hook can see.
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_SYSKEYDOWN: u32 = 0x104;
const WM_SYSKEYUP: u32 = 0x105;

/// What the talk key just did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Down,
    Up,
    /// Escape was pressed (whatever mello is doing; the control thread decides if it matters).
    Escape,
    /// Another key went down while the talk key was held (a shortcut such as Right Ctrl+C,
    /// not a dictation). Sent once per press.
    Chord,
}

/// Turns the raw stream of keyboard messages into clean Down/Up events for one key.
///
/// It remembers whether the key is held, so Windows' auto-repeat (a new "key down"
/// about 30 times a second while you hold a key) becomes a single `Down`.
pub struct KeyState {
    talk_key: u32,
    held: bool,
    chorded: bool,
    /// Whether this press of the talk key is kept from your apps. Decided as it goes down, so an
    /// app never gets half a press when you pause or resume in the middle of one.
    kept: bool,
}

impl KeyState {
    pub fn new(talk_key: u32) -> Self {
        Self { talk_key, held: false, chorded: false, kept: true }
    }

    /// Switches to another talk key (picked in Settings); forgets any half-finished press.
    pub fn set_key(&mut self, talk_key: u32) {
        if talk_key != self.talk_key {
            *self = Self::new(talk_key);
        }
    }

    /// One keyboard message: tells `tx` what the talk key did, and answers whether the key is kept
    /// from your apps. A talk key that normally types is (P, F8, Caps Lock…), unless paused.
    fn take(&mut self, tx: &std::sync::mpsc::Sender<KeyEvent>, vk: u32, msg: u32, injected: bool, paused: bool) -> bool {
        let event = self.on(vk, msg, injected);
        if event == Some(KeyEvent::Down) {
            self.kept = !paused;
        }
        if let Some(event) = event {
            let _ = tx.send(event);
        }
        vk == self.talk_key && !injected && !passes_through(vk) && self.kept
    }

    /// Feeds one keyboard message in. Returns an event only when something changed.
    /// `injected` is true when a program, not a person, sent the key.
    pub fn on(&mut self, vk: u32, msg: u32, injected: bool) -> Option<KeyEvent> {
        if injected {
            return None;
        }
        if vk == VK_ESCAPE && vk != self.talk_key {
            return matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN).then_some(KeyEvent::Escape);
        }
        if vk != self.talk_key {
            let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
            if down && self.held && !self.chorded {
                self.chorded = true;
                return Some(KeyEvent::Chord);
            }
            return None;
        }
        match msg {
            WM_KEYDOWN | WM_SYSKEYDOWN if !self.held => {
                self.held = true;
                self.chorded = false;
                Some(KeyEvent::Down)
            }
            WM_KEYUP | WM_SYSKEYUP if self.held => {
                self.held = false;
                Some(KeyEvent::Up)
            }
            _ => None,
        }
    }
}

/// What a Mac or Linux listener does with one key press or release: stands aside while the
/// window picks a new key, sends the talk key's events into `tx`, and answers whether the key
/// should be kept from your apps (a talk key that would otherwise type).
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn feed(state: &mut KeyState, tx: &std::sync::mpsc::Sender<KeyEvent>, vk: u32, down: bool, injected: bool) -> bool {
    let aside = PICKING.load(Ordering::Relaxed) && standing_aside(now_ms());
    if RELEASED_UNSEEN.swap(false, Ordering::Relaxed) {
        *state = KeyState::new(talk_key()); // else the next press would look like a held key
    }
    feed_key(state, tx, (vk, down, injected), talk_key(), aside, PAUSED.load(Ordering::Relaxed))
}

/// `feed` with the talk key, "the window is picking" and "paused" given, so it can be tested.
fn feed_key(state: &mut KeyState, tx: &std::sync::mpsc::Sender<KeyEvent>, (vk, down, injected): (u32, bool, bool), talk: u32, aside: bool, paused: bool) -> bool {
    if aside {
        return false;
    }
    state.set_key(talk);
    state.take(tx, vk, if down { WM_KEYDOWN } else { WM_KEYUP }, injected, paused)
}

#[cfg(target_os = "macos")]
pub use crate::mac::keys::{allowed, spawn_listener};
#[cfg(target_os = "linux")]
pub use crate::linux::keys::spawn_listener;
#[cfg(windows)]
pub use windows_hook::spawn_listener;

/// Whether the system lets Quiet Type hear the talk key and press keys in other apps. Only a
/// Mac asks (Privacy & Security → Accessibility); elsewhere this is always true.
#[cfg(not(target_os = "macos"))]
pub fn allowed() -> bool {
    true
}

// ---- The Windows part: a low-level keyboard hook on its own thread ----
#[cfg(windows)]
mod windows_hook {
use std::cell::RefCell;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use super::*;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    SetWindowsHookExW, WH_KEYBOARD_LL,
};

thread_local! {
    // The hook callback can't take extra arguments, so its state lives here,
    // on the hook thread only.
    static HOOK_STATE: RefCell<Option<(KeyState, Sender<KeyEvent>)>> = const { RefCell::new(None) };
}

/// Windows calls this for every key press and release on the whole computer.
/// It must stay tiny and fast: Windows removes hooks that take too long.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL, Windows guarantees lparam points at a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = kb.flags.0 & LLKHF_INJECTED.0 != 0;
        // Picking a new talk key in Settings: the window catches it, so stand aside.
        if PICKING.load(Ordering::Relaxed) && standing_aside(now_ms()) {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        let talk = TALK_KEY.load(Ordering::Relaxed);
        let keep = HOOK_STATE.with(|cell| {
            let mut cell = cell.borrow_mut();
            let Some((state, tx)) = cell.as_mut() else { return false };
            state.set_key(talk);
            if RELEASED_UNSEEN.swap(false, Ordering::Relaxed) {
                *state = KeyState::new(talk);
            }
            state.take(tx, kb.vkCode, wparam.0 as u32, injected, PAUSED.load(Ordering::Relaxed))
        });
        if keep {
            return LRESULT(1);
        }
    }
    // Pass every other key on, so Ctrl still works normally in every app.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Starts listening for the talk key (`set_talk_key`; Right Ctrl until then) on a new thread.
/// Every Down/Up is sent into `tx`. Returns an error if Windows refuses the hook.
pub fn spawn_listener(tx: Sender<KeyEvent>) -> anyhow::Result<JoinHandle<()>> {
    let talk_key = talk_key();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let handle = std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(move || {
            HOOK_STATE.with(|cell| *cell.borrow_mut() = Some((KeyState::new(talk_key), tx)));
            // SAFETY: plain Win32 calls; the hook stays installed for this thread's lifetime.
            let hook = unsafe {
                let module = GetModuleHandleW(None).ok();
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module.map(Into::into), 0)
            };
            if let Err(e) = hook {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            // The message loop: Windows delivers hook calls through it. Runs until the app exits.
            let mut msg = MSG::default();
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {}
        })?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(handle),
        Ok(Err(e)) => anyhow::bail!("Windows refused the keyboard hook: {e}"),
        Err(_) => anyhow::bail!("the hotkey thread stopped before it started"),
    }
}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_and_release() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), Some(KeyEvent::Down));
        assert_eq!(k.on(0xA3, WM_KEYUP, false), Some(KeyEvent::Up));
    }

    #[test]
    fn auto_repeat_gives_one_down() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), Some(KeyEvent::Down));
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), None);
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), None);
    }

    #[test]
    fn other_keys_and_injected_are_ignored() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0xA2, WM_KEYDOWN, false), None); // Left Ctrl
        assert_eq!(k.on(0xA3, WM_KEYDOWN, true), None); // sent by a program, not a person
    }

    #[test]
    fn escape_is_noticed_once_per_press() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(VK_ESCAPE, WM_KEYDOWN, false), Some(KeyEvent::Escape));
        assert_eq!(k.on(VK_ESCAPE, WM_KEYUP, false), None);
        assert_eq!(k.on(VK_ESCAPE, WM_KEYDOWN, true), None, "a program's Escape doesn't count");
    }

    #[test]
    fn another_key_while_held_is_a_chord_once() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0x43, WM_KEYDOWN, false), None, "C alone is nothing");
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), Some(KeyEvent::Down));
        assert_eq!(k.on(0x43, WM_KEYDOWN, false), Some(KeyEvent::Chord), "Right Ctrl+C");
        assert_eq!(k.on(0x56, WM_KEYDOWN, false), None, "only once per press");
        assert_eq!(k.on(0xA3, WM_KEYUP, false), Some(KeyEvent::Up));
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), Some(KeyEvent::Down));
        assert_eq!(k.on(0x43, WM_KEYDOWN, false), Some(KeyEvent::Chord), "a new press can chord again");
    }

    #[test]
    fn a_key_is_up_only_if_the_system_can_tell() {
        let seen = AtomicU32::new(0);
        assert!(!up_for_sure(0xA5, Some(false), &seen), "never said down: it may not know");
        assert!(!up_for_sure(0xA5, Some(true), &seen));
        assert!(up_for_sure(0xA5, Some(false), &seen), "it knew the key was down, so up is up");
        assert!(!up_for_sure(0xA3, Some(false), &seen), "another key");
        assert!(!up_for_sure(0xA5, None, &seen));
    }

    #[test]
    fn up_without_down_is_ignored() {
        assert_eq!(KeyState::new(VK_RCONTROL).on(0xA3, WM_KEYUP, false), None);
    }

    #[test]
    fn sys_messages_count_too() {
        // With Alt held, Windows reports keys as "system" keys.
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0xA3, WM_SYSKEYDOWN, false), Some(KeyEvent::Down));
        assert_eq!(k.on(0xA3, WM_SYSKEYUP, false), Some(KeyEvent::Up));
    }

    #[test]
    fn switching_keys_forgets_a_half_press() {
        let mut k = KeyState::new(VK_RCONTROL);
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), Some(KeyEvent::Down));
        k.set_key(0x50); // P
        assert_eq!(k.on(0xA3, WM_KEYUP, false), None, "Right Ctrl is just a key now");
        assert_eq!(k.on(0x50, WM_KEYDOWN, false), Some(KeyEvent::Down));
    }

    #[test]
    fn keys_have_plain_names() {
        assert_eq!(key_name_on(0xA3, Os::Windows), "Right Ctrl");
        assert_eq!(key_name_on(0x50, Os::Windows), "P");
        assert_eq!(key_name_on(0x77, Os::Windows), "F8");
        assert_eq!(key_name_on(0x14, Os::Windows), "Caps Lock");
        assert_eq!(key_name_on(0x63, Os::Windows), "Numpad 3");
    }

    #[test]
    fn escape_and_mouse_buttons_cannot_be_the_talk_key() {
        assert!(cannot_be_talk_key_on(VK_ESCAPE, Os::Windows).is_some());
        assert!(cannot_be_talk_key_on(0x01, Os::Windows).is_some());
        assert!(cannot_be_talk_key_on(0x50, Os::Windows).is_none());
        assert!(cannot_be_talk_key_on(VK_RCONTROL, Os::Windows).is_none());
    }

    #[test]
    fn typing_keys_get_a_note_and_modifiers_still_work() {
        assert_eq!(talk_key_note_on(0x50, Os::Windows).unwrap(), "While it's your talk key, P won't type in your apps.");
        assert!(talk_key_note_on(0x77, Os::Windows).is_none(), "F8 types nothing");
        assert!(talk_key_note_on(VK_RCONTROL, Os::Windows).is_none());
        assert!(passes_through_on(VK_RCONTROL, Os::Windows) && passes_through_on(0xA4, Os::Windows));
        assert!(!passes_through_on(0x50, Os::Windows) && !passes_through_on(0x14, Os::Windows) && !passes_through_on(0x5C, Os::Windows));
    }

    #[test]
    fn any_key_can_be_the_talk_key() {
        let mut k = KeyState::new(0x7B); // F12
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), None);
        assert_eq!(k.on(0x7B, WM_KEYDOWN, false), Some(KeyEvent::Down));
    }

    #[test]
    fn the_window_gets_every_keys_name_and_note() {
        let table = key_table_on(Os::Windows);
        let find = |vk| table.iter().find(|k| k.0 == vk).cloned();
        assert_eq!(find(VK_RCONTROL).map(|k| k.1), Some("Right Ctrl".to_string()));
        let p = find(0x50).unwrap();
        assert_eq!(p.1, "P");
        assert!(p.2.is_some(), "P types, so it gets a note");
        assert!(find(VK_ESCAPE).unwrap().3.is_some(), "Esc can't be the talk key");
        assert!(table.iter().all(|k| !k.1.starts_with("Key ")), "only keys with real names");
    }

    #[test]
    fn picking_stands_aside_until_done_or_too_late() {
        pick_next_key();
        let until = PICK_UNTIL.load(Ordering::Relaxed);
        assert!(standing_aside(until - 1), "while the window waits for a key");
        stop_picking();
        assert!(!standing_aside(until - 1), "the key came: the talk key works again");
        pick_next_key();
        let until = PICK_UNTIL.load(Ordering::Relaxed);
        assert!(!standing_aside(until + 1), "a forgotten Change ends by itself");
        assert!(!PICKING.load(Ordering::Relaxed));
    }

    #[test]
    fn a_mac_names_its_own_keys_and_starts_on_right_option() {
        assert_eq!(key_name_on(0xA5, Os::Mac), "Right Option");
        assert_eq!(key_name_on(0x5C, Os::Mac), "Right Command");
        assert_eq!(key_name_on(0xA3, Os::Mac), "Right Control");
        assert_eq!(key_name_on(0x77, Os::Mac), "F8");
        assert!(passes_through_on(0x5C, Os::Mac), "Command+C still copies");
        let table = key_table_on(Os::Mac);
        assert!(table.iter().any(|k| k.0 == VK_ROPTION && k.1 == "Right Option"));
        assert!(!table.iter().any(|k| k.0 == 0x14), "Caps Lock can't be picked on a Mac");
        if cfg!(target_os = "macos") {
            assert_eq!(DEFAULT_KEY, VK_ROPTION);
        }
    }

    #[test]
    fn linux_refuses_keys_that_type_because_it_cant_keep_them() {
        assert!(cannot_be_talk_key_on(0x50, Os::Linux).is_some(), "P would still type");
        assert!(cannot_be_talk_key_on(0x20, Os::Linux).is_some(), "Space");
        assert!(cannot_be_talk_key_on(VK_DELETE, Os::Linux).is_some(), "Delete would still delete");
        assert!(cannot_be_talk_key_on(VK_DELETE, Os::Windows).is_none(), "there it is kept from your apps");
        assert!(cannot_be_talk_key_on(VK_RCONTROL, Os::Linux).is_none());
        assert!(cannot_be_talk_key_on(0x77, Os::Linux).is_none(), "F8 types nothing");
        assert!(talk_key_note_on(0x50, Os::Linux).is_none());
        assert_eq!(key_name_on(0x5C, Os::Linux), "Right Super");
    }

    #[test]
    fn paused_the_talk_key_types_again() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let p = 0x50;
        let mut state = KeyState::new(p);
        let mut key = |down, paused| feed_key(&mut state, &tx, (p, down, false), p, false, paused);
        assert!(!key(true, true) && !key(true, true) && !key(false, true), "paused: P, held or not, is just P");
        assert!(key(true, false) && key(false, false), "resumed: kept from your apps");
        assert!(key(true, false) && key(true, true) && key(false, true), "pausing mid-press: the app never saw it go down");
        assert!(!key(true, true) && !key(false, false), "resuming mid-press: the app sees it come up too");
    }

    #[test]
    fn a_shortcut_with_a_russian_letter_is_no_dictation() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut state = KeyState::new(VK_RCONTROL);
        let es = keymap::x11_key(0x06d3); // the letter on the C key
        for (vk, down) in [(VK_RCONTROL, true), (es, true), (es, false), (VK_RCONTROL, false)] {
            feed_key(&mut state, &tx, (vk, down, false), VK_RCONTROL, false, false);
        }
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![KeyEvent::Down, KeyEvent::Chord, KeyEvent::Up]);
    }

    #[test]
    fn a_listener_sends_the_talk_keys_events_and_keeps_typing_keys() {
        let (tx, rx) = std::sync::mpsc::channel();
        let f8 = 0x77;
        let mut state = KeyState::new(f8);
        assert!(feed_key(&mut state, &tx, (f8, true, false), f8, false, false), "F8 is kept from your apps");
        assert!(feed_key(&mut state, &tx, (f8, false, false), f8, false, false));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![KeyEvent::Down, KeyEvent::Up]);
        assert!(!feed_key(&mut state, &tx, (f8, true, true), f8, false, false), "a program's key is never kept");
        assert!(rx.try_recv().is_err(), "and never starts a dictation");
        assert!(!feed_key(&mut state, &tx, (VK_ESCAPE, true, false), f8, false, false), "Esc reaches your app");
        assert_eq!(rx.try_recv(), Ok(KeyEvent::Escape));
        assert!(!feed_key(&mut state, &tx, (VK_RCONTROL, true, false), VK_RCONTROL, false, false), "Right Ctrl still works as Ctrl");
        assert!(!feed_key(&mut state, &tx, (f8, true, false), f8, true, false), "picking a key: stand aside");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![KeyEvent::Down], "only Right Ctrl's press");
    }
}
