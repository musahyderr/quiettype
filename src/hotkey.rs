//! Block 1: the hotkey. Notices when the talk key (Right Ctrl unless you pick another in
//! Settings) goes down and up, in any app, and tells the rest of mello through a channel.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Right Ctrl's Windows "virtual key" number: the talk key unless you pick another.
pub const VK_RCONTROL: u32 = 0xA3;
/// The saved setting for the talk key (its virtual key number).
pub const TALK_KEY_SETTING: &str = "talk_key";

/// The talk key now. The hook reads it on every key, so a change works at once.
static TALK_KEY: AtomicU32 = AtomicU32::new(VK_RCONTROL);
/// Set while Settings waits for you to press the new talk key. The window catches that key
/// itself (as Handy-style apps do), so meanwhile the hook stands aside: no dictation starts
/// and no key is kept from the window.
static PICKING: AtomicBool = AtomicBool::new(false);
/// When standing aside ends by itself (Windows' tick count, in ms), so a forgotten "Change"
/// can never leave the talk key off.
static PICK_UNTIL: AtomicU64 = AtomicU64::new(0);

pub fn talk_key() -> u32 {
    TALK_KEY.load(Ordering::Relaxed)
}

pub fn set_talk_key(vk: u32) {
    TALK_KEY.store(vk, Ordering::Relaxed);
}

/// The window is waiting for the new talk key: for up to 10 s the hook lets every key through.
pub fn pick_next_key() {
    // SAFETY: a plain Win32 call with no arguments.
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    PICK_UNTIL.store(now + 10_000, Ordering::Relaxed);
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
    (0x01..=0xFE)
        .filter(|&vk| !key_name(vk).starts_with("Key "))
        .map(|vk| (vk, key_name(vk), talk_key_note(vk), cannot_be_talk_key(vk)))
        .collect()
}

/// Ctrl, Alt and Shift keep working while they are the talk key (Right Ctrl+C still copies).
/// Every other talk key is kept from your apps, so holding P doesn't type ppppp.
pub fn passes_through(vk: u32) -> bool {
    matches!(vk, 0xA0..=0xA5)
}

/// Why this key can't be the talk key, if it can't.
pub fn cannot_be_talk_key(vk: u32) -> Option<&'static str> {
    match vk {
        VK_ESCAPE => Some("Esc cancels a dictation, so it can't also start one."),
        0x01..=0x06 => Some("That's a mouse button. Pick a key on the keyboard."),
        _ => None,
    }
}

/// A note for a talk key that normally types something: it won't while it's the talk key.
pub fn talk_key_note(vk: u32) -> Option<String> {
    let types = matches!(vk, 0x08 | 0x09 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2);
    types.then(|| format!("While it's your talk key, {} won't type in your apps.", key_name(vk)))
}

/// The key's name as people know it, e.g. "Right Ctrl", "F8", "P".
pub fn key_name(vk: u32) -> String {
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
}

impl KeyState {
    pub fn new(talk_key: u32) -> Self {
        Self { talk_key, held: false, chorded: false }
    }

    /// Switches to another talk key (picked in Settings); forgets any half-finished press.
    pub fn set_key(&mut self, talk_key: u32) {
        if talk_key != self.talk_key {
            *self = Self::new(talk_key);
        }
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

// ---- The Windows part: a low-level keyboard hook on its own thread ----

use std::cell::RefCell;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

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
        // SAFETY: a plain Win32 call with no arguments.
        if PICKING.load(Ordering::Relaxed) && standing_aside(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }) {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        let talk = TALK_KEY.load(Ordering::Relaxed);
        HOOK_STATE.with(|cell| {
            if let Some((state, tx)) = cell.borrow_mut().as_mut() {
                state.set_key(talk);
                if let Some(event) = state.on(kb.vkCode, wparam.0 as u32, injected) {
                    let _ = tx.send(event);
                }
            }
        });
        // A talk key that normally types (P, F8, Caps Lock…) is kept from your apps.
        if kb.vkCode == talk && !injected && !passes_through(talk) {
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
        assert_eq!(key_name(0xA3), "Right Ctrl");
        assert_eq!(key_name(0x50), "P");
        assert_eq!(key_name(0x77), "F8");
        assert_eq!(key_name(0x14), "Caps Lock");
        assert_eq!(key_name(0x63), "Numpad 3");
    }

    #[test]
    fn escape_and_mouse_buttons_cannot_be_the_talk_key() {
        assert!(cannot_be_talk_key(VK_ESCAPE).is_some());
        assert!(cannot_be_talk_key(0x01).is_some());
        assert!(cannot_be_talk_key(0x50).is_none());
        assert!(cannot_be_talk_key(VK_RCONTROL).is_none());
    }

    #[test]
    fn typing_keys_get_a_note_and_modifiers_still_work() {
        assert_eq!(talk_key_note(0x50).unwrap(), "While it's your talk key, P won't type in your apps.");
        assert!(talk_key_note(0x77).is_none(), "F8 types nothing");
        assert!(talk_key_note(VK_RCONTROL).is_none());
        assert!(passes_through(VK_RCONTROL) && passes_through(0xA4));
        assert!(!passes_through(0x50) && !passes_through(0x14) && !passes_through(0x5C));
    }

    #[test]
    fn any_key_can_be_the_talk_key() {
        let mut k = KeyState::new(0x7B); // F12
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), None);
        assert_eq!(k.on(0x7B, WM_KEYDOWN, false), Some(KeyEvent::Down));
    }

    #[test]
    fn the_window_gets_every_keys_name_and_note() {
        let table = key_table();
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
}
