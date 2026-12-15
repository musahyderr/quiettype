//! The languages mello knows. A language is shown only once a model has passed a test on real
//! speech for it (see `catalog::PASSED_CHECK` and `docs/languages.md`).

/// One language mello knows about.
#[derive(Debug, PartialEq)]
pub struct Language {
    /// ISO 639-1 code, as Whisper and the catalog use it ("hi").
    pub code: &'static str,
    /// Its name in English ("Hindi").
    pub english: &'static str,
    /// Its name in itself ("हिन्दी"), so people can find their own language at a glance.
    pub native: &'static str,
}

/// Every language the catalog has models for (43).
pub static LANGUAGES: &[Language] = &[
    Language { code: "en", english: "English", native: "English" },
    Language { code: "ar", english: "Arabic", native: "العربية" },
    Language { code: "bn", english: "Bengali", native: "বাংলা" },
    Language { code: "bg", english: "Bulgarian", native: "Български" },
    Language { code: "zh", english: "Chinese (Mandarin)", native: "中文" },
    Language { code: "hr", english: "Croatian", native: "Hrvatski" },
    Language { code: "cs", english: "Czech", native: "Čeština" },
    Language { code: "da", english: "Danish", native: "Dansk" },
    Language { code: "nl", english: "Dutch", native: "Nederlands" },
    Language { code: "et", english: "Estonian", native: "Eesti" },
    Language { code: "fi", english: "Finnish", native: "Suomi" },
    Language { code: "fr", english: "French", native: "Français" },
    Language { code: "de", english: "German", native: "Deutsch" },
    Language { code: "el", english: "Greek", native: "Ελληνικά" },
    Language { code: "hi", english: "Hindi", native: "हिन्दी" },
    Language { code: "hu", english: "Hungarian", native: "Magyar" },
    Language { code: "id", english: "Indonesian", native: "Bahasa Indonesia" },
    Language { code: "it", english: "Italian", native: "Italiano" },
    Language { code: "ja", english: "Japanese", native: "日本語" },
    Language { code: "ko", english: "Korean", native: "한국어" },
    Language { code: "lv", english: "Latvian", native: "Latviešu" },
    Language { code: "lt", english: "Lithuanian", native: "Lietuvių" },
    Language { code: "mt", english: "Maltese", native: "Malti" },
    Language { code: "fa", english: "Persian", native: "فارسی" },
    Language { code: "pl", english: "Polish", native: "Polski" },
    Language { code: "pt", english: "Portuguese", native: "Português" },
    Language { code: "ro", english: "Romanian", native: "Română" },
    Language { code: "ru", english: "Russian", native: "Русский" },
    Language { code: "sk", english: "Slovak", native: "Slovenčina" },
    Language { code: "sl", english: "Slovenian", native: "Slovenščina" },
    Language { code: "es", english: "Spanish", native: "Español" },
    Language { code: "sv", english: "Swedish", native: "Svenska" },
    Language { code: "th", english: "Thai", native: "ไทย" },
    Language { code: "tr", english: "Turkish", native: "Türkçe" },
    Language { code: "uk", english: "Ukrainian", native: "Українська" },
    Language { code: "ur", english: "Urdu", native: "اردو" },
    Language { code: "vi", english: "Vietnamese", native: "Tiếng Việt" },
    Language { code: "ta", english: "Tamil", native: "தமிழ்" },
    Language { code: "te", english: "Telugu", native: "తెలుగు" },
    Language { code: "mr", english: "Marathi", native: "मराठी" },
    Language { code: "gu", english: "Gujarati", native: "ગુજરાતી" },
    Language { code: "pa", english: "Punjabi", native: "ਪੰਜਾਬੀ" },
    Language { code: "yue", english: "Cantonese", native: "粵語" },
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

/// The languages shown in the picker: those with at least one model that passed the
/// real-speech check (`catalog::PASSED_CHECK`), in menu order.
pub fn offered() -> Vec<&'static Language> {
    in_menu_order(LANGUAGES.iter().filter(|l| !crate::catalog::offered_for(l.code).is_empty()).collect())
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
        assert_eq!(LANGUAGES.len(), 43);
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
        assert!(offered().iter().all(|l| !catalog::offered_for(l.code).is_empty()));
        let codes: Vec<_> = offered().iter().map(|l| l.code).collect();
        assert_eq!(codes.len(), 32, "{codes:?}");
        for hidden in ["lv", "lt", "mt", "sv", "bn", "ta", "mr", "ro", "vi", "fa", "pa"] {
            assert!(!codes.contains(&hidden), "{hidden} failed the check");
        }
        for shown in ["en", "hi", "ur", "de", "da", "ar", "th", "zh", "yue", "ja", "tr", "te", "gu"] {
            assert!(codes.contains(&shown), "{shown} passed the check");
        }
    }

    #[test]
    fn every_language_has_a_native_name() {
        assert!(LANGUAGES.iter().all(|l| !l.native.is_empty() && !l.english.is_empty()));
        assert_eq!(find("hi").unwrap().native, "हिन्दी");
    }
}
