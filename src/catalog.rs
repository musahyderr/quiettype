//! Block 8a: the model catalog. Every speech model mello can offer, with exactly where each
//! file comes from (pinned to one version) and its sha256 fingerprint.
//!
//! Sources are the original makers only: official whisper.cpp files, and NVIDIA's Parakeet,
//! Alibaba's SenseVoice, DataoceanAI's Dolphin and Meta's Omnilingual ASR as exported by the sherpa-onnx project,
//! and Cohere Transcribe as converted by the llama.cpp project. Never Handy's copies.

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
    /// Which engine runs it: "whisper", "parakeet", "sense_voice", "dolphin",
    /// "omnilingual", "hindi", "tinyasr" or "cohere".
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
const DOLPHIN_FIRST: &[&str] = &["th"];

/// Languages Omnilingual ASR is recommended for: the only model that passed them.
const OMNILINGUAL_FIRST: &[&str] = &["tr", "fa"];

/// Whisper turbo is recommended for the rest of the Whisper-only languages.
const TURBO_FIRST: &[&str] = &["ur", "ar", "ko", "bn"];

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

/// Cohere Transcribe 2's files, made for llama.cpp by its own team, pinned to one commit each.
macro_rules! cohere {
    ($file:literal) => {
        concat!("https://huggingface.co/ggml-org/cohere-transcribe-2.0-GGUF/resolve/b26fe47af11efd31155c56ae45299a56840fcfb8/", $file)
    };
}
macro_rules! cohere_nano {
    ($file:literal) => {
        concat!("https://huggingface.co/ggml-org/cohere-transcribe-2.0-nano-GGUF/resolve/b136349f147af4160b079e667e00601eda37a4a8/", $file)
    };
}

/// Every model, in the order they're offered.
pub static CATALOG: &[ModelInfo] = &[
    ModelInfo {
        id: "parakeet-tdt-0.6b-v2-en",
        family: "parakeet",
        languages: &["en"],
        display_name: "Parakeet (English)",
        blurb: "Fast and accurate for English. Keeps numbers and repeated words.",
        licence: "CC BY 4.0",
        credit: "Parakeet TDT 0.6B v2 by NVIDIA; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2",
        weight: Weight::Medium,
        recommended_for: &[],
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
        id: "cohere-transcribe-2.0-q8",
        family: "cohere",
        languages: &["en"],
        display_name: "Cohere Transcribe 2",
        blurb: "Cohere's larger English voice. Best on a PC with a graphics card.",
        licence: "Apache 2.0",
        credit: "Cohere Transcribe 2 by Cohere Labs; GGUF files by the llama.cpp project (ggml-org).",
        source_url: "https://huggingface.co/CohereLabs/cohere-transcribe-2.0",
        weight: Weight::Heavy,
        recommended_for: &[],
        // The text part, then the speech part: `stt::load_checked_on` relies on this order.
        files: &[
            ModelFile {
                name: "cohere-transcribe-2.0-Q8_0.gguf",
                url: cohere!("cohere-transcribe-2.0-Q8_0.gguf"),
                size_bytes: 160_930_880,
                sha256: "5f116bff673ecc27741874ee67d1a21e81afac19ea6bdf0444a49d91dbf1077b",
            },
            ModelFile {
                name: "mmproj-cohere-transcribe-2.0-Q8_0.gguf",
                url: cohere!("mmproj-cohere-transcribe-2.0-Q8_0.gguf"),
                size_bytes: 2_105_130_240,
                sha256: "0e454afa0be67a1bd0b9bd9ee04ddd3edaec613a0ba709d0ef9b067000b94a7a",
            },
        ],
    },
    ModelInfo {
        id: "cohere-transcribe-2.0-nano-q8",
        family: "cohere",
        languages: &["en"],
        display_name: "Cohere Transcribe 2 Nano",
        blurb: "Our best for everyday English: quick, good with messy speech, and a small download.",
        licence: "Apache 2.0",
        credit: "Cohere Transcribe 2 Nano by Cohere Labs; GGUF files by the llama.cpp project (ggml-org).",
        source_url: "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano",
        weight: Weight::Medium,
        // Best on real, messy dictations, and the quickest on a graphics card. A copy of Quiet
        // Type without its engine recommends Parakeet instead (see `offered_for`).
        recommended_for: &["en"],
        // The text part, then the speech part: `stt::load_checked_on` relies on this order.
        files: &[
            ModelFile {
                name: "cohere-transcribe-2.0-nano-Q8_0.gguf",
                url: cohere_nano!("cohere-transcribe-2.0-nano-Q8_0.gguf"),
                size_bytes: 89_564_544,
                sha256: "f74c2d3aad7fd4d21a35d4f073c52f773174f23f08e45714310defbc5ca711b7",
            },
            ModelFile {
                name: "mmproj-cohere-transcribe-2.0-nano-Q8_0.gguf",
                url: cohere_nano!("mmproj-cohere-transcribe-2.0-nano-Q8_0.gguf"),
                size_bytes: 383_457_888,
                sha256: "8d63b09ac86cea21f190e35a3e7dabd0a1357499590fa9c7984c6e72c51ef90c",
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
        recommended_for: &["id", "vi"],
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
    // The next three are being tried out and have no address yet (see `NOT_ONLINE_YET`).
    ModelInfo {
        id: "tinyasr-hindi",
        family: "tinyasr",
        languages: &["hi"],
        display_name: "TinyASR Hindi",
        blurb: "Tiny and very fast, also for Hindi mixed with English: कल office जाना है।",
        licence: "Apache 2.0",
        credit: "TinyASR by Telegram; finds the speech with Silero VAD (MIT).",
        source_url: "https://github.com/dkaraush/tinyasr",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[
            ModelFile { name: "hi-mr-ur.tzf", url: "", size_bytes: 42_916_681, sha256: "8b936c34c4aa1857425c016e5e304db87419129d3509835fd539ade5ddd4a133" },
            ModelFile { name: "silero_vad.onnx", url: "", size_bytes: 2_204_103, sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31" },
        ],
    },
    ModelInfo {
        id: "hindi-indicconformer",
        family: "hindi",
        languages: &["hi"],
        display_name: "Hindi",
        blurb: "Small, and careful with Hindi. Writes in Hindi letters, without punctuation.",
        licence: "MIT",
        credit: "IndicConformer Hindi by AI4Bharat; ONNX export by OpenVoiceOS, with its settings added by Quiet Type.",
        source_url: "https://huggingface.co/ai4bharat/indicconformer_stt_hi_hybrid_ctc_rnnt_large",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[
            ModelFile { name: "model.int8.onnx", url: "", size_bytes: 137_677_421, sha256: "76a587c5d70d9298d8231f06592fb6604255b3eca3b9d4d5eacc90c6fef9a39c" },
            ModelFile { name: "vocab.txt", url: "", size_bytes: 2_700, sha256: "152e58dc9469feb8f74fb006245616ad7cd91b3f7a5ace72ec53f970db10c981" },
        ],
    },
    ModelInfo {
        id: HINGLISH,
        family: "whisper",
        languages: &["hi"],
        display_name: "Hinglish",
        blurb: "For Hindi mixed with English. Writes in English letters: kya haal hai?",
        licence: "Apache 2.0",
        credit: "Whisper-Hindi2Hinglish-Swift by Oriserve, from OpenAI's Whisper; changed to a GGML file by Quiet Type.",
        source_url: "https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Swift",
        weight: Weight::Light,
        recommended_for: &[],
        files: &[ModelFile { name: "ggml-hinglish-swift.bin", url: "", size_bytes: 147_951_461, sha256: "cc9458290164711e50428bdd6bc8ac2a00a5fa982fa8b9c2aabbae57a70fd971" }],
    },
];

/// Whisper taught to write Hindi in English letters. It needs its own settings (`stt::whisper`).
pub const HINGLISH: &str = "hinglish-swift";

/// Voices being tried out: their files have no address to download from yet. Shown only on a
/// computer that already has the files, and never recommended.
pub const NOT_ONLINE_YET: &[&str] = &["tinyasr-hindi", "hindi-indicconformer", HINGLISH];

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
    ("en", "cohere-transcribe-2.0-q8", 3.6),      // 3.6%, 0.4 s a clip on a graphics card
    ("en", "cohere-transcribe-2.0-nano-q8", 3.6), // 3.6%, 0.2 s a clip on a graphics card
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
    ("hi", "tinyasr-hindi", 10.4),                // its makers' own FLEURS result; by sound 5.2% on our 30 clips (IndicConformer 4.4%)
    ("hi", "hindi-indicconformer", 9.7),          // 9.7% on the same 10 clips
    // Hinglish is written in English letters, so FLEURS can't score it: 13.6% of words wrong by
    // sound, on 40 clips of Hindi mixed with English (MUCS 2021 blind test).
    ("hi", HINGLISH, 13.6),
    ("te", "omnilingual-1b", 24.3),               // 24.3%
    ("gu", "omnilingual-1b", 22.7),               // 22.7%
    ("ar", "omnilingual-300m", 24.6),             // 24.6%, 2.5 s (Whisper turbo: 19.7%, far slower)
    ("ur", "whisper-large-v3-turbo-q5", 23.4),    // 23.4%
    ("da", "whisper-large-v3-turbo-q5", 24.5),    // 24.5%
    ("el", "whisper-large-v3-turbo-q5", 14.6),    // 14.6%
    ("hu", "whisper-large-v3-turbo-q5", 23.2),    // 23.2%
    ("sl", "whisper-large-v3-turbo-q5", 22.9),    // 22.9%
    // Retested once Whisper no longer wrote a sentence twice (`stt::whisper::says_it_twice`).
    ("id", "whisper-large-v3-turbo-q5", 10.2),
    ("ko", "whisper-large-v3-turbo-q5", 19.6),
    ("sv", "whisper-large-v3-turbo-q5", 14.3),
    ("ro", "whisper-large-v3-turbo-q5", 15.0),
    ("vi", "whisper-large-v3-turbo-q5", 8.2),
    // The small download (190 MB), for a full disk or an older laptop.
    ("id", "whisper-small-q5", 16.0),
    ("es", "whisper-small-q5", 4.2),
    ("fr", "whisper-small-q5", 18.8),
    ("de", "whisper-small-q5", 7.7),
    ("it", "whisper-small-q5", 8.5),
    ("pt", "whisper-small-q5", 12.9),
    ("ru", "whisper-small-q5", 16.4),
    ("uk", "whisper-small-q5", 14.3),
    ("pl", "whisper-small-q5", 19.7),
    ("nl", "whisper-small-q5", 24.9),
    ("fi", "whisper-small-q5", 21.6),
];

/// (language, model) pairs that passed, but that another voice for the language beats: they
/// are no longer offered. Whoever has one downloaded keeps it (see `setup::options_for_laptop`).
pub const RETIRED: &[(&str, &str)] = &[
    ("en", "cohere-transcribe-2.0-q8"),  // same score as Nano, at 2.3 GB instead of 0.5
    ("id", "whisper-large-v3-turbo-q8"), // the smaller one made fewer mistakes
    ("en", "whisper-small-en"),          // more mistakes than Parakeet, and six times slower
];

/// Not offered for `lang` to someone who doesn't have it: beaten by another, or not online yet?
pub fn only_if_here(lang: &str, id: &str) -> bool {
    RETIRED.contains(&(lang, id)) || NOT_ONLINE_YET.contains(&id)
}

/// The models offered for `lang`: those that passed the check and that this copy of Quiet Type
/// can run, recommended first.
/// Empty means the language isn't offered.
pub fn offered_for(lang: &str) -> Vec<&'static ModelInfo> {
    for_language(lang).into_iter().filter(|m| tested_error(lang, m.id).is_some() && !only_if_here(lang, m.id) && crate::stt::can_run(m.family)).collect()
}

/// The smallest download offered for `lang`, when there is a choice: for a full disk.
pub fn smallest_for(lang: &str) -> Option<&'static str> {
    let voices = offered_for(lang);
    (voices.len() > 1).then(|| voices.iter().min_by_key(|m| m.total_bytes()).map(|m| m.id)).flatten()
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
            let mut models = for_language(lang);
            models.retain(|m| !NOT_ONLINE_YET.contains(&m.id));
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
        assert_eq!(recommended_for("vi", Power::Low).unwrap().id, "whisper-large-v3-turbo-q5", "Dolphin just missed the bar");
        assert!(offered_for("hi").iter().all(|m| m.id != "dolphin-small"), "Dolphin failed Hindi");
        assert_eq!(recommended_for("tr", Power::High).unwrap().id, "omnilingual-300m");
        // Arabic: Whisper turbo where the laptop can run it, Omnilingual (light) where it can't.
        assert_eq!(recommended_for("ar", Power::High).unwrap().id, "whisper-large-v3-turbo-q8");
        assert_eq!(recommended_for("ar", Power::Low).unwrap().id, "omnilingual-300m");
    }

    #[test]
    fn english_puts_cohere_nano_first_then_parakeet() {
        assert_eq!(
            ids("en"),
            ["cohere-transcribe-2.0-nano-q8", "parakeet-tdt-0.6b-v2-en", "cohere-transcribe-2.0-q8", "whisper-small-en", "whisper-base-en"]
        );
        use crate::hardware::Power;
        // Without the engine for Cohere, Parakeet is the pick, never nothing.
        let best = if crate::llama::program().is_some() { "cohere-transcribe-2.0-nano-q8" } else { "parakeet-tdt-0.6b-v2-en" };
        for power in [Power::Medium, Power::High] {
            assert_eq!(recommended_for("en", power).unwrap().id, best);
        }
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
        // Whisper small failed these.
        assert!(!offered_ids("hi").contains(&"whisper-small-q5"));
        assert!(!offered_ids("cs").contains(&"whisper-small-q5"), "35.6%, over the 25% bar");
    }

    #[test]
    fn the_smallest_voice_is_named_where_there_is_a_choice() {
        assert_eq!(smallest_for("en"), Some("whisper-base-en"));
        assert_eq!(smallest_for("ur"), Some("whisper-large-v3-turbo-q5"));
        assert_eq!(smallest_for("ar"), Some("omnilingual-300m"));
        assert_eq!(smallest_for("tr"), None, "only one voice");
    }

    #[test]
    fn a_retired_voice_is_beaten_by_one_still_offered() {
        for (lang, id) in RETIRED {
            assert!(!offered_ids(lang).contains(id), "{lang} {id}");
            let err = tested_error(lang, id).expect("it passed the check");
            let better = offered_for(lang).iter().any(|m| tested_error(lang, m.id).unwrap() <= err);
            assert!(better, "{lang}: nothing offered is as good as {id}");
        }
    }

    #[test]
    fn a_voice_that_is_not_online_is_never_offered_to_everyone() {
        for id in NOT_ONLINE_YET {
            let m = find(id).expect("in the catalog");
            for lang in m.languages {
                assert!(!offered_ids(lang).contains(id), "{lang} {id}");
                assert_ne!(smallest_for(lang), Some(*id));
            }
        }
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
        assert_eq!(offered_ids("sv"), ["whisper-large-v3-turbo-q5"], "Parakeet failed Swedish");
    }

    #[test]
    fn german_offers_parakeet_v3_first() {
        assert_eq!(ids("de"), ["parakeet-tdt-0.6b-v3", "whisper-large-v3-turbo-q5", "whisper-small-q5"]);
        assert_eq!(offered_ids("de"), ["parakeet-tdt-0.6b-v3", "whisper-small-q5"]);
    }

    #[test]
    fn low_power_laptop_gets_a_light_model() {
        use crate::hardware::Power;
        // No light model passed for Urdu: the lightest one that did is offered instead.
        assert_eq!(recommended_for("ur", Power::Low).unwrap().id, "whisper-large-v3-turbo-q5");
        assert_eq!(recommended_for("hi", Power::Low).unwrap().id, "omnilingual-1b");
        assert!(recommended_for("lv", Power::High).is_none(), "a hidden language has no pick");
        assert_eq!(recommended_for("de", Power::Low).unwrap().id, "whisper-small-q5");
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
        // turbo q8 is Heavy: a medium laptop gets q5 for Urdu.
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
                assert_eq!(f.sha256.len(), 64, "{}", f.name);
                if NOT_ONLINE_YET.contains(&m.id) {
                    assert!(f.url.is_empty(), "{}: it has an address now, so offer it", m.id);
                    continue;
                }
                let url = f.url.to_lowercase();
                assert!(!url.contains("handy") && !url.contains("musahyderr"), "{}", f.url);
                assert!(f.url.contains("/resolve/") && !f.url.contains("/resolve/main/"), "{}", f.url);
                assert!(f.url.ends_with(f.name), "{} should end with {}", f.url, f.name);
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
