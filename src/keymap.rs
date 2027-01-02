//! Keys on every system, in Windows' numbers.
//!
//! Quiet Type names keys by Windows' "virtual key" numbers everywhere: that is what the talk
//! key setting saves, and what the window's key picker sends (browsers report the same
//! numbers on every system). The Mac and Linux listeners get their own key codes, and this
//! file turns them into those numbers. It is plain lookups, so it is tested on all three systems.

/// The systems Quiet Type runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

/// The system this copy of Quiet Type was built for.
pub const CURRENT: Os = if cfg!(target_os = "macos") {
    Os::Mac
} else if cfg!(target_os = "linux") {
    Os::Linux
} else {
    Os::Windows
};

impl Os {
    /// The name the window's page uses ("windows", "mac", "linux").
    pub fn name(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Mac => "mac",
            Os::Linux => "linux",
        }
    }
}

// ---- macOS ----

/// A Mac key code (Apple's `kVK_…` numbers, the key's place on the keyboard) as a Windows key
/// number. Caps Lock and fn are left out: a Mac reports them as switches, not presses.
pub fn mac_vk(code: u16) -> Option<u32> {
    let vk = match code {
        0x00 => 0x41, 0x0B => 0x42, 0x08 => 0x43, 0x02 => 0x44, 0x0E => 0x45, 0x03 => 0x46, // A B C D E F
        0x05 => 0x47, 0x04 => 0x48, 0x22 => 0x49, 0x26 => 0x4A, 0x28 => 0x4B, 0x25 => 0x4C, // G H I J K L
        0x2E => 0x4D, 0x2D => 0x4E, 0x1F => 0x4F, 0x23 => 0x50, 0x0C => 0x51, 0x0F => 0x52, // M N O P Q R
        0x01 => 0x53, 0x11 => 0x54, 0x20 => 0x55, 0x09 => 0x56, 0x0D => 0x57, 0x07 => 0x58, // S T U V W X
        0x10 => 0x59, 0x06 => 0x5A,                                                         // Y Z
        0x1D => 0x30, 0x12 => 0x31, 0x13 => 0x32, 0x14 => 0x33, 0x15 => 0x34,               // 0 1 2 3 4
        0x17 => 0x35, 0x16 => 0x36, 0x1A => 0x37, 0x1C => 0x38, 0x19 => 0x39,               // 5 6 7 8 9
        0x18 => 0xBB, 0x1B => 0xBD, 0x1E => 0xDD, 0x21 => 0xDB, 0x27 => 0xDE,               // = - ] [ '
        0x29 => 0xBA, 0x2A => 0xDC, 0x2B => 0xBC, 0x2C => 0xBF, 0x2F => 0xBE, 0x32 => 0xC0, // ; \ , / . `
        0x24 => 0x0D, 0x4C => 0x0D, 0x30 => 0x09, 0x31 => 0x20, 0x33 => 0x08, 0x35 => 0x1B, // Return, Enter, Tab, Space, Delete, Esc
        0x75 => 0x2E, 0x72 => 0x2D, 0x73 => 0x24, 0x77 => 0x23, 0x74 => 0x21, 0x79 => 0x22, // Fwd Delete, Help, Home, End, Page Up/Down
        0x7B => 0x25, 0x7E => 0x26, 0x7C => 0x27, 0x7D => 0x28,                             // arrows
        0x7A => 0x70, 0x78 => 0x71, 0x63 => 0x72, 0x76 => 0x73, 0x60 => 0x74, 0x61 => 0x75, // F1-F6
        0x62 => 0x76, 0x64 => 0x77, 0x65 => 0x78, 0x6D => 0x79, 0x67 => 0x7A, 0x6F => 0x7B, // F7-F12
        0x69 => 0x7C, 0x6B => 0x7D, 0x71 => 0x7E, 0x6A => 0x7F, 0x40 => 0x80, 0x4F => 0x81, // F13-F18
        0x50 => 0x82, 0x5A => 0x83,                                                         // F19 F20
        0x52 => 0x60, 0x53 => 0x61, 0x54 => 0x62, 0x55 => 0x63, 0x56 => 0x64,               // keypad 0-4
        0x57 => 0x65, 0x58 => 0x66, 0x59 => 0x67, 0x5B => 0x68, 0x5C => 0x69,               // keypad 5-9
        0x43 => 0x6A, 0x45 => 0x6B, 0x4E => 0x6D, 0x41 => 0x6E, 0x4B => 0x6F,               // keypad * + - . /
        0x38 => 0xA0, 0x3C => 0xA1, 0x3B => 0xA2, 0x3E => 0xA3, 0x3A => 0xA4, 0x3D => 0xA5, // Shift, Control, Option
        0x37 => 0x5B, 0x36 => 0x5C,                                                         // Command
        _ => return None,
    };
    Some(vk)
}

/// The bit a Mac sets in an event's flags while this modifier key (by key code) is held.
/// Modifier keys arrive as "flags changed", so this is how down is told from up.
fn mac_modifier_bit(code: u16) -> Option<u64> {
    Some(match code {
        0x3B => 0x0000_0001, // left Control
        0x38 => 0x0000_0002, // left Shift
        0x3C => 0x0000_0004, // right Shift
        0x37 => 0x0000_0008, // left Command
        0x36 => 0x0000_0010, // right Command
        0x3A => 0x0000_0020, // left Option
        0x3D => 0x0000_0040, // right Option
        0x3E => 0x0000_2000, // right Control
        _ => return None,
    })
}

/// CoreGraphics event types the talk key listens to.
pub const MAC_KEY_DOWN: u32 = 10;
pub const MAC_KEY_UP: u32 = 11;
pub const MAC_FLAGS_CHANGED: u32 = 12;

/// One Mac keyboard event as (Windows key number, went down?), or `None` for a key Quiet Type
/// doesn't use.
pub fn mac_event(kind: u32, code: u16, flags: u64) -> Option<(u32, bool)> {
    let vk = mac_vk(code)?;
    match kind {
        MAC_KEY_DOWN => Some((vk, true)),
        MAC_KEY_UP => Some((vk, false)),
        MAC_FLAGS_CHANGED => mac_modifier_bit(code).map(|bit| (vk, flags & bit != 0)),
        _ => None,
    }
}

// ---- Linux (X11) ----

/// An X11 key symbol (the key's meaning in the first keyboard layout, e.g. `Control_R`) as a
/// Windows key number.
pub fn x11_vk(sym: u64) -> Option<u32> {
    let vk = match sym {
        0x61..=0x7a => sym as u32 - 0x20,  // a-z
        0x41..=0x5a | 0x30..=0x39 => sym as u32, // A-Z, 0-9
        0x20 => 0x20,
        0x3b => 0xBA, 0x3d => 0xBB, 0x2c => 0xBC, 0x2d => 0xBD, 0x2e => 0xBE, 0x2f => 0xBF, // ; = , - . /
        0x60 => 0xC0, 0x5b => 0xDB, 0x5c => 0xDC, 0x5d => 0xDD, 0x27 => 0xDE, 0x3c => 0xE2, // ` [ \ ] ' <
        0xff08 => 0x08, 0xff09 => 0x09, 0xff0d => 0x0D, 0xff13 => 0x13, 0xff14 => 0x91, 0xff1b => 0x1B,
        0xff50 => 0x24, 0xff51 => 0x25, 0xff52 => 0x26, 0xff53 => 0x27, 0xff54 => 0x28,
        0xff55 => 0x21, 0xff56 => 0x22, 0xff57 => 0x23, 0xff61 => 0x2C, 0xff63 => 0x2D,
        0xff67 => 0x5D, 0xff7f => 0x90, 0xffff => 0x2E,
        0xffbe..=0xffd5 => (sym - 0xffbe) as u32 + 0x70, // F1-F24
        0xffb0..=0xffb9 => (sym - 0xffb0) as u32 + 0x60, // keypad digits (Num Lock on)
        // Keypad keys with Num Lock off, by the digit printed on them.
        0xff9e => 0x60, 0xff9c => 0x61, 0xff99 => 0x62, 0xff9b => 0x63, 0xff96 => 0x64,
        0xff9d => 0x65, 0xff98 => 0x66, 0xff95 => 0x67, 0xff97 => 0x68, 0xff9a => 0x69,
        0xff9f | 0xffae => 0x6E, 0xffaa => 0x6A, 0xffab => 0x6B, 0xffad => 0x6D, 0xffaf => 0x6F, 0xff8d => 0x0D,
        0xffe1 => 0xA0, 0xffe2 => 0xA1, 0xffe3 => 0xA2, 0xffe4 => 0xA3, 0xffe5 => 0x14,
        0xffe9 => 0xA4, 0xffea | 0xfe03 => 0xA5, // Alt, and AltGr on the right
        0xffeb => 0x5B, 0xffec => 0x5C,          // Super (the Windows key)
        _ => return None,
    };
    Some(vk)
}

/// A key with no number of its own here (a Cyrillic or Arabic letter, say). It can't be the talk
/// key, but pressed together with it, it still makes a shortcut and not a dictation.
pub const OTHER_KEY: u32 = 0xFF;

/// Any X11 key, for the listener.
pub fn x11_key(sym: u64) -> u32 {
    x11_vk(sym).unwrap_or(OTHER_KEY)
}

/// Every key number the listener on `os` can report: the window offers only these.
pub fn can_report(vk: u32, os: Os) -> bool {
    match os {
        Os::Windows => true,
        Os::Mac => (0..=0x7F).any(|code| mac_vk(code) == Some(vk)),
        Os::Linux => {
            (0x20..=0x7a).chain(0xfe03..=0xfe03).chain(0xff08..=0xffff).any(|sym| x11_vk(sym) == Some(vk))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_keys_become_windows_numbers() {
        assert_eq!(mac_vk(0x3D), Some(0xA5), "Right Option");
        assert_eq!(mac_vk(0x36), Some(0x5C), "Right Command");
        assert_eq!(mac_vk(0x00), Some(0x41), "A");
        assert_eq!(mac_vk(0x09), Some(0x56), "V");
        assert_eq!(mac_vk(0x35), Some(0x1B), "Esc");
        assert_eq!(mac_vk(0x64), Some(0x77), "F8");
        assert_eq!(mac_vk(0x39), None, "Caps Lock is a switch on a Mac");
        assert_eq!(mac_vk(0x3F), None, "fn");
    }

    #[test]
    fn every_letter_and_digit_has_one_mac_key() {
        for vk in (0x41..=0x5A).chain(0x30..=0x39).chain(0x70..=0x7B) {
            let codes: Vec<u16> = (0..=0x7F).filter(|&c| mac_vk(c) == Some(vk)).collect();
            assert_eq!(codes.len(), 1, "key {vk:#04X} has codes {codes:?}");
        }
    }

    #[test]
    fn mac_modifiers_go_down_and_up_by_their_flag() {
        // Right Option pressed: the right-Option bit (0x40) is set, with the general Option bit.
        assert_eq!(mac_event(MAC_FLAGS_CHANGED, 0x3D, 0x0008_0040), Some((0xA5, true)));
        assert_eq!(mac_event(MAC_FLAGS_CHANGED, 0x3D, 0x0000_0100), Some((0xA5, false)));
        // Left Option still held while the right one is let go: the right one is up.
        assert_eq!(mac_event(MAC_FLAGS_CHANGED, 0x3D, 0x0008_0020), Some((0xA5, false)));
        assert_eq!(mac_event(MAC_FLAGS_CHANGED, 0x36, 0x0010_0010), Some((0x5C, true)));
        assert_eq!(mac_event(MAC_KEY_DOWN, 0x23, 0), Some((0x50, true)), "P");
        assert_eq!(mac_event(MAC_KEY_UP, 0x23, 0), Some((0x50, false)));
        assert_eq!(mac_event(MAC_FLAGS_CHANGED, 0x23, 0), None, "a letter never 'changes flags'");
        assert_eq!(mac_event(99, 0x23, 0), None);
    }

    #[test]
    fn x11_keys_become_windows_numbers() {
        assert_eq!(x11_vk(0xffe4), Some(0xA3), "Control_R");
        assert_eq!(x11_vk(0xfe03), Some(0xA5), "AltGr");
        assert_eq!(x11_vk(0x70), Some(0x50), "p");
        assert_eq!(x11_vk(0x50), Some(0x50), "P");
        assert_eq!(x11_vk(0xffc5), Some(0x77), "F8");
        assert_eq!(x11_vk(0xff1b), Some(0x1B), "Escape");
        assert_eq!(x11_vk(0xff9c), Some(0x61), "keypad 1 with Num Lock off");
        assert_eq!(x11_vk(0x1008ff11), None, "a volume key");
    }

    #[test]
    fn each_system_offers_its_own_keys() {
        assert!(can_report(0xA5, Os::Mac) && can_report(0x5C, Os::Mac));
        assert!(!can_report(0x14, Os::Mac), "no Caps Lock on a Mac");
        assert!(!can_report(0x5D, Os::Mac), "no Menu key on a Mac");
        assert!(can_report(0xA3, Os::Linux) && can_report(0x77, Os::Linux) && can_report(0x14, Os::Linux));
        assert!(can_report(0x5D, Os::Windows));
    }
}
