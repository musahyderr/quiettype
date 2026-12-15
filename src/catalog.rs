//! Block 8a: the model catalog. Every speech model mello can offer, with exactly where each
//! file comes from (pinned to one version) and its sha256 fingerprint.
//!
//! Sources are the original makers only: official whisper.cpp files, and NVIDIA's Parakeet,
//! Alibaba's SenseVoice, DataoceanAI's Dolphin and Meta's Omnilingual ASR as exported by the sherpa-onnx project. Never Handy's copies.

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
    /// Which engine runs it: "whisper", "parakeet", "sense_voice", "dolphin" or "omnilingual".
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

/// Languages SenseVoice is recommended for: it passed, and writes in about half a second
/// where Whisper turbo takes many.
const SENSE_VOICE_FIRST: &[&str] = &["zh", "yue", "ja"];

/// Languages Dolphin is recommended for. Thai: 15.9% in 0.7 s a clip, against Whisper
/// turbo's 12.1% in 12.7 s; a little less accurate, but quick enough to dictate with.
/// Vietnamese: the only model that passed.
const DOLPHIN_FIRST: &[&str] = &["th", "vi"];

/// Languages Omnilingual ASR is recommended for: the only model that passed them.
const OMNILINGUAL_FIRST: &[&str] = &["tr", "fa"];

/// Whisper turbo is recommended for the rest of the Whisper-only languages.
const TURBO_FIRST: &[&str] = &["ur", "ar", "ko", "id", "bn"];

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

macro_rules! sense_voice {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07/",
            $file
        )
    };
}

macro_rules! dolphin {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-dolphin-small-ctc-multi-lang-int8-2025-04-02/resolve/c8b6689509acfcd744c04e5e169164f9ac4cae32/",
            $file
        )
    };
}

/// Languages Dolphin is checked for (it knows 40; these are the ones mello has tested).
const DOLPHIN_LANGS: &[&str] = &["hi", "ur", "bn", "ta", "te", "mr", "gu", "pa", "ko", "th", "vi", "fa"];

macro_rules! omnilingual {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-int8-2025-11-12/resolve/6abf1ece20cd2308bdb7d13cd78ec1c44fa4c094/",
            $file
        )
    };
}

/// Languages the larger Omnilingual passed, and is recommended for: Hindi (23.1% words wrong,
/// against Whisper turbo's 28.6%), and Telugu and Gujarati, which nothing else passed.
/// It failed Urdu, Bengali, Tamil, Marathi and Korean, and Punjabi (29.4%) at the 25% bar.
const OMNILINGUAL_1B_LANGS: &[&str] = &["hi", "te", "gu"];

macro_rules! omnilingual_1b {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-1B-ctc-int8-2025-11-12/resolve/17db76eab583b0b868ffb0df104ab879145087e5/",
            $file
        )
    };
}

/// Languages Omnilingual ASR is checked for (it knows 1,600; these are the ones tested).
const OMNILINGUAL_LANGS: &[&str] = &["hi", "ur", "bn", "ta", "te", "mr", "gu", "pa", "ko", "fa", "tr", "ar"];

// Cohere Transcribe 2.0 nano (Apache 2.0, 955 MB; ar, de, el, en, es, fr, it, ja, ko, nl, pl,
// pt, vi, zh) has an engine (stt::cohere) but no catalog entry yet: sherpa-onnx added support
// for this export on 2026-12-12, after 2.0.4, so 2.0.4 fails every clip ("invalid dimensions
// for input: in_n_layer_self_k_cache"). Add it back and test Korean and Arabic once a newer
// release is pinned. Files from huggingface.co/csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8
// at revision e8087fbfca7657daa7b26e19b91f4c4ce4f366ac: cohere-encoder.int8.onnx 754,558,826 bytes
// 7625f9d0…; cohere-decoder.int8.onnx 199,935,724 bytes 2cf352c3…; tokens.txt 207,432 bytes
// 21ab6cd6….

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
        display_name: "Parakeet v3 (European languages)",
        blurb: "Fast and accurate. One download covers all 16 European languages it offers.",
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
        id: "sense-voice-small",
        family: "sense_voice",
        languages: &["zh", "yue", "ja", "ko"],
        display_name: "SenseVoice",
        blurb: "Fast for Chinese, Cantonese and Japanese: about a second, where Whisper takes many.",
        licence: "FunASR Model License 1.1",
        credit: "SenseVoice Small by Alibaba (FunAudioLLM); ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://github.com/FunAudioLLM/SenseVoice",
        weight: Weight::Light,
        recommended_for: SENSE_VOICE_FIRST,
        files: &[
            ModelFile {
                name: "model.int8.onnx",
                url: sense_voice!("model.int8.onnx"),
                size_bytes: 239_233_841,
                sha256: "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
            },
            ModelFile {
                name: "tokens.txt",
                url: sense_voice!("tokens.txt"),
                size_bytes: 315_894,
                sha256: "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc",
            },
        ],
    },
    ModelInfo {
        id: "dolphin-small",
        family: "dolphin",
        languages: DOLPHIN_LANGS,
        display_name: "Dolphin",
        blurb: "Fast for Asian languages: about a second, where Whisper takes many.",
        licence: "Apache 2.0",
        credit: "Dolphin small by DataoceanAI and Tsinghua University; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://github.com/DataoceanAI/Dolphin",
        weight: Weight::Light,
        recommended_for: DOLPHIN_FIRST,
        files: &[
            ModelFile {
                name: "model.int8.onnx",
                url: dolphin!("model.int8.onnx"),
                size_bytes: 249_658_954,
                sha256: "c1afcb9265de0ebd853eb8f570b371f399a6f9b2b9af9a3cb17c2e509171e697",
            },
            ModelFile {
                name: "tokens.txt",
                url: dolphin!("tokens.txt"),
                size_bytes: 504_662,
                sha256: "c3788261a51df1899ea4b210b552cd42139204de72c0ad60f6cebb199078872e",
            },
        ],
    },
    ModelInfo {
        id: "omnilingual-300m",
        family: "omnilingual",
        languages: OMNILINGUAL_LANGS,
        display_name: "Omnilingual",
        blurb: "Meta's model for over 1,600 languages: a couple of seconds. Writes no punctuation or capitals.",
        licence: "Apache 2.0",
        credit: "Omnilingual ASR 300M by Meta; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://github.com/facebookresearch/omnilingual-asr",
        weight: Weight::Light,
        recommended_for: OMNILINGUAL_FIRST,
        files: &[
            ModelFile {
                name: "model.int8.onnx",
                url: omnilingual!("model.int8.onnx"),
                size_bytes: 365_352_120,
                sha256: "e7c4e54ee4c4c47829cc6667d5d00ed8ea7bef1dcfeef0fce766f77752a2726c",
            },
            ModelFile {
                name: "tokens.txt",
                url: omnilingual!("tokens.txt"),
                size_bytes: 86_423,
                sha256: "a7a044c52cb29cbe8b0dc1953e92cefd4ca16b0ed968177b6beab21f9a7d0b31",
            },
        ],
    },
    ModelInfo {
        id: "omnilingual-1b",
        family: "omnilingual",
        languages: OMNILINGUAL_1B_LANGS,
        display_name: "Omnilingual (large)",
        blurb: "Meta's larger model for over 1,600 languages. Writes no punctuation or capitals.",
        licence: "Apache 2.0",
        credit: "Omnilingual ASR 1B by Meta; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://github.com/facebookresearch/omnilingual-asr",
        weight: Weight::Medium,
        recommended_for: OMNILINGUAL_1B_LANGS,
        files: &[
            ModelFile {
                name: "model.int8.onnx",
                url: omnilingual_1b!("model.int8.onnx"),
                size_bytes: 1_031_628_252,
                sha256: "f7b74c964039162423b83e3fa950ce24810c9a635d9ff8468b5f4d142b7c1e8c",
            },
            ModelFile {
                name: "tokens.txt",
                url: omnilingual_1b!("tokens.txt"),
                size_bytes: 86_423,
                sha256: "a7a044c52cb29cbe8b0dc1953e92cefd4ca16b0ed968177b6beab21f9a7d0b31",
            },
        ],
    },
    ModelInfo {
        id: "whisper-large-v3-turbo-q5",
        family: "whisper",
        languages: WHISPER_LANGS,
        display_name: "Whisper large-v3 turbo",
        blurb: "OpenAI's Whisper, compressed to save space. Careful, but takes several seconds a sentence.",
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
        blurb: "OpenAI's Whisper at high precision: the most careful, but the biggest and slowest.",
        licence: "MIT",
        credit: WHISPER_CREDIT,
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        weight: Weight::Heavy,
        recommended_for: TURBO_FIRST,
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
    let mut list: Vec<_> = CATALOG.iter().filter(|m| m.serves(lang)).collect();
    // Stable sort: the recommended model first, the rest keep catalog order.
    list.sort_by_key(|m| !m.recommended_in(lang));
    list
}

/// (language, model) pairs that PASSED the real-speech check (`examples/language_check.rs`):
/// at most 25% of words wrong (20% of characters for Chinese, Cantonese, Japanese and Thai),
/// on 10 FLEURS clips. The bar was 30%; at 25% Romanian, Vietnamese, Persian and Punjabi went,
/// and so did Whisper turbo for Hindi (28.6%), which the larger Omnilingual beats (23.1%).
/// The number is the share of words (characters, for those four) the voice got wrong.
/// Only these are offered. A pair that failed, or was never checked, stays hidden (fail closed).
/// Full results, including the failures: `docs/languages.md`.
pub const PASSED_CHECK: &[(&str, &str, f32)] = &[
    ("en", "parakeet-tdt-0.6b-v2-en", 2.8),       // 2.8% word errors
    ("en", "whisper-small-en", 4.8),              // 4.8%
    ("en", "whisper-base-en", 6.9),               // 6.9%
    ("bg", "parakeet-tdt-0.6b-v3", 12.5),         // 12.5%
    ("hr", "parakeet-tdt-0.6b-v3", 18.4),         // 18.4%
    ("cs", "parakeet-tdt-0.6b-v3", 20.3),         // 20.3%
    ("nl", "parakeet-tdt-0.6b-v3", 13.8),         // 13.8%
    ("et", "parakeet-tdt-0.6b-v3", 22.0),         // 22.0%
    ("fi", "parakeet-tdt-0.6b-v3", 17.6),         // 17.6%
    ("fr", "parakeet-tdt-0.6b-v3", 10.1),         // 10.1%
    ("de", "parakeet-tdt-0.6b-v3", 9.8),          // 9.8%
    ("it", "parakeet-tdt-0.6b-v3", 3.8),          // 3.8%
    ("pl", "parakeet-tdt-0.6b-v3", 10.2),         // 10.2%
    ("pt", "parakeet-tdt-0.6b-v3", 7.4),          // 7.4%
    ("sk", "parakeet-tdt-0.6b-v3", 16.8),         // 16.8%
    ("es", "parakeet-tdt-0.6b-v3", 4.5),          // 4.5%
    ("ru", "parakeet-tdt-0.6b-v3", 6.7),          // 6.7%
    ("uk", "parakeet-tdt-0.6b-v3", 8.5),          // 8.5%
    ("ur", "whisper-large-v3-turbo-q8", 22.6),    // 22.6%
    ("ar", "whisper-large-v3-turbo-q8", 19.7),    // 19.7%
    ("ko", "whisper-large-v3-turbo-q8", 18.8),    // 18.8%
    ("id", "whisper-large-v3-turbo-q8", 20.3),    // 20.3%
    ("th", "whisper-large-v3-turbo-q8", 12.1),    // 12.1% character errors
    ("zh", "sense-voice-small", 6.4),             // 6.4% character errors, 0.5 s a clip
    ("yue", "sense-voice-small", 3.4),            // 3.4% character errors (written in Traditional)
    ("ja", "sense-voice-small", 10.5),            // 10.5% character errors
    ("th", "dolphin-small", 15.9),                // 15.9% character errors, 0.7 s a clip
    ("tr", "omnilingual-300m", 23.1),             // 23.1%, 2.2 s a clip
    ("hi", "omnilingual-1b", 23.1),               // 23.1%, about 10 s a clip with other tests running
    ("te", "omnilingual-1b", 24.3),               // 24.3%
    ("gu", "omnilingual-1b", 22.7),               // 22.7%
    ("ar", "omnilingual-300m", 24.6),             // 24.6%, 2.5 s (Whisper turbo: 19.7%, far slower)
    ("ur", "whisper-large-v3-turbo-q5", 23.7),    // 23.7%
    ("da", "whisper-large-v3-turbo-q5", 24.5),    // 24.5%
    ("el", "whisper-large-v3-turbo-q5", 14.9),    // 14.9%
    ("hu", "whisper-large-v3-turbo-q5", 23.2),    // 23.2%
    ("sl", "whisper-large-v3-turbo-q5", 22.9),    // 22.9%
];

/// The models offered for `lang`: those that passed the check, recommended first.
/// Empty means the language isn't offered.
pub fn offered_for(lang: &str) -> Vec<&'static ModelInfo> {
    for_language(lang).into_iter().filter(|m| tested_error(lang, m.id).is_some()).collect()
}

/// The share of words (or characters) this voice got wrong for `lang` in the check, in %.
pub fn tested_error(lang: &str, id: &str) -> Option<f32> {
    PASSED_CHECK.iter().find(|(l, m, _)| *l == lang && *m == id).map(|(_, _, err)| *err)
}

/// Languages written without spaces between words, so the check counts characters.
pub const COUNTED_IN_CHARACTERS: &[&str] = &["zh", "yue", "ja", "th"];

/// One line for the user: how well this voice did for `lang` in the check, e.g.
/// "77% of words right in our test".
pub fn accuracy_line(lang: &str, id: &str) -> Option<String> {
    let err = tested_error(lang, id)?;
    let unit = if COUNTED_IN_CHARACTERS.contains(&lang) { "characters" } else { "words" };
    Some(format!("{:.0}% of {unit} right in our test", 100.0 - err))
}

/// The model to recommend for `lang` on a laptop of this `power`: the catalog's pick if the
/// laptop can run it well, otherwise the best lighter model for that language. If none is light
/// enough, the lightest one (slow beats wrong).
/// `None` if no model has passed the check for `lang` (the language isn't offered).
pub fn recommended_for(lang: &str, power: crate::hardware::Power) -> Option<&'static ModelInfo> {
    let options = offered_for(lang);
    options
        .iter()
        .find(|m| m.weight.suits(power))
        .or_else(|| options.iter().min_by_key(|m| m.weight))
        .copied()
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

    fn offered_ids(lang: &str) -> Vec<&'static str> {
        offered_for(lang).iter().map(|m| m.id).collect()
    }

    #[test]
    fn every_language_has_one_to_six_models_one_recommended() {
        for lang in std::iter::once(&"en").chain(PARAKEET_V3_LANGS).chain(WHISPER_ONLY_LANGS).chain(&["yue"]) {
            let models = for_language(lang);
            assert!((1..=6).contains(&models.len()), "{lang}: {} models", models.len());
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
    fn sense_voice_first_for_chinese_cantonese_japanese_even_on_a_low_laptop() {
        use crate::hardware::Power;
        for lang in ["zh", "yue", "ja"] {
            assert_eq!(recommended_for(lang, Power::Low).unwrap().id, "sense-voice-small", "{lang}");
            assert_eq!(recommended_for(lang, Power::High).unwrap().id, "sense-voice-small", "{lang}");
        }
        assert_eq!(recommended_for("ko", Power::High).unwrap().id, "whisper-large-v3-turbo-q8", "Korean failed SenseVoice");
        assert_eq!(recommended_for("th", Power::Low).unwrap().id, "dolphin-small");
        assert!(recommended_for("vi", Power::Low).is_none(), "Vietnamese is under the 25% bar");
        assert!(offered_for("hi").iter().all(|m| m.id != "dolphin-small"), "Dolphin failed Hindi");
        assert_eq!(recommended_for("tr", Power::High).unwrap().id, "omnilingual-300m");
        // Arabic: Whisper turbo where the laptop can run it, Omnilingual (light) where it can't.
        assert_eq!(recommended_for("ar", Power::High).unwrap().id, "whisper-large-v3-turbo-q8");
        assert_eq!(recommended_for("ar", Power::Low).unwrap().id, "omnilingual-300m");
    }

    #[test]
    fn english_unchanged() {
        assert_eq!(ids("en"), ["parakeet-tdt-0.6b-v2-en", "whisper-small-en", "whisper-base-en"]);
    }

    #[test]
    fn hindi_offers_omnilingual_large_first() {
        assert_eq!(offered_ids("hi"), ["omnilingual-1b"], "Whisper turbo got 28.6%, over the 25% bar");
        assert_eq!(offered_ids("ur"), ["whisper-large-v3-turbo-q8", "whisper-large-v3-turbo-q5"], "it failed Urdu");
        assert!(ids("hi").contains(&"whisper-small-q5"), "the catalog still knows it; it just failed");
    }

    /// Whisper small failed the real-speech check for Hindi and Urdu (65% and 35% word errors).
    #[test]
    fn only_models_that_passed_the_check_are_offered() {
        for code in crate::languages::LANGUAGES.iter().map(|l| l.code) {
            for m in offered_for(code) {
                assert!(tested_error(code, m.id).is_some(), "{code} {}", m.id);
            }
        }
        // Whisper small failed Hindi and Urdu and was never checked elsewhere: offered nowhere.
        assert!(!offered_ids("hi").contains(&"whisper-small-q5"));
        assert!(!offered_ids("de").contains(&"whisper-small-q5"), "untested is hidden too");
    }

    #[test]
    fn every_passed_pair_is_a_real_model_for_that_language() {
        for (lang, id, err) in PASSED_CHECK {
            assert!(find(id).is_some_and(|m| m.serves(lang)), "{lang} {id}");
            let bar = if COUNTED_IN_CHARACTERS.contains(lang) { 20.0 } else { 25.0 };
            assert!((0.0..=bar).contains(err), "{lang} {id}: {err}% is over the {bar}% bar");
        }
    }

    #[test]
    fn accuracy_is_said_in_plain_words() {
        assert_eq!(accuracy_line("en", "parakeet-tdt-0.6b-v2-en").unwrap(), "97% of words right in our test");
        assert_eq!(accuracy_line("zh", "sense-voice-small").unwrap(), "94% of characters right in our test");
        assert_eq!(accuracy_line("en", "whisper-small-q5"), None, "never checked for English");
    }

    #[test]
    fn danish_falls_back_to_whisper() {
        // Parakeet v3 failed Danish (32%); Whisper turbo passed (24.5%).
        assert_eq!(offered_ids("da"), ["whisper-large-v3-turbo-q5"]);
        assert!(offered_for("sv").is_empty(), "both failed Swedish");
    }

    #[test]
    fn german_offers_parakeet_v3_first() {
        assert_eq!(ids("de"), ["parakeet-tdt-0.6b-v3", "whisper-large-v3-turbo-q5", "whisper-small-q5"]);
        assert_eq!(offered_ids("de"), ["parakeet-tdt-0.6b-v3"]);
    }

    #[test]
    fn low_power_laptop_gets_a_light_model() {
        use crate::hardware::Power;
        // No light model passed for Urdu: the lightest one that did is offered instead.
        assert_eq!(recommended_for("ur", Power::Low).unwrap().id, "whisper-large-v3-turbo-q5");
        assert_eq!(recommended_for("hi", Power::Low).unwrap().id, "omnilingual-1b");
        assert!(recommended_for("sv", Power::High).is_none(), "a hidden language has no pick");
        assert_eq!(recommended_for("de", Power::Low).unwrap().id, "parakeet-tdt-0.6b-v3", "the only one checked");
        assert_eq!(recommended_for("en", Power::Low).unwrap().weight, Weight::Light);
    }

    #[test]
    fn strong_laptop_gets_the_catalog_choice() {
        use crate::hardware::Power;
        for lang in ["en", "hi", "ur", "de", "ar", "da"] {
            assert_eq!(recommended_for(lang, Power::High).unwrap().id, offered_for(lang)[0].id, "{lang}");
        }
        for lang in ["en", "de"] {
            assert_eq!(recommended_for(lang, Power::Medium).unwrap().id, offered_for(lang)[0].id, "{lang}");
        }
        // turbo q8 is Heavy: a medium laptop gets q5 for the Whisper-only languages.
        assert_eq!(recommended_for("ur", Power::Medium).unwrap().id, "whisper-large-v3-turbo-q5");
        assert_eq!(recommended_for("hi", Power::Medium).unwrap().id, "omnilingual-1b");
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
