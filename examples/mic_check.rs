//! Is the microphone losing sound? Listens for a few seconds (nothing is kept), then says how
//! many times Windows reported lost sound and how many samples arrived against how many
//! should have.
//!
//!   cargo run --release --example mic_check [seconds]
//!   (set MELLO_MIC_BUFFER_MS=0 to compare with Windows' default, smallest buffer)

use std::time::{Duration, Instant};

use mello::audio::capture::{self, Recorder};

fn main() -> anyhow::Result<()> {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let mut rec = Recorder::open_default()?;
    std::thread::sleep(Duration::from_millis(500));
    let before = capture::glitches();
    rec.start();
    let t = Instant::now();
    std::thread::sleep(Duration::from_secs(secs));
    let got = rec.stop();
    let elapsed = t.elapsed().as_secs_f64();
    let expected = elapsed * got.sample_rate as f64 * got.channels as f64;
    let glitches = capture::glitches() - before;
    println!(
        "{} Hz, {} channel(s), buffer {} ms: {:.1} s listened, {:.1}% of the expected sound arrived, {} warnings",
        got.sample_rate,
        got.channels,
        std::env::var("MELLO_MIC_BUFFER_MS").unwrap_or_else(|_| "100".into()),
        elapsed,
        got.samples.len() as f64 / expected * 100.0,
        glitches
    );
    Ok(())
}
