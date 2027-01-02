//! Gentle sounds: a soft rising "blip-blip" when mello starts listening, a falling one when
//! it stops, and a single low note when you cancel. Made in code (no sound files) and played
//! by Windows' own player (elsewhere through the speakers' sound stream), without waiting.
//! Switched off from the tray (remembered).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
#[cfg(windows)]
use windows::core::PCWSTR;

/// The settings key remembering whether sounds are on.
pub const SETTING: &str = "sounds";

/// How much of the start of each recording to skip while sounds are on, so the microphone
/// never hears the start sound. It is 0.09 s long but leaves the speakers late: in real
/// recordings it sat at 0.12 to 0.24 s, louder than the voice, so quiet words weren't turned up.
pub const START_SOUND_SECS: f32 = 0.26;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy)]
pub enum Cue {
    Start,
    Stop,
    Cancel,
}

/// Plays a cue if sounds are on. Returns at once; the sound plays by itself.
pub fn play(cue: Cue) {
    // Never in the tests: they press a pretend talk key, and it was heard on real speakers.
    if !is_on() || cfg!(test) {
        return;
    }
    #[cfg(not(windows))]
    {
        static START: OnceLock<Vec<i16>> = OnceLock::new();
        static STOP: OnceLock<Vec<i16>> = OnceLock::new();
        static CANCEL: OnceLock<Vec<i16>> = OnceLock::new();
        let samples: &'static [i16] = match cue {
            Cue::Start => START.get_or_init(|| notes(&[(660.0, 0.045), (880.0, 0.045)])),
            Cue::Stop => STOP.get_or_init(|| notes(&[(880.0, 0.045), (660.0, 0.055)])),
            Cue::Cancel => CANCEL.get_or_init(|| notes(&[(440.0, 0.08)])),
        };
        std::thread::spawn(move || {
            if let Err(e) = play_out(samples) {
                eprintln!("Couldn't play a sound: {e:#}");
            }
        });
    }
    #[cfg(windows)]
    {
        static START: OnceLock<Vec<u8>> = OnceLock::new();
        static STOP: OnceLock<Vec<u8>> = OnceLock::new();
        static CANCEL: OnceLock<Vec<u8>> = OnceLock::new();
        let wav = match cue {
            Cue::Start => START.get_or_init(|| wav(&notes(&[(660.0, 0.045), (880.0, 0.045)]))),
            Cue::Stop => STOP.get_or_init(|| wav(&notes(&[(880.0, 0.045), (660.0, 0.055)]))),
            Cue::Cancel => CANCEL.get_or_init(|| wav(&notes(&[(440.0, 0.08)]))),
        };
        // SAFETY: SND_MEMORY reads a whole WAV file from this pointer; the bytes live for the
        // rest of the program (OnceLock), so they outlast the asynchronous playback.
        unsafe {
            let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

/// Plays mono samples (made at `RATE`) on the default speakers, then returns.
#[cfg(not(windows))]
fn play_out(samples: &'static [i16]) -> anyhow::Result<()> {
    use anyhow::Context;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host().default_output_device().context("no speakers")?;
    let supported = device.default_output_config()?;
    let config = supported.config();
    let (rate, channels) = (config.sample_rate, config.channels.max(1) as usize);
    // The speakers' own rate: step through the cue at that pace (the cue is a few soft notes,
    // so picking the nearest sample is good enough).
    let step = RATE as f64 / rate as f64;
    let mut i = 0usize;
    let mut next = move || {
        let s = samples.get((i as f64 * step) as usize).map_or(0.0, |&v| v as f32 / i16::MAX as f32);
        i += 1;
        s
    };
    let report = |e: cpal::Error| eprintln!("sound: {e}");
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            config,
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| out.chunks_mut(channels).for_each(|frame| frame.fill(next())),
            report,
            None,
        )?,
        cpal::SampleFormat::I16 => device.build_output_stream(
            config,
            move |out: &mut [i16], _: &cpal::OutputCallbackInfo| {
                out.chunks_mut(channels).for_each(|frame| frame.fill((next() * i16::MAX as f32) as i16))
            },
            report,
            None,
        )?,
        other => anyhow::bail!("the speakers use a sound format Quiet Type can't play: {other:?}"),
    };
    stream.play()?;
    std::thread::sleep(std::time::Duration::from_secs_f64(samples.len() as f64 / RATE as f64 + 0.15));
    Ok(())
}

const RATE: u32 = 44_100;
/// Quiet: a cue, not an alarm.
const VOLUME: f32 = 0.16;

/// Soft sine notes, one after another: (pitch in Hz, seconds). Each fades in and out
/// smoothly so there is no click.
fn notes(list: &[(f32, f32)]) -> Vec<i16> {
    let mut out = Vec::new();
    for &(hz, secs) in list {
        let n = (secs * RATE as f32) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let k = i as f32 / n as f32;
            let envelope = (k * std::f32::consts::PI).sin().powf(1.5); // smooth rise and fall
            let s = (t * hz * std::f32::consts::TAU).sin() * envelope * VOLUME;
            out.push((s * i16::MAX as f32) as i16);
        }
    }
    out
}

/// A complete 16-bit mono WAV file in memory.
#[cfg_attr(not(windows), allow(dead_code))]
fn wav(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); // format block size
    b.extend_from_slice(&1u16.to_le_bytes()); // plain PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes()); // bytes a second
    b.extend_from_slice(&2u16.to_le_bytes()); // bytes per sample
    b.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wav_header_is_well_formed() {
        let w = wav(&[0, 1000, -1000]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 6);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(w.len(), 44 + 6);
    }

    #[test]
    fn cues_are_short_quiet_and_click_free() {
        let start = notes(&[(660.0, 0.045), (880.0, 0.045)]);
        assert!((start.len() as f32 / RATE as f32) < START_SOUND_SECS, "the skipped start covers the sound");
        let peak = start.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak <= (i16::MAX as f32 * VOLUME) as u16 + 1);
        // Each note starts and ends at silence: no click.
        assert!(start[0].abs() < 50 && start[start.len() - 1].abs() < 200);
    }

    #[test]
    fn sounds_can_be_switched_off() {
        set_on(false);
        assert!(!is_on());
        play(Cue::Start); // does nothing, and must not fail
        set_on(true);
        assert!(is_on());
        set_on(false); // as it was: the other tests share it
    }
}
