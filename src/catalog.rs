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

/// One model mello can download.
#[derive(Debug)]
pub struct ModelInfo {
    /// Our name for it; also the folder it's saved in under `models\`.
    pub id: &'static str,
    /// Which engine runs it: "whisper" or "parakeet".
    pub family: &'static str,
    /// The language it's offered for (ISO code, e.g. "en").
    pub language: &'static str,
    pub display_name: &'static str,
    /// One line for the user: why pick this one.
    pub blurb: &'static str,
    pub licence: &'static str,
    /// Who made it, shown in the app (licences such as CC BY 4.0 require this).
    pub credit: &'static str,
    pub source_url: &'static str,
    pub recommended: bool,
    pub files: &'static [ModelFile],
}

impl ModelInfo {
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

/// Every model, in the order they're offered.
pub static CATALOG: &[ModelInfo] = &[
    ModelInfo {
        id: "parakeet-tdt-0.6b-v2-en",
        family: "parakeet",
        language: "en",
        display_name: "Parakeet (English)",
        blurb: "Fastest and most accurate for English. Keeps numbers and repeated words.",
        licence: "CC BY 4.0",
        credit: "Parakeet TDT 0.6B v2 by NVIDIA; ONNX export by the sherpa-onnx project (k2-fsa).",
        source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2",
        recommended: true,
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
        language: "en",
        display_name: "Whisper small (English)",
        blurb: "Good all-rounder if Parakeet struggles with your voice.",
        licence: "MIT",
        credit: "Whisper by OpenAI; GGML file from the whisper.cpp project.",
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        recommended: false,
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
        language: "en",
        display_name: "Whisper base (English)",
        blurb: "Small and quick download, for older or slower laptops.",
        licence: "MIT",
        credit: "Whisper by OpenAI; GGML file from the whisper.cpp project.",
        source_url: "https://huggingface.co/ggerganov/whisper.cpp",
        recommended: false,
        files: &[ModelFile {
            name: "ggml-base.en.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en.bin",
            size_bytes: 147_964_211,
            sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        }],
    },
];

/// The models offered for one language, recommended first.
pub fn for_language(lang: &str) -> Vec<&'static ModelInfo> {
    let mut list: Vec<_> = CATALOG.iter().filter(|m| m.language == lang).collect();
    list.sort_by_key(|m| !m.recommended); // false sorts first, so recommended comes first
    list
}

/// A model by its id.
pub fn find(id: &str) -> Option<&'static ModelInfo> {
    CATALOG.iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_shows_three_recommended_first() {
        let m = for_language("en");
        assert_eq!(m.len(), 3);
        assert!(m[0].recommended);
        assert_eq!(m.iter().filter(|x| x.recommended).count(), 1, "exactly one recommended");
        assert!(m.iter().all(|x| x.language == "en"));
    }

    #[test]
    fn unknown_language_shows_nothing() {
        assert!(for_language("xx").is_empty());
    }

    #[test]
    fn catalog_has_no_handy_sources_and_every_file_is_pinned() {
        for m in for_language("en") {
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
        }
    }

    #[test]
    fn find_by_id() {
        assert_eq!(find("whisper-base-en").unwrap().family, "whisper");
        assert!(find("nope").is_none());
    }

    #[test]
    fn total_size_adds_up_files() {
        let p = find("parakeet-tdt-0.6b-v2-en").unwrap();
        assert_eq!(p.total_bytes(), p.files.iter().map(|f| f.size_bytes).sum::<u64>());
    }
}
