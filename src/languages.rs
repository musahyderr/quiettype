//! The languages mello can offer. A language is shown only once it has passed a test on real
//! speech (see `examples/language_check.rs` and `docs/languages.md`).

/// One language mello knows about.
#[derive(Debug, PartialEq)]
pub struct Language {
    /// ISO 639-1 code, as Whisper and the catalog use it ("hi").
    pub code: &'static str,
    /// Its name in English ("Hindi").
    pub english: &'static str,
    /// Its name in itself ("हिन्दी"), so people can find their own language at a glance.
    pub native: &'static str,
    /// Passed the real-speech check with its recommended model. Only these are shown.
    pub tested: bool,
}

/// Every language the catalog has models for (37).
pub static LANGUAGES: &[Language] = &[
    Language { code: "en", english: "English", native: "English", tested: true },
    Language { code: "ar", english: "Arabic", native: "العربية", tested: false },
    Language { code: "bn", english: "Bengali", native: "বাংলা", tested: false },
    Language { code: "bg", english: "Bulgarian", native: "Български", tested: false },
    Language { code: "zh", english: "Chinese (Mandarin)", native: "中文", tested: false },
    Language { code: "hr", english: "Croatian", native: "Hrvatski", tested: false },
    Language { code: "cs", english: "Czech", native: "Čeština", tested: false },
    Language { code: "da", english: "Danish", native: "Dansk", tested: false },
    Language { code: "nl", english: "Dutch", native: "Nederlands", tested: false },
    Language { code: "et", english: "Estonian", native: "Eesti", tested: false },
    Language { code: "fi", english: "Finnish", native: "Suomi", tested: false },
    Language { code: "fr", english: "French", native: "Français", tested: false },
    Language { code: "de", english: "German", native: "Deutsch", tested: false },
    Language { code: "el", english: "Greek", native: "Ελληνικά", tested: false },
    Language { code: "hi", english: "Hindi", native: "हिन्दी", tested: false },
    Language { code: "hu", english: "Hungarian", native: "Magyar", tested: false },
    Language { code: "id", english: "Indonesian", native: "Bahasa Indonesia", tested: false },
    Language { code: "it", english: "Italian", native: "Italiano", tested: false },
    Language { code: "ja", english: "Japanese", native: "日本語", tested: false },
    Language { code: "ko", english: "Korean", native: "한국어", tested: false },
    Language { code: "lv", english: "Latvian", native: "Latviešu", tested: false },
    Language { code: "lt", english: "Lithuanian", native: "Lietuvių", tested: false },
    Language { code: "mt", english: "Maltese", native: "Malti", tested: false },
    Language { code: "fa", english: "Persian", native: "فارسی", tested: false },
    Language { code: "pl", english: "Polish", native: "Polski", tested: false },
    Language { code: "pt", english: "Portuguese", native: "Português", tested: false },
    Language { code: "ro", english: "Romanian", native: "Română", tested: false },
    Language { code: "ru", english: "Russian", native: "Русский", tested: false },
    Language { code: "sk", english: "Slovak", native: "Slovenčina", tested: false },
    Language { code: "sl", english: "Slovenian", native: "Slovenščina", tested: false },
    Language { code: "es", english: "Spanish", native: "Español", tested: false },
    Language { code: "sv", english: "Swedish", native: "Svenska", tested: false },
    Language { code: "th", english: "Thai", native: "ไทย", tested: false },
    Language { code: "tr", english: "Turkish", native: "Türkçe", tested: false },
    Language { code: "uk", english: "Ukrainian", native: "Українська", tested: false },
    Language { code: "ur", english: "Urdu", native: "اردو", tested: false },
    Language { code: "vi", english: "Vietnamese", native: "Tiếng Việt", tested: false },
];

/// A language by its code.
pub fn find(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.code == code)
}

/// English first (most people's first choice), then the rest alphabetically by English name.
fn in_menu_order(mut list: Vec<&'static Language>) -> Vec<&'static Language> {
    list.sort_by_key(|l| (l.code != "en", l.english));
    list
}

/// The languages shown in the picker: tested ones only, in menu order.
pub fn offered() -> Vec<&'static Language> {
    in_menu_order(LANGUAGES.iter().filter(|l| l.tested).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{self, CATALOG};

    #[test]
    fn every_catalog_language_is_in_the_list_and_back() {
        for m in CATALOG {
            for lang in m.languages {
                assert!(find(lang).is_some(), "{lang} (from {}) missing from LANGUAGES", m.id);
            }
        }
        for l in LANGUAGES {
            assert!(!catalog::for_language(l.code).is_empty(), "{} has no model", l.code);
        }
        assert_eq!(LANGUAGES.len(), 37);
    }

    #[test]
    fn english_is_first_then_alphabetical() {
        let all = in_menu_order(LANGUAGES.iter().collect());
        assert_eq!(all[0].code, "en");
        let names: Vec<_> = all[1..].iter().map(|l| l.english).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }

    #[test]
    fn untested_languages_are_hidden() {
        assert!(offered().iter().all(|l| l.tested));
        assert!(offered().iter().any(|l| l.code == "en"), "English is always tested");
    }

    #[test]
    fn every_language_has_a_native_name() {
        assert!(LANGUAGES.iter().all(|l| !l.native.is_empty() && !l.english.is_empty()));
        assert_eq!(find("hi").unwrap().native, "हिन्दी");
    }
}
