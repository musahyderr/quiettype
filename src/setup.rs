//! First run: which language you'll speak, and which model to use for it.
//! Afterwards both are remembered in the `settings` table, so it only asks once.

use std::io::{BufRead, Write};

use serde_json::json;

use crate::catalog::{self, ModelInfo};
use crate::db::repo::{self, Connection};
use crate::download;

/// Turns what you typed into a list position. Empty (just Enter) means the first, recommended one.
pub fn parse_choice(input: &str, count: usize) -> Option<usize> {
    let t = input.trim();
    if t.is_empty() {
        return Some(0);
    }
    let n: usize = t.parse().ok()?;
    (1..=count).contains(&n).then(|| n - 1)
}

/// The models to offer for a language: only ones this version can actually run.
pub fn offered(lang: &str) -> Vec<&'static ModelInfo> {
    catalog::offered_for(lang).into_iter().filter(|m| crate::stt::can_run(m.family)).collect()
}

/// Every voice that can be chosen for `lang` on this laptop: the ones offered, then any that is
/// no longer offered, or not online yet, but whose files are here. The window's list and its
/// "Use" button both go by this, so a voice that is shown can always be used.
pub fn choosable(lang: &str) -> Vec<&'static ModelInfo> {
    choosable_with(lang, is_downloaded)
}

fn choosable_with(lang: &str, is_here: impl Fn(&ModelInfo) -> bool) -> Vec<&'static ModelInfo> {
    let mut voices = offered(lang);
    voices.extend(catalog::for_language(lang).into_iter().filter(|m| {
        catalog::only_if_here(lang, m.id) && crate::stt::can_run(m.family) && is_here(m)
    }));
    voices
}

/// The voices to choose from for `lang`, with the one that suits this laptop's power first.
pub fn options_for_laptop(lang: &str, power: crate::hardware::Power) -> Vec<&'static ModelInfo> {
    let mut options = choosable(lang);
    let best = catalog::recommended_for(lang, power);
    if let Some(i) = best.and_then(|b| options.iter().position(|m| m.id == b.id)) {
        let m = options.remove(i);
        options.insert(0, m);
    }
    options
}

/// True if every file is already in place at the right size (a quick look; the full
/// fingerprint check still runs before the model is used).
fn looks_downloaded(info: &ModelInfo) -> bool {
    let dir = crate::paths::models_dir().join(info.id);
    info.files.iter().all(|f| std::fs::metadata(dir.join(f.name)).map(|m| m.len() == f.size_bytes).unwrap_or(false))
}

fn ask(question: &str) -> anyhow::Result<String> {
    print!("{question} ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line)
}

fn size_text(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round())
}

/// Downloads (or re-checks) a model's files, showing progress.
/// Files already present with the right fingerprint are kept; only missing or damaged ones are fetched.
pub fn fetch(info: &ModelInfo, conn: &Connection) -> anyhow::Result<()> {
    if looks_downloaded(info) {
        println!("Checking the {} files already on this laptop...", info.display_name);
    } else {
        println!("Downloading {} ({}) from {}", info.display_name, size_text(info.total_bytes()), info.source_url);
    }
    let mut last_shown = u64::MAX;
    download::download(info, &crate::paths::models_dir(), conn, &mut |done, total| {
        let pct = done * 100 / total.max(1);
        if pct != last_shown && (pct % 5 == 0) {
            print!("\r  {pct:>3}%  ({} of {})", size_text(done), size_text(total));
            let _ = std::io::stdout().flush();
            last_shown = pct;
        }
    })?;
    println!("\n  Done. Fingerprint checked.\n  Credit: {}", info.credit);
    Ok(())
}

/// The settings key remembering which device suits a model on this laptop.
pub fn device_key(model_id: &str) -> String {
    format!("device:{model_id}")
}

/// A real spoken sentence (8.8 s, from FLEURS, CC BY 4.0: see `assets/CREDITS.md`), for timing.
/// Real speech matters: a synthetic tone makes Whisper invent long text, and the timing then
/// says more about that than about the device.
pub fn timing_clip() -> Vec<f32> {
    const PCM: &[u8] = include_bytes!("../assets/timing-speech.pcm");
    PCM.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

/// Milliseconds for one transcription, after one warm-up run (the graphics card prepares its
/// programs on first use, which would make it look slower than it is).
fn time_it(engine: &mut dyn crate::stt::Transcriber, clip: &[f32]) -> anyhow::Result<u128> {
    engine.transcribe(clip)?;
    let t = std::time::Instant::now();
    engine.transcribe(clip)?;
    Ok(t.elapsed().as_millis())
}

/// Loads the model on whichever is faster on this laptop: graphics card or processor.
/// The first time, both are timed and the answer is saved (per model); afterwards it's just
/// loaded. `MELLO_DEVICE=cpu|gpu` overrides. Parakeet and builds without `gpu` use the CPU.
pub fn load_fastest(
    info: &'static ModelInfo,
    dir: &std::path::Path,
    language: &str,
    conn: &Connection,
) -> anyhow::Result<(Box<dyn crate::stt::Transcriber>, crate::stt::Device)> {
    crate::stt::verify_files(info, dir, &mut |_, _| {})?;
    load_fastest_timed(info, dir, language, conn, &timing_clip())
}

/// `load_fastest` for files the caller has just checked with `stt::verify_files`.
pub fn load_fastest_checked(
    info: &'static ModelInfo,
    dir: &std::path::Path,
    language: &str,
    conn: &Connection,
) -> anyhow::Result<(Box<dyn crate::stt::Transcriber>, crate::stt::Device)> {
    load_fastest_timed(info, dir, language, conn, &timing_clip())
}

/// `load_fastest`, timing with a given 16 kHz clip. The files must already be checked:
/// they are read once, not once per try (CPU, then graphics card).
pub fn load_fastest_timed(
    info: &'static ModelInfo,
    dir: &std::path::Path,
    language: &str,
    conn: &Connection,
    clip: &[f32],
) -> anyhow::Result<(Box<dyn crate::stt::Transcriber>, crate::stt::Device)> {
    use crate::stt::{Device, can_use_gpu, device_override, faster, load_checked_on as load_engine_on};
    if let Some(device) = device_override() {
        return Ok((load_engine_on(info, dir, language, device)?, device));
    }
    if !can_use_gpu(info) {
        return Ok((load_engine_on(info, dir, language, Device::Cpu)?, Device::Cpu));
    }
    let key = device_key(info.id);
    if let Some(device) = repo::get_setting(conn, &key)?.and_then(|v| v.as_str().and_then(Device::parse)) {
        return or_processor(device, |d| load_engine_on(info, dir, language, d));
    }

    println!("Checking once whether the graphics card is faster than the processor for this model...");
    let cpu_ms = {
        let mut cpu = load_engine_on(info, dir, language, Device::Cpu)?;
        time_it(cpu.as_mut(), clip)?
    }; // the CPU copy is freed here, before the graphics-card copy loads
    let gpu = load_engine_on(info, dir, language, Device::Gpu).and_then(|mut e| {
        let ms = time_it(e.as_mut(), clip)?;
        Ok((e, ms))
    });
    let (engine, device) = match gpu {
        Ok((engine, gpu_ms)) => {
            let device = faster(gpu_ms, cpu_ms);
            println!("  graphics card {gpu_ms} ms, processor {cpu_ms} ms: using the {}.", if device == Device::Gpu { "graphics card" } else { "processor" });
            if device == Device::Gpu {
                (engine, device)
            } else {
                drop(engine);
                (load_engine_on(info, dir, language, Device::Cpu)?, device)
            }
        }
        Err(e) => {
            println!("  The graphics card couldn't run it ({e:#}); using the processor.");
            (load_engine_on(info, dir, language, Device::Cpu)?, Device::Cpu)
        }
    };
    repo::set_setting(conn, &key, &json!(device.as_str()))?;
    Ok((engine, device))
}

/// Checks a model's files, fetches them again if one is missing or damaged, then loads it.
/// Good files that won't load (too little memory, say) are never fetched again: that would
/// cost you the whole download and fail the same way.
pub fn load_with_repair<T>(
    mut check: impl FnMut() -> anyhow::Result<()>,
    load: impl FnOnce() -> anyhow::Result<T>,
    repair: impl FnOnce() -> anyhow::Result<()>,
) -> anyhow::Result<T> {
    if let Err(first) = check() {
        println!("The model's files are missing or damaged ({first:#}). Fetching them again...");
        repair().map_err(|e| e.context(format!("Couldn't repair the model ({first:#})")))?;
        check()?;
    }
    load()
}

/// Loads on the device saved for this laptop. A graphics card that worked last time can be gone
/// (unplugged, a new driver, its memory full): then the processor does it, this time.
fn or_processor<T>(
    device: crate::stt::Device,
    mut load: impl FnMut(crate::stt::Device) -> anyhow::Result<T>,
) -> anyhow::Result<(T, crate::stt::Device)> {
    use crate::stt::Device;
    match load(device) {
        Ok(engine) => Ok((engine, device)),
        Err(e) if device == Device::Gpu => {
            println!("  The graphics card couldn't run it this time ({e:#}); using the processor.");
            Ok((load(Device::Cpu)?, Device::Cpu))
        }
        Err(e) => Err(e),
    }
}

/// The saved model, but only if it's installed and can transcribe `lang`. After switching
/// language, the old model may not speak the new one, so it must not be reused.
pub fn saved_model_if_it_serves(lang: &str, saved_id: Option<&str>, installed_ids: &[String]) -> Option<&'static ModelInfo> {
    let id = saved_id?;
    if !installed_ids.iter().any(|i| i == id) {
        return None;
    }
    catalog::find(id).filter(|m| m.serves(lang))
}

/// The saved language, but only while it is still offered (a model for it passed the check).
/// Otherwise mello asks again rather than starting with nothing to run.
pub fn saved_language_if_offered(saved: Option<&str>) -> Option<String> {
    saved.filter(|code| !offered(code).is_empty()).map(String::from)
}

/// Asks for a language from the tested list and returns its code.
fn ask_language() -> anyhow::Result<String> {
    let list = crate::languages::offered();
    println!("
Which language will you speak?");
    for (i, l) in list.iter().enumerate() {
        if l.native == l.english {
            println!("  {:>2}. {}", i + 1, l.english);
        } else {
            println!("  {:>2}. {} ({})", i + 1, l.english, l.native);
        }
    }
    let pick = loop {
        if let Some(i) = parse_choice(&ask("Choose a number [1]:")?, list.len()) {
            break i;
        }
        println!("Please type one of the numbers above.");
    };
    Ok(list[pick].code.to_string())
}

/// The saved language and model, if both are still usable; never asks. None means the
/// welcome in the window should ask.
pub fn saved(conn: &Connection) -> anyhow::Result<Option<(String, &'static ModelInfo)>> {
    let saved_lang = repo::get_setting(conn, "language")?.and_then(|v| v.as_str().map(String::from));
    let Some(language) = saved_language_if_offered(saved_lang.as_deref()) else { return Ok(None) };
    let saved = repo::get_setting(conn, "model_id")?.and_then(|v| v.as_str().map(String::from));
    let installed: Vec<String> = repo::installed_models(conn, &language)?.into_iter().map(|m| m.id).collect();
    Ok(saved_model_if_it_serves(&language, saved.as_deref(), &installed).map(|info| (language, info)))
}

/// Is every file of this model on this laptop (a quick look by size)?
pub fn is_downloaded(info: &ModelInfo) -> bool {
    looks_downloaded(info)
}

/// Megabytes, rounded, for showing a download's size.
pub fn megabytes(bytes: u64) -> String {
    size_text(bytes)
}

/// Returns the language and model to use, asking (and downloading) only when needed.
pub fn choose(conn: &Connection) -> anyhow::Result<(String, &'static ModelInfo)> {
    // 1. Language: the saved one, if it's still offered; otherwise ask.
    let saved_lang = repo::get_setting(conn, "language")?.and_then(|v| v.as_str().map(String::from));
    let language = match saved_language_if_offered(saved_lang.as_deref()) {
        Some(lang) => lang,
        None => {
            let code = ask_language()?;
            repo::set_setting(conn, "language", &json!(code))?;
            code
        }
    };

    // 2. Model: the saved one if it's installed and speaks this language; otherwise ask.
    let saved = repo::get_setting(conn, "model_id")?.and_then(|v| v.as_str().map(String::from));
    let installed: Vec<String> = repo::installed_models(conn, &language)?.into_iter().map(|m| m.id).collect();
    if let Some(info) = saved_model_if_it_serves(&language, saved.as_deref(), &installed) {
        return Ok((language, info));
    }

    let laptop = crate::hardware::detect();
    let options = options_for_laptop(&language, laptop.power());
    anyhow::ensure!(!options.is_empty(), "No models are available for language {language}");
    println!("\nThis laptop: {}.", laptop.describe());
    if !options[0].weight.suits(laptop.power()) {
        println!("Note: every model for this language is heavy for this laptop, so expect a wait after you speak.");
    }
    println!("Choose a speech model (downloaded once, then mello works offline):");
    for (i, m) in options.iter().enumerate() {
        let tag = if i == 0 { "  (recommended for this laptop)" } else { "" };
        let size = if looks_downloaded(m) { "already downloaded".to_string() } else { size_text(m.total_bytes()) };
        println!("  {}. {}, {size}{tag}\n     {}", i + 1, m.display_name, m.blurb);
    }
    let pick = loop {
        if let Some(i) = parse_choice(&ask("Choose a number [1]:")?, options.len()) {
            break i;
        }
        println!("Please type one of the numbers above.");
    };
    let info = options[pick];

    fetch(info, conn)?;
    repo::set_setting(conn, "model_id", &json!(info.id))?;
    Ok((language, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_models_mello_can_run_are_offered() {
        let offered = offered("en");
        assert!(!offered.is_empty());
        assert!(offered.iter().all(|m| crate::stt::can_run(m.family)), "never offer a download that can't be used");
    }

    #[test]
    fn english_offers_cohere_first_but_only_with_its_engine() {
        let offered = offered("en");
        let cohere = offered.iter().filter(|m| m.family == "cohere").count();
        assert_eq!(cohere, if crate::llama::program().is_some() { 1 } else { 0 });
        assert_eq!(offered.len() - cohere, 2);
        assert_eq!(offered[0].id, if cohere > 0 { "cohere-transcribe-2.0-nano-q8" } else { "parakeet-tdt-0.6b-v2-en" });
    }

    /// A damaged voice used to stop every start: now it is fetched once and loads.
    #[test]
    fn a_damaged_model_is_fetched_once_then_loads() {
        let (mut checks, mut repairs) = (0, 0);
        let got = load_with_repair(
            || { checks += 1; if checks == 1 { anyhow::bail!("damaged") } else { Ok(()) } },
            || Ok("engine"),
            || { repairs += 1; Ok(()) },
        )
        .unwrap();
        assert_eq!((got, checks, repairs), ("engine", 2, 1));
    }

    #[test]
    fn good_files_that_will_not_load_are_not_downloaded_again() {
        let mut repairs = 0;
        let got = load_with_repair::<()>(|| Ok(()), || anyhow::bail!("bad allocation"), || { repairs += 1; Ok(()) });
        assert!(got.unwrap_err().to_string().contains("bad allocation"));
        assert_eq!(load_with_repair(|| Ok(()), || Ok(7), || { repairs += 1; Ok(()) }).unwrap(), 7);
        assert_eq!(repairs, 0);
    }

    #[test]
    fn failed_repair_says_what_happened() {
        let err = load_with_repair::<()>(|| anyhow::bail!("file missing"), || Ok(()), || anyhow::bail!("no internet")).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("file missing") && msg.contains("no internet"), "{msg}");
    }

    #[test]
    fn a_graphics_card_that_is_gone_hands_over_to_the_processor() {
        use crate::stt::Device;
        let gone = |d| if d == Device::Gpu { anyhow::bail!("no card") } else { Ok(5) };
        assert!(matches!(or_processor(Device::Gpu, gone), Ok((5, Device::Cpu))));
        assert!(matches!(or_processor(Device::Gpu, |_| Ok(6)), Ok((6, Device::Gpu))));
        let mut tries = 0;
        assert!(or_processor::<()>(Device::Cpu, |_| { tries += 1; anyhow::bail!("no") }).is_err());
        assert_eq!(tries, 1);
    }

    /// Review focus: switching to German must not keep using the English-only model.
    #[test]
    fn saved_model_for_other_language_is_not_reused() {
        let installed = vec!["parakeet-tdt-0.6b-v2-en".to_string()];
        assert!(saved_model_if_it_serves("de", Some("parakeet-tdt-0.6b-v2-en"), &installed).is_none());
        let got = saved_model_if_it_serves("en", Some("parakeet-tdt-0.6b-v2-en"), &installed).unwrap();
        assert_eq!(got.id, "parakeet-tdt-0.6b-v2-en");
        assert!(saved_model_if_it_serves("en", Some("whisper-base-en"), &installed).is_none(), "not installed");
        assert!(saved_model_if_it_serves("en", None, &installed).is_none());
    }

    #[test]
    fn a_voice_that_isnt_offered_can_be_used_only_where_its_files_are() {
        let ids = |lang, here| choosable_with(lang, |_| here).iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids("hi", true), ["omnilingual-1b", "tinyasr-hindi", "hindi-indicconformer", "hinglish-swift"]);
        assert_eq!(ids("hi", false), ["omnilingual-1b"]);
        // One that was retired can still be gone back to.
        assert!(ids("en", true).contains(&"whisper-small-en"));
        assert!(!ids("en", false).contains(&"whisper-small-en"));
    }

    /// The steps behind the "Use" button: allowed, noted as installed, remembered, loaded.
    #[test]
    #[ignore = "needs both Hindi voices; set MELLO_DATA_DIR to a test folder that has them"]
    fn the_hindi_voices_can_be_used_and_are_remembered() {
        let conn = crate::db::open(&crate::paths::data_dir().join("use-test.db")).unwrap();
        for id in catalog::NOT_ONLINE_YET {
            let info = choosable("hi").into_iter().find(|m| m.id == *id).expect("can be chosen");
            download::record_model(&conn, info).unwrap();
            repo::set_setting(&conn, "language", &json!("hi")).unwrap();
            repo::set_setting(&conn, "model_id", &json!(id)).unwrap();
            let dir = crate::paths::models_dir().join(id);
            crate::stt::verify_files(info, &dir, &mut |_, _| {}).unwrap();
            let (engine, _) = load_fastest_checked(info, &dir, "hi", &conn).unwrap();
            assert_eq!(engine.model_id(), *id);
            assert_eq!(saved(&conn).unwrap().unwrap().1.id, *id, "still chosen after a restart");
        }
    }

    #[test]
    fn the_laptop_pick_is_listed_first() {
        use crate::hardware::Power;
        let low = options_for_laptop("ar", Power::Low);
        assert_eq!(low[0].id, "omnilingual-300m");
        assert_eq!(low.len(), 2, "the other model is still offered");
        assert_eq!(options_for_laptop("ar", Power::High)[0].id, "whisper-large-v3-turbo-q8");
    }

    /// Review finding: a saved language that is no longer offered crashed mello at start-up.
    #[test]
    fn saved_language_is_kept_only_while_offered() {
        assert_eq!(saved_language_if_offered(Some("de")).as_deref(), Some("de"));
        assert_eq!(saved_language_if_offered(Some("lv")), None, "Latvian failed the check: ask again");
        assert_eq!(saved_language_if_offered(Some("xx")), None);
        assert_eq!(saved_language_if_offered(None), None);
    }

    #[test]
    fn device_choice_is_remembered_per_model() {
        assert_eq!(device_key("whisper-large-v3-turbo-q8"), "device:whisper-large-v3-turbo-q8");
        assert_ne!(device_key("a"), device_key("b"));
    }

    #[test]
    fn timing_clip_is_real_speech_of_several_seconds() {
        let clip = timing_clip();
        assert_eq!(clip.len(), 140_160, "8.76 s at 16 kHz");
        assert!(clip.iter().any(|s| s.abs() > 0.2), "loud enough not to be trimmed as silence");
    }

    #[test]
    fn enter_alone_picks_the_recommended_first_option() {
        assert_eq!(parse_choice("\r\n", 3), Some(0));
    }

    #[test]
    fn numbers_are_one_based_and_checked() {
        assert_eq!(parse_choice("2\n", 3), Some(1));
        assert_eq!(parse_choice("3", 3), Some(2));
        assert_eq!(parse_choice("0", 3), None);
        assert_eq!(parse_choice("4", 3), None);
        assert_eq!(parse_choice("two", 3), None);
    }

    #[test]
    fn saved_installed_model_is_used_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("mello.db")).unwrap();
        let info = catalog::find("whisper-base-en").unwrap();
        repo::set_setting(&conn, "language", &json!("en")).unwrap();
        repo::set_setting(&conn, "model_id", &json!(info.id)).unwrap();
        repo::upsert_model(
            &conn,
            &repo::ModelRow {
                id: info.id.into(), family: info.family.into(),
                display_name: info.display_name.into(), licence: info.licence.into(),
                source_url: info.source_url.into(), languages: vec!["en".into()],
            },
            &[],
        )
        .unwrap();
        // If this tried to ask a question, the test would hang on stdin; it must return at once.
        let (lang, chosen) = choose(&conn).unwrap();
        assert_eq!(lang, "en");
        assert_eq!(chosen.id, "whisper-base-en");
    }
}

#[cfg(test)]
mod every_language {
    use crate::hardware::Power;

    /// Every offered language must have voices on every kind of laptop, exactly one
    /// recommended, and a line saying what each voice is.
    #[test]
    fn every_offered_language_has_voices_a_pick_and_a_line_on_every_laptop() {
        for lang in crate::languages::offered() {
            for power in [Power::Low, Power::Medium, Power::High] {
                let voices = super::options_for_laptop(lang.code, power);
                assert!(!voices.is_empty(), "{} has no voice on a {power:?} laptop", lang.code);
                let best = crate::catalog::recommended_for(lang.code, power).expect("a pick");
                assert_eq!(voices[0].id, best.id, "{} {power:?}: the pick comes first", lang.code);
                for v in &voices {
                    assert!(v.blurb.len() > 20, "{}: {} has no line", lang.code, v.id);
                }
            }
        }
    }

    #[test]
    #[ignore = "prints what each language offers; run with --nocapture"]
    fn print_every_language() {
        for lang in crate::languages::offered() {
            for power in [Power::Low, Power::High] {
                let voices: Vec<_> = super::options_for_laptop(lang.code, power).iter().map(|m| m.id).collect();
                println!("{:4} {:7} {}", lang.code, format!("{power:?}"), voices.join(", "));
            }
        }
        for m in crate::catalog::CATALOG {
            println!("{}: {}", m.id, m.blurb);
        }
    }
}
