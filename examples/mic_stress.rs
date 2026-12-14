//! Developer tool: does the microphone lose sound while mello reads the recording?
//!   cargo run --release --example mic_stress
//! Records 15 s while copying the whole recording ten times a second (far harder than the
//! live preview does), then compares how much sound arrived with how much should have.

use std::time::{Duration, Instant};

use mello::audio::capture::Recorder;

fn main() -> anyhow::Result<()> {
    let mut rec = Recorder::open_default()?;
    let per_sec = rec.sample_rate() as f64 * rec.channels() as f64;
    rec.start();
    let began = Instant::now();
    let mut copies = 0;
    while began.elapsed() < Duration::from_secs(15) {
        let len = rec.len();
        std::hint::black_box(rec.copy_range(0, len));
        copies += 1;
        std::thread::sleep(Duration::from_millis(100));
    }
    let secs = began.elapsed().as_secs_f64();
    let got = rec.stop().samples.len() as f64 / per_sec;
    println!("{copies} copies; recorded {got:.2} s of sound in {secs:.2} s ({:.1}% arrived)", 100.0 * got / secs);
    Ok(())
}
