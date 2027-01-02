//! Block 4: speech to text. Every engine (Whisper now, Parakeet later) fits the same
//! `Transcriber` shape, so the rest of mello never needs to know which one is running.

pub mod parakeet;
pub mod dolphin;
pub mod hindi;
pub mod omnilingual;
pub mod cohere;
pub mod sense_voice;
pub mod tiny;
pub mod traditional;
#[cfg(all(windows, feature = "gpu"))]
pub mod vulkan;
pub mod whisper;

/// Anything that can turn 16 kHz mono audio into text.
/// Stands in until you've chosen a voice in the welcome: says so instead of typing.
pub struct NoVoice;

impl Transcriber for NoVoice {
    fn transcribe(&mut self, _audio_16k: &[f32]) -> anyhow::Result<String> {
        anyhow::bail!("choose a voice in Quiet Type's window first")
    }
    fn model_id(&self) -> &str {
        "none"
    }
}

/// Stands in when the saved voice couldn't be loaded, and says why each time it's used.
pub struct VoiceUnavailable(pub String);

impl Transcriber for VoiceUnavailable {
    fn transcribe(&mut self, _audio_16k: &[f32]) -> anyhow::Result<String> {
        anyhow::bail!("{}", self.0)
    }
    fn model_id(&self) -> &str {
        "none"
    }
}

/// Stands in while the saved voice is checked and loaded in the background at start-up.
pub struct VoiceLoading;

impl Transcriber for VoiceLoading {
    fn transcribe(&mut self, _audio_16k: &[f32]) -> anyhow::Result<String> {
        anyhow::bail!("your voice is still getting ready; try again in a few seconds")
    }
    fn model_id(&self) -> &str {
        "none"
    }
}

pub trait Transcriber: Send {
    /// `audio_16k`: mono samples at 16 000 per second (what `audio::prep::prepare` gives).
    fn transcribe(&mut self, audio_16k: &[f32]) -> anyhow::Result<String>;
    /// Which model is loaded, e.g. "whisper-base-en". Saved with each transcript.
    fn model_id(&self) -> &str;
    /// Your word list (block 13): names and terms to lean towards in the next clips.
    /// Engines that can't use hints simply ignore it.
    fn use_words(&mut self, _words: &[String]) {}
    /// Does it hear a few seconds of speech better together with what was said before them?
    fn hears_better_together(&self) -> bool {
        false
    }
}

use std::path::Path;

use crate::catalog::ModelInfo;

/// How many CPU threads an engine uses. `MELLO_THREADS` overrides it (for measuring).
pub fn thread_count() -> i32 {
    let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chosen = std::env::var("MELLO_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(threads_for(logical));
    chosen.clamp(1, 16) as i32
}

/// Most PCs run two threads on each real core, so `logical` is usually twice the real cores.
/// Using one thread per real core keeps the model nearly as fast, and leaves room for the
/// pill's animation and the rest of Windows. Small PCs (4 or fewer) keep one free instead.
pub fn threads_for(logical: usize) -> usize {
    if logical <= 4 { logical.saturating_sub(1).max(1) } else { (logical / 2).min(8) }
}

/// Where a model runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// The graphics card, through Vulkan (only in builds with the `gpu` feature).
    Gpu,
    /// The processor. Always available, and the path every language was tested on.
    Cpu,
}

impl Device {
    pub fn as_str(self) -> &'static str {
        match self {
            Device::Gpu => "gpu",
            Device::Cpu => "cpu",
        }
    }

    pub fn parse(text: &str) -> Option<Device> {
        match text.trim().to_ascii_lowercase().as_str() {
            "gpu" => Some(Device::Gpu),
            "cpu" => Some(Device::Cpu),
            _ => None,
        }
    }
}

/// The faster of the two timings. The graphics card must be at least 10% faster to win:
/// a near-tie goes to the CPU, the path every language was tested on.
pub fn faster(gpu_ms: u128, cpu_ms: u128) -> Device {
    if gpu_ms * 10 <= cpu_ms * 9 { Device::Gpu } else { Device::Cpu }
}

/// `MELLO_DEVICE=cpu` or `=gpu` forces a device (for testing and for anyone whose card misbehaves).
pub fn parse_override(value: Option<&str>) -> Option<Device> {
    value.and_then(Device::parse)
}

/// The forced device from the environment, if any.
pub fn device_override() -> Option<Device> {
    parse_override(std::env::var("MELLO_DEVICE").ok().as_deref())
}

/// Can this model run on the graphics card here? Needs the `gpu` build and Vulkan on this PC
/// (and not `MELLO_DEVICE=cpu`). Whisper only; Parakeet stays on the CPU. Cohere's helper
/// program brings its own Vulkan, so it may always try: `setup::load_fastest` times it, and
/// falls back to the processor if there is no usable card.
pub fn can_use_gpu(info: &ModelInfo) -> bool {
    match info.family {
        "whisper" => vulkan_ready(),
        "cohere" => device_override() != Some(Device::Cpu),
        _ => false,
    }
}

/// Is Vulkan usable here? Always false in builds without the `gpu` feature.
fn vulkan_ready() -> bool {
    #[cfg(all(windows, feature = "gpu"))]
    return vulkan::ready();
    #[cfg(not(all(windows, feature = "gpu")))]
    return false;
}

/// Whether this version of mello has an engine for a model family. Cohere needs a helper
/// program that not every copy of Quiet Type comes with.
pub fn can_run(family: &str) -> bool {
    match family {
        "cohere" => crate::llama::program().is_some(),
        _ => matches!(family, "whisper" | "parakeet" | "sense_voice" | "dolphin" | "omnilingual" | "hindi" | "tinyasr"),
    }
}

/// Loads the right engine for a catalog model from `dir` (its folder under `models\`).
/// Every file's fingerprint is checked first: a damaged or changed file is never loaded.
/// Loads on the graphics card when this build and model allow it (unless `MELLO_DEVICE` says
/// otherwise). If no usable card is found, whisper.cpp quietly uses the CPU.
pub fn load_engine(info: &ModelInfo, dir: &Path, language: &str) -> anyhow::Result<Box<dyn Transcriber>> {
    let device = device_override().unwrap_or(if can_use_gpu(info) { Device::Gpu } else { Device::Cpu });
    load_engine_on(info, dir, language, device)
}

/// Loads a model on a chosen device (`Gpu` is ignored where `can_use_gpu` is false).
pub fn load_engine_on(info: &ModelInfo, dir: &Path, language: &str, device: Device) -> anyhow::Result<Box<dyn Transcriber>> {
    // Checked first: an English-only model given Hindi would quietly type English instead.
    anyhow::ensure!(
        info.serves(language),
        "{} can't transcribe the language '{language}'. Pick another model with --choose-model.",
        info.display_name
    );
    verify_files(info, dir, &mut |_, _| {})?;
    load_checked_on(info, dir, language, device)
}

/// Checks every file of a model against its fingerprint, reporting bytes checked of the total.
pub fn verify_files(info: &ModelInfo, dir: &Path, progress: &mut dyn FnMut(u64, u64)) -> anyhow::Result<()> {
    let total = info.total_bytes();
    let mut before = 0u64;
    for f in info.files {
        crate::download::verify_counting(&dir.join(f.name), f.sha256, &mut |n| progress(before + n, total))?;
        before += f.size_bytes;
    }
    Ok(())
}

/// Loads a model whose files `verify_files` checked moments ago (by the same caller).
pub fn load_checked_on(info: &ModelInfo, dir: &Path, language: &str, device: Device) -> anyhow::Result<Box<dyn Transcriber>> {
    let gpu = device == Device::Gpu && can_use_gpu(info);
    // Checked first: an English-only model given Hindi would quietly type English instead.
    anyhow::ensure!(
        info.serves(language),
        "{} can't transcribe the language '{language}'. Pick another model with --choose-model.",
        info.display_name
    );
    match info.family {
        "whisper" => {
            let file = info.files[0].name;
            Ok(Box::new(whisper::WhisperEngine::load(info.id, &dir.join(file), language, gpu)?))
        }
        "parakeet" => Ok(Box::new(parakeet::ParakeetEngine::load(info.id, dir)?)),
        "omnilingual" => Ok(Box::new(omnilingual::OmnilingualEngine::load(info.id, dir)?)),
        "hindi" => Ok(Box::new(hindi::HindiEngine::load(info.id, dir)?)),
        "tinyasr" => Ok(Box::new(tiny::TinyEngine::load(info.id, &dir.join(info.files[0].name), language)?)),
        "dolphin" => Ok(Box::new(dolphin::DolphinEngine::load(info.id, dir)?)),
        "cohere" => {
            let [text, speech] = info.files else { anyhow::bail!("{} should have two files", info.display_name) };
            let device = if gpu { Device::Gpu } else { Device::Cpu };
            Ok(Box::new(cohere::CohereEngine::load(info.id, &dir.join(text.name), &dir.join(speech.name), language, device)?))
        }
        "sense_voice" => Ok(Box::new(sense_voice::SenseVoiceEngine::load(info.id, dir, language)?)),
        other => anyhow::bail!("Quiet Type can't run {other} models yet"),
    }
}

#[cfg(test)]
mod thread_tests {
    use super::threads_for;

    #[test]
    fn one_thread_per_real_core_leaves_room() {
        assert_eq!(threads_for(12), 6);
        assert_eq!(threads_for(8), 4);
        assert_eq!(threads_for(32), 8);
        assert_eq!(threads_for(4), 3);
        assert_eq!(threads_for(1), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_that_failed_to_load_says_why_every_time() {
        let mut v = VoiceUnavailable("Couldn't load Parakeet: file damaged.".into());
        for _ in 0..2 {
            let e = v.transcribe(&[0.0; 160]).unwrap_err().to_string();
            assert!(e.contains("Couldn't load Parakeet"), "{e}");
        }
        assert!(VoiceLoading.transcribe(&[0.0; 160]).unwrap_err().to_string().contains("still getting ready"));
    }

    #[test]
    fn both_families_can_run() {
        assert!(can_run("whisper") && can_run("parakeet") && can_run("sense_voice"));
        assert!(!can_run("something-else"));
    }

    #[test]
    #[ignore = "needs whisper-base-en and parakeet-tdt-0.6b-v2-en downloaded"]
    fn load_engine_picks_by_family() {
        for id in ["whisper-base-en", "parakeet-tdt-0.6b-v2-en"] {
            let info = crate::catalog::find(id).unwrap();
            let engine = load_engine(info, &crate::paths::models_dir().join(id), "en").unwrap();
            assert_eq!(engine.model_id(), id);
        }
    }

    #[test]
    fn graphics_card_must_win_clearly() {
        assert_eq!(faster(500, 1000), Device::Gpu);
        assert_eq!(faster(900, 1000), Device::Gpu, "10% faster is enough");
        assert_eq!(faster(950, 1000), Device::Cpu, "5% isn't: the CPU path is the tested one");
        assert_eq!(faster(2000, 1000), Device::Cpu);
    }

    #[test]
    fn device_override_reads_cpu_or_gpu() {
        assert_eq!(parse_override(Some("cpu")), Some(Device::Cpu));
        assert_eq!(parse_override(Some(" GPU ")), Some(Device::Gpu));
        assert_eq!(parse_override(Some("fast")), None);
        assert_eq!(parse_override(None), None);
    }

    #[test]
    fn device_names_round_trip() {
        for d in [Device::Cpu, Device::Gpu] {
            assert_eq!(Device::parse(d.as_str()), Some(d));
        }
    }

    #[test]
    fn parakeet_and_plain_builds_use_the_cpu() {
        let parakeet = crate::catalog::find("parakeet-tdt-0.6b-v2-en").unwrap();
        assert!(!can_use_gpu(parakeet));
        let whisper = crate::catalog::find("whisper-large-v3-turbo-q8").unwrap();
        assert_eq!(can_use_gpu(whisper), vulkan_ready());
        if !cfg!(feature = "gpu") {
            assert!(!can_use_gpu(whisper));
        }
    }

    #[test]
    fn english_model_refuses_other_language() {
        let dir = tempfile::tempdir().unwrap(); // empty: the language check comes before any file
        let info = crate::catalog::find("whisper-base-en").unwrap();
        let err = load_engine(info, dir.path(), "hi").err().unwrap();
        assert!(err.to_string().contains("hi"), "{err}");
    }

    #[test]
    fn damaged_model_is_refused_before_loading() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        std::fs::write(dir.path().join(info.files[0].name), b"not a model").unwrap();
        let err = load_engine(info, dir.path(), "en").err().unwrap();
        assert!(err.to_string().contains("fingerprint"), "{err}");
    }

    #[test]
    fn missing_model_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let info = crate::catalog::find("whisper-base-en").unwrap();
        let err = load_engine(info, dir.path(), "en").err().unwrap();
        assert!(err.to_string().contains("missing"), "{err}");
    }
}
