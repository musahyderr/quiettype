//! Developer tool: which is faster on this laptop for a model, graphics card or processor?
//! Runs mello's own one-time check (`setup::load_fastest`), forgetting any earlier answer first.
//!
//!   cargo run --release --features gpu --example device_check -- whisper-large-v3-turbo-q8 hi
//!
//! The model must already be downloaded (e.g. by `language_check`).
//! A third argument times with that WAV file (16 kHz mono) instead of the built-in sound.

use mello::{catalog, db, paths, setup};

fn main() -> anyhow::Result<()> {
    mello::console::use_utf8();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id = args.first().map(String::as_str).unwrap_or("whisper-large-v3-turbo-q8");
    let language = args.get(1).map(String::as_str).unwrap_or("hi");
    let info = catalog::find(id).ok_or_else(|| anyhow::anyhow!("no model called {id}"))?;
    let conn = db::open(&paths::db_path())?;
    db::repo::forget_setting(&conn, &setup::device_key(info.id))?;

    let dir = paths::models_dir().join(info.id);
    let (_engine, device) = match args.get(2) {
        Some(wav) => {
            let mut r = hound::WavReader::open(wav)?;
            let clip: Vec<f32> = r.samples::<f32>().collect::<Result<_, _>>()?;
            let peak = clip.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
            let clip: Vec<f32> = clip.iter().map(|s| s * 0.5 / peak).collect();
            setup::load_fastest_timed(info, &dir, language, &conn, &clip)?
        }
        None => setup::load_fastest(info, &dir, language, &conn)?,
    };
    println!("Chosen: {} (built with the gpu feature: {})", device.as_str(), cfg!(feature = "gpu"));
    Ok(())
}
