//! Block 1: the hotkey. Notices when the talk key (Right Ctrl for now) goes down and up,
//! in any app, and tells the rest of mello through a channel.

/// Right Ctrl's Windows "virtual key" number. Any other key can be used instead later.
pub const VK_RCONTROL: u32 = 0xA3;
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
        HOOK_STATE.with(|cell| {
            if let Some((state, tx)) = cell.borrow_mut().as_mut() {
                if let Some(event) = state.on(kb.vkCode, wparam.0 as u32, injected) {
                    let _ = tx.send(event);
                }
            }
        });
    }
    // Always pass the key on, so Ctrl still works normally in every app.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Starts listening for `talk_key` (use `VK_RCONTROL` for Right Ctrl) on a new thread.
/// Every Down/Up is sent into `tx`. Returns an error if Windows refuses the hook.
pub fn spawn_listener(talk_key: u32, tx: Sender<KeyEvent>) -> anyhow::Result<JoinHandle<()>> {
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
    fn any_key_can_be_the_talk_key() {
        let mut k = KeyState::new(0x7B); // F12
        assert_eq!(k.on(0xA3, WM_KEYDOWN, false), None);
        assert_eq!(k.on(0x7B, WM_KEYDOWN, false), Some(KeyEvent::Down));
    }
}
