//! Developer tool: does a language really work? Not part of the app.
//!
//!   cargo run --release --example language_check -- hi              (recommended model)
//!   cargo run --release --example language_check -- hi --all-models (every model for Hindi)
//!   cargo run --release --example language_check -- all            (every language)
//!   cargo run --release --example language_check -- da --model whisper-large-v3-turbo-q8
//!   cargo run --release --example language_check -- --clips D:\my-clips   (your own recordings)
//!
//! Test speech comes from Google's FLEURS set (CC BY 4.0), pinned to one version. Only the start
//! of each language's test archive is read: 5 clips, a few MB. Clips are kept in
//! %LOCALAPPDATA%\mello\debug\fleurs\<lang>\ (never in git). Models are downloaded if missing.
//!
//! Your own clips (`--clips`): a folder of `<lang>-N.wav`, each with `<lang>-N.txt` holding
//! exactly what you said (UTF-8), the same layout Quiet Type's model test used.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use mello::audio::capture::Recording;
use mello::audio::prep;
use mello::db;
use mello::stt::{Transcriber, load_engine};
use mello::{catalog, languages, paths, score, setup};

const FLEURS: &str = "https://huggingface.co/datasets/google/fleurs/resolve/70bb2e84b976b7e960aa89f1c648e09c59f894dd/data";
const CLIPS_PER_LANGUAGE: usize = 10;
const MAX_WER: f32 = 0.30;
const MAX_CER: f32 = 0.20;

/// mello's language code → FLEURS's folder name.
fn fleurs_config(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "en" => "en_us", "bg" => "bg_bg", "hr" => "hr_hr", "cs" => "cs_cz", "da" => "da_dk",
        "nl" => "nl_nl", "et" => "et_ee", "fi" => "fi_fi", "fr" => "fr_fr", "de" => "de_de",
        "el" => "el_gr", "hu" => "hu_hu", "it" => "it_it", "lv" => "lv_lv", "lt" => "lt_lt",
        "mt" => "mt_mt", "pl" => "pl_pl", "pt" => "pt_br", "ro" => "ro_ro", "sk" => "sk_sk",
        "sl" => "sl_si", "es" => "es_419", "sv" => "sv_se", "ru" => "ru_ru", "uk" => "uk_ua",
        "hi" => "hi_in", "ur" => "ur_pk", "ar" => "ar_eg", "zh" => "cmn_hans_cn", "ja" => "ja_jp",
        "ko" => "ko_kr", "tr" => "tr_tr", "id" => "id_id", "vi" => "vi_vn", "fa" => "fa_ir",
        "th" => "th_th", "bn" => "bn_in", "yue" => "yue_hant_hk",
        "ta" => "ta_in", "te" => "te_in", "mr" => "mr_in", "gu" => "gu_in", "pa" => "pa_in",
        _ => return None,
    })
}

/// Chinese, Japanese and Thai don't put spaces between words: score them by characters.
fn uses_characters(lang: &str) -> bool {
    matches!(lang, "zh" | "yue" | "ja" | "th")
}

struct Clip {
    wav: PathBuf,
    expected: String,
}

/// The first few FLEURS test clips for `lang`, downloaded once and cached.
fn fleurs_clips(lang: &str) -> anyhow::Result<Vec<Clip>> {
    let config = fleurs_config(lang).ok_or_else(|| anyhow::anyhow!("no FLEURS set for {lang}"))?;
    let dir = paths::data_dir().join("debug").join("fleurs").join(lang);
    let list = dir.join("expected.tsv");
    if !list.exists() {
        std::fs::create_dir_all(&dir)?;
        // file name → what was said (third column, the transcription with its punctuation).
        let tsv = ureq::get(&format!("{FLEURS}/{config}/test.tsv")).call()?.into_body().read_to_string()?;
        let said: HashMap<String, String> = tsv
            .lines()
            .filter_map(|l| {
                let cols: Vec<&str> = l.split('\t').collect();
                Some((cols.get(1)?.to_string(), cols.get(2)?.to_string()))
            })
            .collect();
        // Stream the archive and stop after a few clips: the rest is never downloaded.
        let body = ureq::get(&format!("{FLEURS}/{config}/audio/test.tar.gz")).call()?.into_body().into_reader();
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(body));
        let mut lines = String::new();
        let mut found = 0;
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else { continue };
            let Some(text) = said.get(&name) else { continue };
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            std::fs::write(dir.join(&name), bytes)?;
            lines.push_str(&format!("{name}\t{text}\n"));
            found += 1;
            if found == CLIPS_PER_LANGUAGE {
                break;
            }
        }
        std::fs::write(&list, lines)?;
    }
    let text = std::fs::read_to_string(&list)?;
    anyhow::ensure!(
        text.lines().count() >= CLIPS_PER_LANGUAGE,
        "cached clips in {} are fewer than {CLIPS_PER_LANGUAGE}: delete that folder to fetch again",
        dir.display()
    );
    Ok(text
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(name, said)| Clip { wav: dir.join(name), expected: said.to_string() })
        .collect())
}

/// Your own clips: `<lang>-N.wav` with `<lang>-N.txt`.
fn own_clips(folder: &Path) -> anyhow::Result<HashMap<String, Vec<Clip>>> {
    let mut by_lang: HashMap<String, Vec<Clip>> = HashMap::new();
    for entry in std::fs::read_dir(folder)? {
        let wav = entry?.path();
        if wav.extension().and_then(|e| e.to_str()) != Some("wav") {
            continue;
        }
        let stem = wav.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        let Some((lang, _)) = stem.split_once('-') else { continue };
        let Ok(expected) = std::fs::read_to_string(wav.with_extension("txt")) else {
            println!("  skipping {}: no matching .txt", wav.display());
            continue;
        };
        by_lang.entry(lang.to_string()).or_default().push(Clip { wav, expected: expected.trim().to_string() });
    }
    Ok(by_lang)
}

fn read_wav(path: &Path) -> anyhow::Result<Recording> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|v| v as f32 / max)).collect::<Result<_, _>>()?
        }
    };
    Ok(Recording { samples, sample_rate: spec.sample_rate, channels: spec.channels })
}

struct Outcome {
    error_rate: f32,
    ms_per_clip: u128,
    passed: bool,
}

fn check(engine: &mut dyn Transcriber, lang: &str, clips: &[Clip], show: bool) -> anyhow::Result<Outcome> {
    let (mut total, mut ms, mut n) = (0.0f32, 0u128, 0usize);
    for clip in clips {
        // Some FLEURS recordings are very quiet (peak 0.006); mello's silence trimmer would
        // discard them. Bring every clip to a normal level so the check tests the model.
        let mut rec = read_wav(&clip.wav)?;
        let peak = rec.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > 0.0 {
            rec.samples.iter_mut().for_each(|s| *s *= 0.5 / peak);
        }
        let Some(audio) = prep::prepare(&rec)? else {
            println!("    skipped {}: no speech found", clip.wav.display());
            continue;
        };
        let t = Instant::now();
        let heard = mello::typing::clean_text(&engine.transcribe(&audio)?);
        ms += t.elapsed().as_millis();
        let e = if uses_characters(lang) {
            score::char_error_rate(&clip.expected, &heard)
        } else {
            score::word_error_rate(&clip.expected, &heard)
        };
        if show {
            println!("    {:>4.0}%  said:  {}\n           heard: {}", e * 100.0, clip.expected, heard);
        }
        total += e;
        n += 1;
    }
    anyhow::ensure!(n > 0, "no usable clips for {lang}");
    let error_rate = total / n as f32;
    let limit = if uses_characters(lang) { MAX_CER } else { MAX_WER };
    Ok(Outcome { error_rate, ms_per_clip: ms / n as u128, passed: error_rate <= limit })
}

fn main() -> anyhow::Result<()> {
    mello::console::use_utf8();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all_models = args.iter().any(|a| a == "--all-models");
    // `--model <id>`: check only this model (it must serve the language).
    let only_model = args.iter().position(|a| a == "--model").and_then(|i| args.get(i + 1)).cloned();
    let show = args.iter().any(|a| a == "--show");
    let conn = db::open(&paths::db_path())?;

    // Which languages, and their clips.
    let mut work: Vec<(String, Vec<Clip>)> = Vec::new();
    if let Some(i) = args.iter().position(|a| a == "--clips") {
        let folder = PathBuf::from(args.get(i + 1).ok_or_else(|| anyhow::anyhow!("--clips needs a folder"))?);
        let mut by_lang: Vec<_> = own_clips(&folder)?.into_iter().collect();
        by_lang.sort_by(|a, b| a.0.cmp(&b.0));
        work = by_lang;
    } else {
        let target = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--model")).map(|(_, a)| a.clone()).unwrap_or_else(|| "all".into());
        let codes: Vec<String> = if target == "all" {
            // Priority languages first (the owner's strategy: English, Hindi, Urdu).
            let mut codes: Vec<String> = languages::LANGUAGES.iter().map(|l| l.code.to_string()).collect();
            codes.sort_by_key(|c| (!matches!(c.as_str(), "en" | "hi" | "ur"), c.clone()));
            codes
        } else {
            target.split(',').map(String::from).collect()
        };
        for code in codes {
            match fleurs_clips(&code) {
                Ok(clips) => work.push((code, clips)),
                Err(e) => println!("{code}: couldn't get test clips: {e:#}"),
            }
        }
    }

    let results = paths::data_dir().join("debug").join("fleurs").join("results.tsv");
    std::fs::create_dir_all(results.parent().unwrap())?;
    let mut engines: HashMap<String, Box<dyn Transcriber>> = HashMap::new();
    for (lang, clips) in &work {
        let models: Vec<_> = if let Some(id) = &only_model {
            catalog::CATALOG.iter().filter(|m| m.id == id && m.serves(lang)).collect()
        } else if all_models {
            catalog::for_language(lang)
        } else {
            catalog::for_language(lang).into_iter().take(1).collect()
        };
        if models.is_empty() {
            println!("{lang:>3}  no model to check (does --model serve this language?)");
        }
        for info in models {
            // Parakeet doesn't depend on the language, so one load serves all 24; Whisper is
            // told the language at load time.
            let key = if info.family == "parakeet" { info.id.to_string() } else { format!("{}:{lang}", info.id) };
            if !engines.contains_key(&key) {
                engines.retain(|k, _| k.starts_with("parakeet")); // keep memory in check
                setup::fetch(info, &conn)?;
                let engine = load_engine(info, &paths::models_dir().join(info.id), lang)?;
                engines.insert(key.clone(), engine);
            }
            let engine = engines.get_mut(&key).unwrap();
            let unit = if uses_characters(lang) { "CER" } else { "WER" };
            match check(engine.as_mut(), lang, clips, show) {
                Ok(o) => {
                    let verdict = if o.passed { "PASS" } else { "FAIL" };
                    println!("{lang:>3}  {:<28} {unit} {:>5.1}%  {:>5} ms/clip  {verdict}", info.id, o.error_rate * 100.0, o.ms_per_clip);
                    let line = format!("{lang}\t{}\t{unit}\t{:.3}\t{}\t{verdict}\n", info.id, o.error_rate, o.ms_per_clip);
                    std::fs::OpenOptions::new().create(true).append(true).open(&results)?.write_all(line.as_bytes())?;
                }
                Err(e) => println!("{lang:>3}  {:<28} error: {e:#}", info.id),
            }
        }
    }
    println!("\nResults appended to {}", results.display());
    Ok(())
}
