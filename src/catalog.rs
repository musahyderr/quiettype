//! Block 8a: the model catalog. Every speech model mello can offer, with exactly where each
//! file comes from (pinned to one version) and its sha256 fingerprint.
//!
//! Sources are the original makers only: official whisper.cpp files, and NVIDIA's Parakeet as
//! exported by the sherpa-onnx project. Never Handy's copies.

/// One file of a model.
#[derive(Debug)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
}

/// How heavy a model is to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Small Whisper models: fine on any laptop.
    Light,
    /// Parakeet and Whisper turbo (compressed): need a reasonably modern laptop.
    Medium,
    /// Whisper turbo in high precision: needs a strong laptop.
    Heavy,
}

impl Weight {
    pub fn suits(self, power: crate::hardware::Power) -> bool {
        use crate::hardware::Power;
        match power {
            Power::Low => self == Weight::Light,
            Power::Medium => self != Weight::Heavy,
            Power::High => true,
        }
    }
}

/// One model mello can download.
#[derive(Debug)]
pub struct ModelInfo {
    /// Our name for it; also the folder it's saved in under `models\`.
    pub id: &'static str,
    /// Which engine runs it: "whisper" or "parakeet".
    pub family: &'static str,
    /// Every language it can transcribe (ISO codes, e.g. "en", "hi"). One download serves them all.
    pub languages: &'static [&'static str],
    pub display_name: &'static str,
    /// One line for the user: why pick this one.
    pub blurb: &'static str,
    pub licence: &'static str,
    /// Who made it, shown in the app (licences such as CC BY 4.0 require this).
    pub credit: &'static str,
    pub source_url: &'static str,
    /// How much laptop it needs (see `hardware::Power`).
    pub weight: Weight,
    /// The languages for which this is the model to pick (recommended first in the list).
    pub recommended_for: &'static [&'static str],
    pub files: &'static [ModelFile],
}

impl ModelInfo {
    /// Can this model transcribe `lang`?
    pub fn serves(&self, lang: &str) -> bool {
        self.languages.contains(&lang)
    }

    /// Is this the model to recommend for `lang`?
    pub fn recommended_in(&self, lang: &str) -> bool {
        self.recommended_for.contains(&lang)
    }

    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size_bytes).sum()
    }
}

/// Parakeet v2's files, all pinned to one commit of the sherpa-onnx export.
macro_rules! parakeet_v2 {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8/resolve/84b478d541cdbf0c296a7ab5f1e20a6f8f998114/",
            $file
        )
    };
}

/// The 24 non-English languages NVIDIA's Parakeet v3 covers (English stays on v2, which is
/// better at English).
pub const PARAKEET_V3_LANGS: &[&str] = &[
    "bg", "hr", "cs", "da", "nl", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt", "pl",
    "pt", "ro", "sk", "sl", "es", "sv", "ru", "uk",
];

/// Languages served only by multilingual Whisper.
pub const WHISPER_ONLY_LANGS: &[&str] = &["hi", "ur", "ar", "zh", "ja", "ko", "tr", "id", "vi", "fa", "th", "bn"];

/// Every language multilingual Whisper is offered for (the two lists above).
const WHISPER_LANGS: &[&str] = &[
    "bg", "hr", "cs", "da", "nl", "et", "fi", "fr", "de", "el", "hu", "it", "lv", "lt", "mt", "pl",
    "pt", "ro", "sk", "sl", "es", "sv", "ru", "uk", "hi", "ur", "ar", "zh", "ja", "ko", "tr", "id",
    "vi", "fa", "th", "bn",
];

/// Parakeet v3's files, all pinned to one commit of the sherpa-onnx export.
macro_rules! parakeet_v3 {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/ed5d745623472f97cfc2e6c2916ee248798fc5a8/",
            $file
        )
    };
}

/// Official whisper.cpp files, pinned to one commit.
macro_rules! whisper_cpp {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/",
            $file
        )
    };
}

const WHISPER_CREDIT: &str = "Whisper by OpenAI; GGML file from the whisper.cpp project.";

/// Every model, in the order they're offered.
pub static CATALOG: &[ModelInfo] = &[
    ModelInfo {
        id: "parakeet-tdt-0.6b-v2-en",
        family: "parakeet",
        languages: &["en"],
        display_name: "Parakeet (English)",
        blurb: "Fastest and most accurate for English. Keeps numbers and repeated words.",
        licence: "CC BY 4.0",
        credit: "Parakeet TDT 0.6B v2 by NVIDIA; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2",
        weight: Weight::Medium,
        recommended_for: &["en"],
        files: &[
            ModelFile {
                name: "encoder.int8.onnx",
                url: parakeet_v2!("encoder.int8.onnx"),
                size_bytes: 652_282_309,
                sha256: "92a10bd9c23936ea0566c29f963bc57c2a5df4261b6a8921c39abea66557ca8b",
            },
            ModelFile {
                name: "decoder.int8.onnx",
                url: parakeet_v2!("decoder.int8.onnx"),
                size_bytes: 7_257_753,
                sha256: "4d097bae3bac5c96018d5293ba39f1b657296102b142affda40378f38b020f41",
            },
            ModelFile {
                name: "joiner.int8.onnx",
                url: parakeet_v2!("joiner.int8.onnx"),
                size_bytes: 1_739_080,
                sha256: "77a29f3e5ac7d37074e0af465391b80f314015d5b97f0f90c6c7767f1d56f428",
            },
            ModelFile {
                name: "tokens.txt",
                url: parakeet_v2!("tokens.txt"),
                size_bytes: 9_384,
                sha256: "ec182b70dd42113aff6c5372c75cac58c952443eb22322f57bbd7f53977d497d",
            },
        ],
    },
    ModelInfo {
        id: "whisper-small-en",
        family: "whisper",
        languages: &["en"],
        display_name: "Whisper small (English)",
        blurb: "Good all-rounder if Parakeet struggles with your voice.",
        licence: "MIT",
        credit: "Whisper by OpenAI; GGML file from the whisper.cpp project.",
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[ModelFile {
            name: "ggml-small.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.en.bin",
            size_bytes: 487_614_201,
            sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        }],
    },
    ModelInfo {
        id: "whisper-base-en",
        family: "whisper",
        languages: &["en"],
        display_name: "Whisper base (English)",
        blurb: "Small and quick download, for older or slower laptops.",
        licence: "MIT",
        credit: "Whisper by OpenAI; GGML file from the whisper.cpp project.",
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[ModelFile {
            name: "ggml-base.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en.bin",
            size_bytes: 147_964_211,
            sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        }],
    },
    ModelInfo {
        id: "parakeet-tdt-0.6b-v3",
        family: "parakeet",
        languages: PARAKEET_V3_LANGS,
        display_name: "Parakeet v3 (24 European languages)",
        blurb: "Fast and accurate. One download covers all 24 of its languages.",
        licence: "CC BY 4.0",
        credit: "Parakeet TDT 0.6B v3 by NVIDIA; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3",
        weight: Weight::Medium,
        recommended_for: PARAKEET_V3_LANGS,
        files: &[
            ModelFile {
                name: "encoder.int8.onnx",
                url: parakeet_v3!("encoder.int8.onnx"),
                size_bytes: 652_282_294,
                sha256: "1afbe69c1ffdabee94755f42e4daf1d93549131a3da11356bda84fcef0f2c479",
            },
            ModelFile {
                name: "decoder.int8.onnx",
                url: parakeet_v3!("decoder.int8.onnx"),
                size_bytes: 11_845_274,
                sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
            },
            ModelFile {
                name: "joiner.int8.onnx",
                url: parakeet_v3!("joiner.int8.onnx"),
                size_bytes: 6_355_277,
                sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
            },
            ModelFile {
                name: "tokens.txt",
                url: parakeet_v3!("tokens.txt"),
                size_bytes: 93_939,
                sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
            },
        ],
    },
    ModelInfo {
        id: "whisper-large-v3-turbo-q5",
        family: "whisper",
        languages: WHISPER_LANGS,
        display_name: "Whisper large-v3 turbo",
        blurb: "OpenAI's multilingual Whisper, compressed. Accurate; slower than Parakeet.",
        licence: "MIT",
        credit: WHISPER_CREDIT,
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Medium,
        recommended_for: &[],
        files: &[ModelFile {
            name: "ggml-large-v3-turbo-q5_0.bin",
            url: whisper_cpp!("ggml-large-v3-turbo-q5_0.bin"),
            size_bytes: 574_041_195,
            sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        }],
    },
    ModelInfo {
        id: "whisper-large-v3-turbo-q8",
        family: "whisper",
        languages: WHISPER_ONLY_LANGS,
        display_name: "Whisper large-v3 turbo (high precision)",
        blurb: "The same Whisper, less compressed: a little more accurate, bigger and slower.",
        licence: "MIT",
        credit: WHISPER_CREDIT,
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Heavy,
        recommended_for: WHISPER_ONLY_LANGS,
        files: &[ModelFile {
            name: "ggml-large-v3-turbo-q8_0.bin",
            url: whisper_cpp!("ggml-large-v3-turbo-q8_0.bin"),
            size_bytes: 874_188_075,
            sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
        }],
    },
    ModelInfo {
        id: "whisper-small-q5",
        family: "whisper",
        languages: WHISPER_LANGS,
        display_name: "Whisper small",
        blurb: "Small and quick download, for older or slower laptops.",
        licence: "MIT",
        credit: WHISPER_CREDIT,
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[ModelFile {
            name: "ggml-small-q5_1.bin",
            url: whisper_cpp!("ggml-small-q5_1.bin"),
            size_bytes: 190_085_487,
            sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        }],
    },
];

/// The models offered for one language, recommended first.
pub fn for_language(lang: &str) -> Vec<&'static ModelInfo> {
    let failed = |m: &ModelInfo| FAILED_CHECK.contains(&(lang, m.id));
    let mut list: Vec<_> = CATALOG.iter().filter(|m| m.serves(lang) && !failed(m)).collect();
    // Stable sort: the recommended model first, the rest keep catalog order.
    list.sort_by_key(|m| !m.recommended_in(lang));
    list
}

/// (language, model) pairs that failed the real-speech check (`examples/language_check.rs`,
/// results in `docs/languages.md`). They are never offered for that language.
pub const FAILED_CHECK: &[(&str, &str)] = &[
    ("hi", "whisper-small-q5"), // 65% word errors
    ("ur", "whisper-small-q5"), // 35% word errors
];

/// The model to recommend for `lang` on a laptop of this `power`: the catalog's pick if the
/// laptop can run it well, otherwise the best lighter model for that language. If none is light
/// enough, the lightest one (slow beats wrong).
pub fn recommended_for(lang: &str, power: crate::hardware::Power) -> &'static ModelInfo {
    let options = for_language(lang);
    options
        .iter()
        .find(|m| m.weight.suits(power))
        .or_else(|| options.iter().min_by_key(|m| m.weight))
        .copied()
        .expect("every language in LANGUAGES has at least one model")
}

/// A model by its id.
pub fn find(id: &str) -> Option<&'static ModelInfo> {
    CATALOG.iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(lang: &str) -> Vec<&'static str> {
        for_language(lang).iter().map(|m| m.id).collect()
    }

    #[test]
    fn every_language_has_one_to_three_models_one_recommended() {
        for lang in std::iter::once(&"en").chain(PARAKEET_V3_LANGS).chain(WHISPER_ONLY_LANGS) {
            let models = for_language(lang);
            assert!((1..=3).contains(&models.len()), "{lang}: {} models", models.len());
            let rec = models.iter().filter(|m| m.recommended_in(lang)).count();
            assert_eq!(rec, 1, "{lang}: exactly one recommended");
            assert!(models[0].recommended_in(lang), "{lang}: recommended comes first");
        }
    }

    #[test]
    fn english_only_models_serve_only_english() {
        for m in CATALOG.iter().filter(|m| m.id.ends_with("-en")) {
            assert_eq!(m.languages, &["en"], "{}", m.id);
        }
        assert!(!ids("hi").iter().any(|id| id.ends_with("-en")));
    }

    #[test]
    fn english_unchanged() {
        assert_eq!(ids("en"), ["parakeet-tdt-0.6b-v2-en", "whisper-small-en", "whisper-base-en"]);
    }

    #[test]
    fn hindi_offers_turbo_first() {
        assert_eq!(ids("hi"), ["whisper-large-v3-turbo-q8", "whisper-large-v3-turbo-q5"]);
    }

    /// Whisper small failed the real-speech check for Hindi and Urdu (65% and 35% word errors).
    #[test]
    fn models_that_failed_the_check_are_not_offered() {
        for lang in ["hi", "ur"] {
            assert!(!ids(lang).contains(&"whisper-small-q5"), "{lang}");
        }
        assert!(ids("de").contains(&"whisper-small-q5"), "only the failed pairs are removed");
    }

    #[test]
    fn german_offers_parakeet_v3_first() {
        assert_eq!(ids("de"), ["parakeet-tdt-0.6b-v3", "whisper-large-v3-turbo-q5", "whisper-small-q5"]);
    }

    #[test]
    fn low_power_laptop_gets_a_light_model() {
        use crate::hardware::Power;
        // No light model passed for Hindi: the lightest one that did is offered instead.
        assert_eq!(recommended_for("hi", Power::Low).id, "whisper-large-v3-turbo-q5");
        assert_eq!(recommended_for("de", Power::Low).id, "whisper-small-q5");
        assert_eq!(recommended_for("en", Power::Low).weight, Weight::Light);
    }

    #[test]
    fn strong_laptop_gets_the_catalog_choice() {
        use crate::hardware::Power;
        for lang in ["en", "hi", "ur", "de", "ja"] {
            assert_eq!(recommended_for(lang, Power::High).id, for_language(lang)[0].id, "{lang}");
        }
        for lang in ["en", "de"] {
            assert_eq!(recommended_for(lang, Power::Medium).id, for_language(lang)[0].id, "{lang}");
        }
        // turbo q8 is Heavy: a medium laptop gets q5 for the Whisper-only languages.
        assert_eq!(recommended_for("hi", Power::Medium).id, "whisper-large-v3-turbo-q5");
    }

    #[test]
    fn unknown_language_shows_nothing() {
        assert!(for_language("xx").is_empty());
    }

    #[test]
    fn catalog_has_no_handy_sources_and_every_file_is_pinned() {
        for m in CATALOG {
            for f in m.files {
                let url = f.url.to_lowercase();
                assert!(!url.contains("handy") && !url.contains("musahyderr"), "{}", f.url);
                assert!(f.url.contains("/resolve/") && !f.url.contains("/resolve/main/"), "{}", f.url);
                assert!(f.url.ends_with(f.name), "{} should end with {}", f.url, f.name);
                assert_eq!(f.sha256.len(), 64, "{}", f.name);
                assert!(f.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", f.name);
                assert!(f.size_bytes > 0);
            }
            assert!(!m.credit.is_empty() && !m.licence.is_empty());
            assert!(!m.languages.is_empty(), "{}", m.id);
        }
    }

    #[test]
    fn find_by_id() {
        assert_eq!(find("whisper-base-en").unwrap().family, "whisper");
        assert!(find("nope").is_none());
    }

    #[test]
    fn total_size_adds_up_files() {
        let p = find("parakeet-tdt-0.6b-v3").unwrap();
        assert_eq!(p.total_bytes(), p.files.iter().map(|f| f.size_bytes).sum::<u64>());
    }
}
