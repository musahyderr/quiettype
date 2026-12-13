//! Microphone check:  cargo run --example mic_check
//! Records 1.5 s from every microphone Windows knows about and shows how loud each was.
//! A working mic always picks up some room noise; a peak of exactly 0 means muted or dead.

use std::time::Duration;

use mello::audio::capture::{input_devices, Recorder};

fn main() -> anyhow::Result<()> {
    let (devices, default) = input_devices()?;
    println!("Windows default microphone: {}", default.as_deref().unwrap_or("(none)"));
    println!("Recording 1.5 s from each. You can stay quiet or say something.\n");
    for (name, device) in devices {
        let result = Recorder::open(device).map(|mut rec| {
            rec.start();
            std::thread::sleep(Duration::from_millis(1500));
            rec.stop()
        });
        match result {
            Ok(r) => {
                let peak = r.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let verdict = if r.samples.is_empty() {
                    "NO DATA"
                } else if peak == 0.0 {
                    "SILENT (muted or dead)"
                } else {
                    "working"
                };
                println!("{name}\n    {} Hz, {} ch, {:.1} s, peak {peak:.4}  ->  {verdict}", r.sample_rate, r.channels, r.seconds());
            }
            Err(e) => println!("{name}\n    couldn't open: {e:#}"),
        }
    }
    Ok(())
}
