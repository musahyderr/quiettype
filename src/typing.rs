//! Block 5: typing. Cleans up the model's text and puts it where your cursor is.

use std::thread::sleep;
use std::time::Duration;

use anyhow::Context;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_LCONTROL, VK_V,
};

/// Sound words Whisper writes in round brackets, like "(music)". Compared in lowercase.
const SOUND_WORDS: &[&str] = &[
    "music", "silence", "laughs", "laughing", "laughter", "applause", "noise", "inaudible",
    "coughs", "coughing", "sighs", "blank_audio", "background noise",
];

/// Tidies the model's text: removes non-speech tags and squashes spaces.
/// Never changes the words or punctuation you actually said.
///
/// - `[ANYTHING]` in square brackets is removed (people don't dictate square brackets).
/// - `(something)` in round brackets is removed only if it's a known sound word, like `(music)`.
pub fn clean_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find(['[', '(']) {
        out.push_str(&rest[..i]);
        let open = rest.as_bytes()[i] as char;
        let close = if open == '[' { ']' } else { ')' };
        match rest[i + 1..].find(close) {
            Some(len) => {
                let inside = &rest[i + 1..i + 1 + len];
                let is_tag = open == '[' || SOUND_WORDS.contains(&inside.trim().to_lowercase().as_str());
                if !is_tag {
                    out.push(open);
                    out.push_str(inside);
                    out.push(close);
                }
                rest = &rest[i + 1 + len + 1..];
            }
            None => {
                // No closing bracket: keep the rest as it is.
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One key press or release, in the form `SendInput` wants.
fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Puts text on the clipboard marked "private": Windows keeps it out of clipboard history
/// (Win+V) and never uploads it to cloud clipboard sync. Your dictations stay on this laptop.
pub fn set_private_text(clipboard: &mut arboard::Clipboard, text: &str) -> anyhow::Result<()> {
    use arboard::SetExtWindows;
    clipboard.set().exclude_from_monitoring().text(text.to_string())?;
    Ok(())
}

/// Puts `text` at the cursor of whatever app is in front, by pasting it.
/// Your clipboard is put back the way it was afterwards.
pub fn type_text(text: &str) -> anyhow::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut clipboard = arboard::Clipboard::new().context("Couldn't open the clipboard")?;
    let saved = clipboard.get_text().ok(); // None if it held nothing, or a picture

    // A trailing space, so the next dictation doesn't glue onto this one.
    set_private_text(&mut clipboard, &format!("{text} ")).context("Couldn't put the text on the clipboard")?;
    sleep(Duration::from_millis(30)); // let Windows settle the clipboard

    // Left Ctrl + V: Left, so our own Right Ctrl hotkey never sees it.
    let presses = [key(VK_LCONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_LCONTROL, true)];
    // SAFETY: a plain Win32 call with a correctly sized array of INPUT records.
    let sent = unsafe { SendInput(&presses, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != presses.len() {
        anyhow::bail!("Windows blocked the paste (an app running as administrator can refuse it)");
    }

    sleep(Duration::from_millis(150)); // let the app read the clipboard before we restore it
    match saved {
        // Also private: your old text is already in history once; don't add a second copy.
        Some(old) => set_private_text(&mut clipboard, &old)?,
        None => clipboard.clear()?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn clean_text_keeps_other_scripts() {
        for text in ["नमस्ते दुनिया", "مرحبا بالعالم", "你好，世界。", "یہ اردو ہے۔"] {
            assert_eq!(clean_text(text), text, "must pass through unchanged");
        }
        assert_eq!(clean_text("[BLANK_AUDIO] नमस्ते"), "नमस्ते");
        assert_eq!(clean_text("(music) مرحبا"), "مرحبا");
    }

    use super::*;

    #[test]
    fn removes_tags_and_spaces() {
        assert_eq!(clean_text("  [BLANK_AUDIO]  hello   world (music) "), "hello world");
    }

    #[test]
    fn keeps_normal_text() {
        assert_eq!(clean_text("Meet me at 5, okay?"), "Meet me at 5, okay?");
    }

    #[test]
    fn only_tags_becomes_empty() {
        assert_eq!(clean_text("[BLANK_AUDIO]"), "");
    }

    #[test]
    fn keeps_lowercase_brackets_that_are_words() {
        // Only Whisper's ALL-CAPS tags and known sound words in brackets are removed.
        assert_eq!(clean_text("the answer (in short) is yes"), "the answer (in short) is yes");
    }

    #[test]
    fn removes_known_sound_words_in_brackets() {
        assert_eq!(clean_text("(silence) hi (Laughs) there [Music]"), "hi there");
    }

    #[test]
    #[ignore = "uses the real Windows clipboard"]
    fn dictated_text_is_kept_out_of_clipboard_history() {
        use windows::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
        use windows::core::w;
        let mut clipboard = arboard::Clipboard::new().unwrap();
        let before = clipboard.get_text().ok();
        set_private_text(&mut clipboard, "secret dictation").unwrap();
        // The marker Windows' clipboard history and cloud sync look for, to skip an item.
        let ok = unsafe {
            let marker = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            IsClipboardFormatAvailable(marker).is_ok()
        };
        if let Some(old) = before {
            let _ = set_private_text(&mut clipboard, &old);
        }
        assert!(ok, "the dictation must carry the 'exclude from history' marker");
    }
}
