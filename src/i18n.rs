//! Block 19: mello in your language. The window, the pill and the tray menu can show their
//! own words in ten languages. mello starts in the language Windows uses (when it is one of
//! them) and you can pick another in the welcome or in Settings.
//!
//! The translations live in `ui/lang/<code>.json`: one dictionary per language, from the
//! English text to its translation. The pages use them through `ui/i18n.js`; the tray reads
//! the same files here, so a word is translated once for everywhere.

use std::sync::Mutex;

/// The languages mello's own words come in. English is the original.
pub const LANGS: [&str; 10] = ["en", "ar", "ur", "hi", "es", "fr", "de", "pt", "zh", "ru"];
/// The saved setting: the app language you picked (absent: follow Windows).
pub const SETTING: &str = "app_language";

const FILES: [(&str, &str); 9] = [
    ("ar", include_str!("../ui/lang/ar.json")),
    ("ur", include_str!("../ui/lang/ur.json")),
    ("hi", include_str!("../ui/lang/hi.json")),
    ("es", include_str!("../ui/lang/es.json")),
    ("fr", include_str!("../ui/lang/fr.json")),
    ("de", include_str!("../ui/lang/de.json")),
    ("pt", include_str!("../ui/lang/pt.json")),
    ("zh", include_str!("../ui/lang/zh.json")),
    ("ru", include_str!("../ui/lang/ru.json")),
];
const ENGINE: &str = include_str!("../ui/i18n.js");

static CURRENT: Mutex<&str> = Mutex::new("en");

/// The language mello's words are in now.
pub fn current() -> &'static str {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Switches mello's words to `code` (anything unknown means English). Returns the language used.
pub fn set_current(code: &str) -> &'static str {
    let lang = known(code).unwrap_or("en");
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = lang;
    lang
}

fn known(code: &str) -> Option<&'static str> {
    LANGS.iter().copied().find(|l| *l == code)
}

/// The language to start in: the saved choice, else the system's own language, else English.
pub fn pick(saved: Option<&str>) -> &'static str {
    saved.and_then(known).unwrap_or_else(system_language)
}

/// The system's display language, when it is one of mello's.
#[cfg(windows)]
fn system_language() -> &'static str {
    from_windows_id(windows_ui_language())
}

/// A Mac's first preferred language that mello speaks.
#[cfg(target_os = "macos")]
fn system_language() -> &'static str {
    first_known(crate::mac::preferred_languages().iter().map(String::as_str))
}

/// Linux: `LANGUAGE` (a list, most wanted first), else `LC_ALL`, `LC_MESSAGES`, `LANG`.
#[cfg(target_os = "linux")]
fn system_language() -> &'static str {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let list = var("LANGUAGE").or_else(|| var("LC_ALL")).or_else(|| var("LC_MESSAGES")).or_else(|| var("LANG")).unwrap_or_default();
    first_known(list.split(':'))
}

/// The first of these locale names ("de_DE.UTF-8", "pt-BR", "zh-Hans-CN") that is one of
/// mello's languages, else English.
#[cfg_attr(windows, allow(dead_code))]
fn first_known<'a>(names: impl Iterator<Item = &'a str>) -> &'static str {
    names
        .filter_map(|name| {
            let code = name.split(['_', '-', '.', '@']).next()?.to_ascii_lowercase();
            known(&code)
        })
        .next()
        .unwrap_or("en")
}

/// Windows' display language, as a language id (e.g. 0x0420 for Urdu, Pakistan).
#[cfg(windows)]
fn windows_ui_language() -> u16 {
    // SAFETY: a plain Win32 call with no arguments.
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }
}

/// Which of mello's languages a Windows language id is (its low 10 bits name the language).
#[cfg_attr(not(windows), allow(dead_code))]
fn from_windows_id(id: u16) -> &'static str {
    match id & 0x3ff {
        0x01 => "ar",
        0x20 => "ur",
        0x39 => "hi",
        0x0a => "es",
        0x0c => "fr",
        0x07 => "de",
        0x16 => "pt",
        0x04 => "zh",
        0x19 => "ru",
        _ => "en",
    }
}

/// `text` in mello's current language (the English if it has no translation).
pub fn t(text: &str) -> String {
    let lang = current();
    FILES
        .iter()
        .find(|(code, _)| *code == lang)
        .and_then(|(_, json)| serde_json::from_str::<serde_json::Value>(json).ok())
        .and_then(|d| d.get(text).and_then(|v| v.as_str()).map(String::from))
        .unwrap_or_else(|| text.to_string())
}

/// The script a page needs for translations: every dictionary, then the engine.
pub fn script() -> String {
    let dicts: Vec<String> = FILES.iter().map(|(code, json)| format!("{code:?}: {json}")).collect();
    format!("const I18N = {{ {} }};\n{ENGINE}", dicts.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_languages_map_to_ours() {
        assert_eq!(from_windows_id(0x0420), "ur"); // Urdu, Pakistan
        assert_eq!(from_windows_id(0x0401), "ar"); // Arabic, Saudi Arabia
        assert_eq!(from_windows_id(0x3c01), "ar"); // Arabic, Bahrain
        assert_eq!(from_windows_id(0x0804), "zh"); // Chinese, China
        assert_eq!(from_windows_id(0x0416), "pt"); // Portuguese, Brazil
        assert_eq!(from_windows_id(0x0809), "en"); // English, UK
        assert_eq!(from_windows_id(0x0411), "en"); // Japanese: not offered, so English
    }

    #[test]
    fn mac_and_linux_locale_names_map_to_ours() {
        assert_eq!(first_known(["de_DE.UTF-8"].into_iter()), "de");
        assert_eq!(first_known(["pt-BR"].into_iter()), "pt");
        assert_eq!(first_known(["zh-Hans-CN"].into_iter()), "zh");
        assert_eq!(first_known(["ja-JP", "ur-PK"].into_iter()), "ur", "the first one mello speaks");
        assert_eq!(first_known(["C", "POSIX"].into_iter()), "en");
        assert_eq!(first_known([].into_iter()), "en");
    }

    #[test]
    fn a_saved_choice_wins_and_nonsense_is_ignored() {
        assert_eq!(pick(Some("de")), "de");
        assert_eq!(known("xx"), None);
    }

    #[test]
    fn every_dictionary_is_valid_and_uses_the_same_blanks() {
        for (code, json) in FILES {
            let d: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("ui/lang/{code}.json: {e}"));
            for (en, v) in &d {
                let out = v.as_str().unwrap_or_else(|| panic!("{code}: {en:?} is not text"));
                assert!(!out.trim().is_empty(), "{code}: {en:?} is empty");
                for n in 0..4 {
                    let blank = format!("{{{n}}}");
                    assert_eq!(en.contains(&blank), out.contains(&blank), "{code}: {en:?} and {out:?} differ in {blank}");
                }
            }
        }
    }

    #[test]
    fn every_language_translates_every_english_text() {
        // ui/lang/en.json lists every English text mello shows, each with a note for translators.
        let keys = |json: &str| {
            let d: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
            d.keys().cloned().collect::<std::collections::BTreeSet<_>>()
        };
        let first = keys(include_str!("../ui/lang/en.json"));
        for (code, json) in FILES {
            let these = keys(json);
            let missing: Vec<_> = first.difference(&these).collect();
            let extra: Vec<_> = these.difference(&first).collect();
            assert!(missing.is_empty() && extra.is_empty(), "{code}: missing {missing:?}, extra {extra:?}");
        }
    }

    #[test]
    fn the_tray_menu_is_translated() {
        // Each dictionary must have them (some are the same word: "Pause" in French and German).
        for (code, json) in FILES {
            let d: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
            for word in ["Open Quiet Type", "Pause", "Resume", "Sounds", "Quit Quiet Type"] {
                assert!(d.get(word).and_then(|v| v.as_str()).is_some_and(|v| !v.trim().is_empty()), "{code}: {word} has no translation");
            }
        }
        set_current("ur");
        assert_ne!(t("Quit Quiet Type"), "Quit Quiet Type", "t() reads the chosen language");
        set_current("en");
        assert_eq!(t("Quit Quiet Type"), "Quit Quiet Type");
        assert_eq!(t("Open Quiet Type"), "Open Quiet Type");
    }
}
