//! Block 3: audio prep. Turns a raw recording into what speech models expect:
//! one channel (mono), 16 000 samples a second, with the silence at both ends cut off.

use super::capture::Recording;

use anyhow::Context;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

/// Speech models listen at 16 000 samples a second.
pub const TARGET_RATE: u32 = 16_000;
/// Less speech than this (after trimming) is treated as an accidental tap.
pub const MIN_SPEECH_SECS: f32 = 0.3;
/// How loud a 20 ms slice must be to count as speech. Tuned by ear; a setting later.
pub const DEFAULT_SILENCE_RMS: f32 = 0.01;

const FRAME_SECS: f32 = 0.020; // judge loudness in 20 ms slices
const PAD_SECS: f32 = 0.150; // keep 150 ms either side so word edges aren't clipped

/// Stereo (or more) to one channel, by averaging the channels of each moment.
pub fn to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        return samples.to_vec();
    }
    samples
        .chunks_exact(ch)
        .map(|frame| frame.iter().sum::<f32>() / ch as f32)
        .collect()
}

/// Changes how many samples per second a mono clip has, keeping its length in time.
pub fn resample(samples: &[f32], from: u32, to: u32) -> anyhow::Result<Vec<f32>> {
    if from == to || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    let mut resampler = Fft::<f32>::new(from as usize, to as usize, 1024, 1, FixedSync::Input)
        .context("setting up the resampler")?;
    let input = InterleavedSlice::new(samples, 1, samples.len()).context("wrapping the samples")?;
    let output = resampler
        .process_all(&input, samples.len(), None)
        .context("resampling")?;
    Ok(output.take_data())
}

/// Cuts the silence off both ends. Returns an empty list if nothing was loud enough.
pub fn trim_silence(samples: &[f32], rate: u32, threshold_rms: f32) -> Vec<f32> {
    let frame = ((rate as f32 * FRAME_SECS) as usize).max(1);
    let pad = (rate as f32 * PAD_SECS) as usize;

    let is_speech = |chunk: &[f32]| {
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
        rms >= threshold_rms
    };
    let loud: Vec<usize> = samples
        .chunks(frame)
        .enumerate()
        .filter(|(_, chunk)| is_speech(chunk))
        .map(|(i, _)| i)
        .collect();

    let (Some(&first), Some(&last)) = (loud.first(), loud.last()) else {
        return Vec::new();
    };
    let start = (first * frame).saturating_sub(pad);
    let end = ((last + 1) * frame + pad).min(samples.len());
    samples[start..end].to_vec()
}

/// The whole of block 3: mono → 16 kHz → trim. `None` means "too short to bother the model".
pub fn prepare(rec: &Recording) -> anyhow::Result<Option<Vec<f32>>> {
    let mono = to_mono(&rec.samples, rec.channels);
    let at_16k = resample(&mono, rec.sample_rate, TARGET_RATE)?;
    let trimmed = trim_silence(&at_16k, TARGET_RATE, DEFAULT_SILENCE_RMS);
    if (trimmed.len() as f32) < MIN_SPEECH_SECS * TARGET_RATE as f32 {
        return Ok(None);
    }
    Ok(Some(trimmed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_to_mono_averages() {
        assert_eq!(to_mono(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
    }

    #[test]
    fn mono_stays_the_same() {
        assert_eq!(to_mono(&[0.1, 0.2], 1), vec![0.1, 0.2]);
    }

    #[test]
    fn resample_48k_to_16k_keeps_duration() {
        let one_sec = vec![0.0f32; 48_000];
        let out = resample(&one_sec, 48_000, 16_000).unwrap();
        assert!((out.len() as i32 - 16_000).abs() < 200, "got {}", out.len());
    }

    #[test]
    fn resample_44100_to_16k_keeps_duration() {
        let one_sec = vec![0.0f32; 44_100];
        let out = resample(&one_sec, 44_100, 16_000).unwrap();
        assert!((out.len() as i32 - 16_000).abs() < 200, "got {}", out.len());
    }

    #[test]
    fn resample_same_rate_is_unchanged() {
        assert_eq!(resample(&[0.1, 0.2, 0.3], 16_000, 16_000).unwrap(), vec![0.1, 0.2, 0.3]);
    }

    #[test]
    fn trim_all_silence_returns_empty() {
        assert!(trim_silence(&vec![0.0; 16_000], 16_000, 0.01).is_empty());
    }

    #[test]
    fn trim_keeps_speech_with_padding() {
        let mut s = vec![0.0f32; 16_000]; // 1 s silence
        s.extend(std::iter::repeat(0.3).take(8_000)); // 0.5 s "speech"
        s.extend(vec![0.0f32; 16_000]); // 1 s silence
        let t = trim_silence(&s, 16_000, 0.01);
        assert!(t.len() >= 8_000 && t.len() <= 8_000 + 2 * 2_400 + 640, "got {}", t.len());
    }

    #[test]
    fn too_short_is_skipped() {
        let rec = Recording { samples: vec![0.3; 1_600], sample_rate: 16_000, channels: 1 }; // 0.1 s
        assert!(prepare(&rec).unwrap().is_none());
    }

    #[test]
    fn prepare_gives_16k_mono() {
        // 1 s of stereo 48 kHz "speech"
        let rec = Recording { samples: vec![0.3; 96_000], sample_rate: 48_000, channels: 2 };
        let out = prepare(&rec).unwrap().expect("1 s of speech is long enough");
        assert!((out.len() as i32 - 16_000).abs() < 400, "got {}", out.len());
    }
}
