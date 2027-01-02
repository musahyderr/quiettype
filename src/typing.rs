//! Block 5: typing. Cleans up the model's text and puts it where your cursor is.

use std::thread::sleep;
use std::time::Duration;

use anyhow::Context;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_LCONTROL, VK_V,
};

/// Sound words Whisper writes in round brackets, like "(music)". Compared in lowercase.
const SOUND_WORDS: &[&str] = &[
    "music", "silence", "laughs", "laughing", "laughter", "applause", "noise", "inaudible",
    "coughs", "coughing", "sighs", "blank_audio", "background noise",
];

/// Hesitation sounds dropped from what's typed, in every language: no language writes these
/// as words. Multilingual voices such as Parakeet v3 write every "uh" they hear.
const FILLERS: &[&str] = &["uh", "uhh", "uhm", "uhmm", "erm", "ehm", "hmm", "hm", "mhm", "mm"];
/// Sounds that are real words somewhere: "um" is "a" in Portuguese and "around" in German,
/// "er" is "he" in German. Dropped only in the languages listed with them.
/// "eh" is a word in Italian and Catalan ("isn't it?"), "euh", "äh" and "ähm" only hesitations.
const FILLERS_IN: &[(&str, &[&str])] = &[
    ("um", &["en"]),
    ("umm", &["en"]),
    ("er", &["en"]),
    ("eh", &["es"]),
    ("ehh", &["es"]),
    ("emm", &["es"]),
    ("euh", &["fr"]),
    ("äh", &["de"]),
    ("ähm", &["de"]),
];

/// The language you dictate in (the chosen voice's), for the sounds that depend on it.
static LANGUAGE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn set_language(code: &str) {
    *LANGUAGE.lock().unwrap_or_else(|e| e.into_inner()) = code.to_string();
}

fn is_filler(word: &str, lang: &str) -> bool {
    let w = word.to_lowercase();
    FILLERS.contains(&w.as_str()) || FILLERS_IN.iter().any(|(f, langs)| *f == w && langs.contains(&lang))
}

/// Removes hesitation sounds in the language you dictate in (see `set_language`).
pub fn drop_fillers(text: &str) -> String {
    let lang = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    drop_fillers_in(text, if lang.is_empty() { "en" } else { &lang })
}

/// Removes hesitation sounds: "Yes, uh, I'm here. Um so" → "Yes, I'm here. So".
/// A sentence's end mark stays with the word before; a capital moves to the word after.
pub fn drop_fillers_in(text: &str, lang: &str) -> String {
    // "5 mm" and "the ER" are said on purpose: a unit after a number, or letters spelled out.
    const COUNTS: [&str; 24] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty",
        "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "thousand", "half",
    ];
    let meant_it = |core: &str, before: Option<&String>| {
        let spelled = core.chars().count() >= 2 && core.chars().all(char::is_uppercase);
        let unit = core.eq_ignore_ascii_case("mm")
            && before.is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit()) || COUNTS.contains(&b.to_lowercase().rsplit('-').next().unwrap_or_default()));
        spelled || unit
    };
    let mut kept: Vec<String> = Vec::new();
    let mut capital_next = false;
    for word in text.split_whitespace() {
        let core = word.trim_end_matches([',', '.', '!', '?', ';', ':']);
        let marks = &word[core.len()..];
        if is_filler(core, lang) && !meant_it(core, kept.last()) {
            let starts_sentence = kept.last().is_none_or(|w| w.ends_with(['.', '!', '?']));
            if starts_sentence && core.starts_with(char::is_uppercase) {
                capital_next = true;
            }
            // "it uh." becomes "it."
            if let (Some(last), Some(end)) = (kept.last_mut(), marks.chars().find(|c| matches!(c, '.' | '!' | '?'))) {
                if !last.ends_with(['.', '!', '?']) {
                    last.truncate(last.trim_end_matches([',', ';', ':']).len());
                    last.push(end);
                    capital_next = true;
                }
            }
            continue;
        }
        let mut w = word.to_string();
        if capital_next {
            if let Some(first) = w.chars().next() {
                w = first.to_uppercase().chain(w.chars().skip(1)).collect();
            }
            capital_next = false;
        }
        kept.push(w);
    }
    // A comma left hanging at the very end ("Yes, uh") goes.
    if let Some(last) = kept.last_mut() {
        if last.ends_with(',') {
            last.pop();
        }
    }
    kept.join(" ")
}

/// Tidies the model's text: removes non-speech tags and squashes spaces.
/// Never changes the words or punctuation you actually said.
///
/// - `[Music]` in square brackets, in any language, is removed; `a[2]` and `[x+1]` are kept.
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
                // A sound's name stands by itself and has only words in it.
                let apart = !rest[..i].ends_with(|c: char| c.is_alphanumeric());
                let named = inside.chars().filter(|c| c.is_alphabetic()).count() > 2 && inside.chars().all(|c| c.is_alphabetic() || c.is_whitespace() || "_-'’,.♪".contains(c) || !c.is_ascii());
                let is_tag = (open == '[' && apart && (named || inside.trim().is_empty())) || SOUND_WORDS.contains(&inside.trim().to_lowercase().as_str());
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
#[cfg(windows)]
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
/// On a Mac and on Linux the same mark tells clipboard managers not to keep it.
pub fn set_private_text(clipboard: &mut arboard::Clipboard, text: &str) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        clipboard.set().exclude_from_monitoring().text(text.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        use arboard::SetExtApple;
        clipboard.set().exclude_from_history().text(text.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        use arboard::SetExtLinux;
        clipboard.set().exclude_from_history().text(text.to_string())?;
    }
    Ok(())
}

/// For an app Quiet Type can't type into (one running as administrator on Windows, any app
/// before a Mac allows it, a Wayland app on Linux): leaves `text` on the clipboard, marked
/// private, for you to paste. Your old clipboard isn't kept.
pub fn copy_for_you(text: &str) -> anyhow::Result<()> {
    let mut clipboard = open_clipboard_for_typing()?;
    set_private_text(&mut clipboard, text).context("Couldn't put the text on the clipboard")
}

/// How long the app in front gets to read the clipboard before yours is put back.
/// A busy app that reads it later would paste your old copy instead of your words.
const PASTE_WAIT: Duration = Duration::from_millis(300);

/// Puts `text` at the cursor of whatever app is in front, by pasting it.
/// Your clipboard is put back the way it was afterwards.
/// `typed` is called the moment the words were pasted, before the clipboard is back.
pub fn type_text(text: &str, typed: impl FnOnce()) -> anyhow::Result<()> {
    if text.is_empty() {
        typed();
        return Ok(());
    }
    // Everything you had copied (text, a picture, files, formatted text), to put back after.
    // Unreadable (another app holds it)? Then it isn't touched: your words are in History.
    let saved = ClipboardSnapshot::take()?;
    let mut clipboard = open_clipboard_for_typing()?;

    // A trailing space, so the next dictation doesn't glue onto this one.
    let ours = format!("{text} ");
    set_private_text(&mut clipboard, &ours).context("Couldn't put the text on the clipboard")?;
    sleep(Duration::from_millis(30)); // let the system settle the clipboard

    let pasted = press_paste();
    if pasted.is_ok() {
        typed();
    }

    sleep(PASTE_WAIT); // let the app read the clipboard before we restore it
    // Yours comes back even if the paste was refused.
    let back = give_back(clipboard, &saved, &ours);
    pasted.and(back)
}

/// A Copy button: `text`, for you to paste wherever and whenever you like. It may stay in this
/// laptop's own clipboard history (Win+V), but Windows never sends it to cloud clipboard sync.
pub fn copy_on_request(text: &str) -> anyhow::Result<()> {
    let mut clipboard = open_clipboard_for_typing()?;
    let set = clipboard.set();
    #[cfg(windows)]
    let set = arboard::SetExtWindows::exclude_from_cloud(set);
    set.text(text).context("Couldn't put the text on the clipboard")
}

/// Puts back what was copied before `ours` was pasted.
fn give_back(mut clipboard: arboard::Clipboard, saved: &ClipboardSnapshot, ours: &str) -> anyhow::Result<()> {
    // You (or an app) copied something meanwhile: that is yours now, so it stays.
    let changed = match clipboard.get_text() {
        Ok(now) => now != ours,
        Err(arboard::Error::ContentNotAvailable) => true,
        Err(_) => false,
    };
    drop(clipboard);
    if changed {
        return Ok(());
    }
    saved.restore().context("Couldn't put your clipboard back")
}

/// The clipboard. On Linux the clipboard's contents live in the program that put them there,
/// so Quiet Type keeps one handle open for good: what it puts back stays pasteable after.
fn open_clipboard_for_typing() -> anyhow::Result<arboard::Clipboard> {
    #[cfg(target_os = "linux")]
    {
        static KEEPER: std::sync::OnceLock<std::sync::Mutex<Option<arboard::Clipboard>>> = std::sync::OnceLock::new();
        let keeper = KEEPER.get_or_init(|| std::sync::Mutex::new(arboard::Clipboard::new().ok()));
        if let Ok(mut slot) = keeper.lock() {
            if slot.is_none() {
                *slot = arboard::Clipboard::new().ok();
            }
        }
    }
    arboard::Clipboard::new().context("Couldn't open the clipboard")
}

/// Presses the paste keys in the app in front: Left Ctrl+V on Windows and Linux (Left, so
/// a Right Ctrl talk key never sees it), Cmd+V on a Mac.
fn press_paste() -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        let presses = [key(VK_LCONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_LCONTROL, true)];
        // SAFETY: a plain Win32 call with a correctly sized array of INPUT records.
        let sent = unsafe { SendInput(&presses, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize != presses.len() {
            anyhow::bail!("Windows blocked the paste (an app running as administrator can refuse it)");
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    return crate::mac::press_paste();
    #[cfg(target_os = "linux")]
    return crate::linux::press_paste();
}

#[cfg(target_os = "macos")]
use crate::mac::pasteboard::Snapshot as ClipboardSnapshot;

/// What was on the clipboard, on Linux: its text or its picture (the forms arboard can read
/// back on X11). Other forms, such as copied files, aren't kept yet.
#[cfg(target_os = "linux")]
struct ClipboardSnapshot {
    text: Option<String>,
    image: Option<arboard::ImageData<'static>>,
}

#[cfg(target_os = "linux")]
impl ClipboardSnapshot {
    fn take() -> anyhow::Result<Self> {
        let mut clipboard = arboard::Clipboard::new().context("Couldn't open the clipboard")?;
        let image = clipboard.get_image().ok().map(|i| i.to_owned_img());
        let text = clipboard.get_text().ok();
        Ok(Self { text, image })
    }

    fn restore(&self) -> anyhow::Result<()> {
        use arboard::SetExtLinux;
        let mut clipboard = open_clipboard_for_typing()?;
        if let Some(image) = &self.image {
            clipboard.set().exclude_from_history().image(image.clone())?;
        } else if let Some(text) = &self.text {
            clipboard.set().exclude_from_history().text(text.clone())?;
        } else {
            clipboard.clear()?;
        }
        Ok(())
    }
}

/// A copy of everything on the clipboard, in every format it was offered in, so a dictation
/// can borrow the clipboard and give it back exactly: text stays formatted, a copied picture
/// stays a picture, files copied in Explorer can still be pasted.
#[cfg(windows)]
struct ClipboardSnapshot {
    formats: Vec<(u32, Vec<u8>)>,
}

#[cfg(windows)]
impl ClipboardSnapshot {
    /// The most it keeps. A huge copy (a whole spreadsheet as pictures) is skipped past this.
    const MAX_BYTES: usize = 256 * 1024 * 1024;

    fn take() -> anyhow::Result<Self> {
        use windows::Win32::Foundation::HGLOBAL;
        use windows::Win32::System::DataExchange::{CloseClipboard, EnumClipboardFormats, GetClipboardData};
        use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
        let mut formats = Vec::new();
        if !open_clipboard() {
            anyhow::bail!("another app is holding the clipboard");
        }
        let mut total = 0usize;
        let mut format = 0u32;
        loop {
            // SAFETY: the clipboard is open (above) until CloseClipboard below.
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if !is_memory_format(format) {
                continue;
            }
            // SAFETY: the clipboard is open; a memory format's handle is an HGLOBAL, read
            // under GlobalLock for exactly GlobalSize bytes and unlocked straight after.
            unsafe {
                let Ok(handle) = GetClipboardData(format) else { continue };
                let global = HGLOBAL(handle.0);
                let size = GlobalSize(global);
                let ptr = GlobalLock(global) as *const u8;
                if ptr.is_null() {
                    continue;
                }
                if size > 0 && total + size <= Self::MAX_BYTES {
                    formats.push((format, std::slice::from_raw_parts(ptr, size).to_vec()));
                    total += size;
                }
                let _ = GlobalUnlock(global);
            }
        }
        // SAFETY: opened above.
        let _ = unsafe { CloseClipboard() };
        Ok(Self { formats })
    }

    /// Puts it all back. An empty snapshot leaves the clipboard empty, as it was. The restored
    /// copy is kept out of clipboard history (Win+V): it is already there once.
    fn restore(&self) -> anyhow::Result<()> {
        use windows::Win32::Foundation::{GlobalFree, HANDLE};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, RegisterClipboardFormatW, SetClipboardData,
        };
        use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
        use windows::core::w;
        if !open_clipboard() {
            anyhow::bail!("another app is holding the clipboard");
        }
        // SAFETY: the clipboard is open until CloseClipboard below. Each block is allocated
        // movable, filled under GlobalLock, and handed to the clipboard, which then owns it
        // (freed here only if SetClipboardData refuses it).
        unsafe {
            let _ = EmptyClipboard();
            let put = |format: u32, bytes: &[u8]| {
                let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return };
                let ptr = GlobalLock(global) as *mut u8;
                if ptr.is_null() {
                    let _ = GlobalFree(Some(global));
                    return;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                let _ = GlobalUnlock(global);
                if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
                    let _ = GlobalFree(Some(global));
                }
            };
            if !self.formats.is_empty() {
                let private = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
                for (format, bytes) in &self.formats {
                    if *format != private {
                        put(*format, bytes);
                    }
                }
                if private != 0 {
                    put(private, &[0]);
                }
            }
            let _ = CloseClipboard();
        }
        Ok(())
    }
}

/// Opens the clipboard, waiting up to half a second for another app to let go of it.
#[cfg(windows)]
fn open_clipboard() -> bool {
    use windows::Win32::System::DataExchange::OpenClipboard;
    for _ in 0..25 {
        // SAFETY: a plain Win32 call; every successful open is closed by the caller.
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        sleep(Duration::from_millis(20));
    }
    false
}

/// Formats whose data is a block of memory, which can be copied byte for byte. The others
/// hold GDI handles (bitmaps, metafiles, palettes) or are drawn by their app on request;
/// Windows rebuilds a bitmap from the DIB copy, which is kept.
#[cfg(windows)]
fn is_memory_format(format: u32) -> bool {
    const BITMAP: u32 = 2;
    const METAFILEPICT: u32 = 3;
    const PALETTE: u32 = 9;
    const ENHMETAFILE: u32 = 14;
    !matches!(format, BITMAP | METAFILEPICT | PALETTE | ENHMETAFILE) && !(0x80..=0x8F).contains(&format) && !(0x200..=0x3FF).contains(&format)
}

#[cfg(test)]
mod filler_tests {
    use super::drop_fillers_in;
    fn en(t: &str) -> String {
        drop_fillers_in(t, "en")
    }

    #[test]
    fn hesitations_go() {
        assert_eq!(en("Yes, uh I updated it"), "Yes, I updated it");
        assert_eq!(en("Um, so it works."), "So it works.");
        assert_eq!(en("It's fine. Um the rest uh is good"), "It's fine. The rest is good");
        assert_eq!(en("I think uh."), "I think.");
        assert_eq!(en("Uh"), "");
        assert_eq!(en("Yes, uh"), "Yes");
    }

    #[test]
    fn real_words_stay() {
        assert_eq!(en("Umbrella under the hummus."), "Umbrella under the hummus.");
        assert_eq!(en("Meet me at 5, okay?"), "Meet me at 5, okay?");
    }

    #[test]
    fn a_multilingual_voice_loses_its_uhs_too() {
        // What Parakeet v3 typed in the owner's first test, set to Spanish.
        assert_eq!(
            drop_fillers_in("The first one. Uh it's really bad. Uh just make sure that it's uh better.", "es"),
            "The first one. It's really bad. Just make sure that it's better."
        );
        assert_eq!(drop_fillers_in("Hmm, bueno, ehm vamos.", "es"), "Bueno, vamos.");
    }

    #[test]
    fn um_and_er_are_words_in_some_languages() {
        assert_eq!(drop_fillers_in("Wir treffen uns um 5 Uhr, er kommt auch.", "de"), "Wir treffen uns um 5 Uhr, er kommt auch.");
        assert_eq!(drop_fillers_in("Comprei um carro.", "pt"), "Comprei um carro.");
        assert_eq!(drop_fillers_in("Uh, er kommt.", "de"), "Er kommt.");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn spanish_french_and_german_hesitations_go_in_their_own_language() {
        assert_eq!(drop_fillers_in("Eh, quiero un café, emm, con leche.", "es"), "Quiero un café, con leche.");
        assert_eq!(drop_fillers_in("Je voudrais, euh, un café.", "fr"), "Je voudrais, un café.");
        assert_eq!(drop_fillers_in("Ich hätte gern, äh, einen Kaffee. Ähm danke.", "de"), "Ich hätte gern, einen Kaffee. Danke.");
        // "eh" is a word in Italian: kept there.
        assert_eq!(drop_fillers_in("Bello, eh?", "it"), "Bello, eh?");
    }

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
    fn audit_real_words_and_symbols_are_never_cleaned_away() {
        let clean = |t: &str| drop_fillers_in(&clean_text(t), "en");
        let wrong: Vec<_> = [
            ("Use a 5 mm drill.", "Use a 5 mm drill."),
            ("Make it five mm wide.", "Make it five mm wide."),
            ("Send it to the ER.", "Send it to the ER."),
            ("The index is a[2].", "The index is a[2]."),
            ("Solve [x+1] first.", "Solve [x+1] first."),
            ("I never said that.", "I never said that."),
            ("Do not send it.", "Do not send it."),
            ("[Music] Um, hello.", "Hello."),
            ("[MUSIC PLAYING] Mm, er, yes.", "Yes."),
            ("[Música] hola", "hola"),
        ]
        .into_iter()
        .filter(|(said, want)| clean(said) != *want)
        .map(|(said, _)| format!("{said} -> {}", clean(said)))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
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

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real Windows clipboard"]
    fn what_you_copy_while_it_types_is_kept() {
        let yours = ClipboardSnapshot::take().unwrap();
        let set = |t: &str| arboard::Clipboard::new().unwrap().set_text(t).unwrap();
        let get = || arboard::Clipboard::new().unwrap().get_text().unwrap();
        let mut results = Vec::new();
        for copied_meanwhile in [None, Some("copied just now")] {
            set("copied before");
            let before = ClipboardSnapshot::take().unwrap();
            let mut clipboard = arboard::Clipboard::new().unwrap();
            set_private_text(&mut clipboard, "dictated ").unwrap();
            if let Some(t) = copied_meanwhile {
                clipboard.set_text(t).unwrap();
            }
            give_back(clipboard, &before, "dictated ").unwrap();
            results.push(get());
        }
        yours.restore().unwrap();
        assert_eq!(results, ["copied before", "copied just now"]);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real Windows clipboard"]
    fn a_dictation_gives_back_everything_you_had_copied() {
        use windows::Win32::System::DataExchange::{GetClipboardData, RegisterClipboardFormatW};
        use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
        use windows::core::w;
        let yours = ClipboardSnapshot::take().unwrap();
        // Something copied in two formats: plain text and an app's own (like formatted text).
        let custom = unsafe { RegisterClipboardFormatW(w!("Quiet Type test format")) };
        let copied = ClipboardSnapshot { formats: vec![(13, "hola\0".encode_utf16().flat_map(u16::to_le_bytes).collect()), (custom, vec![1, 2, 3, 250])] };
        copied.restore().unwrap();
        // A dictation borrows the clipboard and gives it back.
        let before = ClipboardSnapshot::take().unwrap();
        let mut clipboard = arboard::Clipboard::new().unwrap();
        set_private_text(&mut clipboard, "dictated words").unwrap();
        drop(clipboard);
        before.restore().unwrap();
        // Both formats are back, byte for byte.
        let read = |format: u32| -> Option<Vec<u8>> {
            assert!(open_clipboard());
            let out = unsafe {
                GetClipboardData(format).ok().map(|h| {
                    let g = windows::Win32::Foundation::HGLOBAL(h.0);
                    let p = GlobalLock(g) as *const u8;
                    let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
                    let _ = GlobalUnlock(g);
                    v
                })
            };
            let _ = unsafe { windows::Win32::System::DataExchange::CloseClipboard() };
            out
        };
        let custom_back = read(custom);
        let text_back = arboard::Clipboard::new().unwrap().get_text().ok();
        yours.restore().unwrap();
        assert_eq!(custom_back.as_deref(), Some(&[1u8, 2, 3, 250][..]));
        assert_eq!(text_back.as_deref(), Some("hola"));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real Windows clipboard"]
    fn a_copied_picture_is_still_a_picture_after_a_dictation() {
        use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
        let yours = ClipboardSnapshot::take().unwrap();
        // A 2x2 picture, as apps copy it (CF_DIB: a BITMAPINFOHEADER, then 32-bit pixels).
        let mut dib = Vec::new();
        for v in [40u32, 2, 2] { dib.extend(v.to_le_bytes()); }
        dib.extend(1u16.to_le_bytes()); // planes
        dib.extend(32u16.to_le_bytes()); // bits per pixel
        for v in [0u32, 16, 0, 0, 0, 0] { dib.extend(v.to_le_bytes()); }
        dib.extend([255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
        ClipboardSnapshot { formats: vec![(8, dib)] }.restore().unwrap();
        let before = ClipboardSnapshot::take().unwrap();
        let mut clipboard = arboard::Clipboard::new().unwrap();
        set_private_text(&mut clipboard, "dictated words").unwrap();
        drop(clipboard);
        before.restore().unwrap();
        // Paste-able as a picture again (Windows makes the bitmap from the DIB), and no text.
        let picture = unsafe { IsClipboardFormatAvailable(2) }.is_ok() && unsafe { IsClipboardFormatAvailable(8) }.is_ok();
        let text = unsafe { IsClipboardFormatAvailable(13) }.is_ok();
        yours.restore().unwrap();
        assert!(picture, "the picture came back");
        assert!(!text, "no dictated text left behind");
    }

    #[cfg(windows)]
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

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real clipboard"]
    fn the_copy_button_keeps_text_off_the_cloud_clipboard() {
        use windows::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
        use windows::core::w;
        let saved = ClipboardSnapshot::take().unwrap();
        copy_on_request("violet 827").unwrap();
        let mut clipboard = arboard::Clipboard::new().unwrap();
        let text = clipboard.get_text().unwrap();
        let ok = unsafe {
            let marker = RegisterClipboardFormatW(w!("CanUploadToCloudClipboard"));
            IsClipboardFormatAvailable(marker).is_ok()
        };
        give_back(clipboard, &saved, "violet 827").unwrap();
        assert_eq!(text, "violet 827");
        assert!(ok, "copied text must carry the 'don't upload' marker");
    }
}
