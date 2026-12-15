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

/// Where the speech is: the first and last sample of the loud part, with no padding.
/// `None` if nothing was loud enough.
fn speech_span(samples: &[f32], rate: u32, threshold_rms: f32) -> Option<(usize, usize)> {
    let frame = ((rate as f32 * FRAME_SECS) as usize).max(1);
    let is_speech = |chunk: &[f32]| {
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
        rms >= threshold_rms
    };
    let mut loud = samples.chunks(frame).enumerate().filter(|(_, c)| is_speech(c)).map(|(i, _)| i);
    let first = loud.next()?;
    let last = loud.last().unwrap_or(first);
    Some((first * frame, ((last + 1) * frame).min(samples.len())))
}

/// Cuts the silence off both ends, keeping a little padding so no word gets clipped.
/// Returns an empty list if nothing was loud enough.
pub fn trim_silence(samples: &[f32], rate: u32, threshold_rms: f32) -> Vec<f32> {
    let Some((start, end)) = speech_span(samples, rate, threshold_rms) else {
        return Vec::new();
    };
    let pad = (rate as f32 * PAD_SECS) as usize;
    samples[start.saturating_sub(pad)..(end + pad).min(samples.len())].to_vec()
}

/// Quiet recordings are made louder until their loudest moment reaches this.
const TARGET_PEAK: f32 = 0.5;
/// ...but never by more than this. It was 30: a microphone 50 dB down (loudest moment
/// 0.0016) stayed under the silence line, so quiet words at the edges were trimmed off
/// (80 s test: 14.7% words wrong; at 300, 4.7%). Hiss alone is still never boosted
/// (`STANDS_OUT`).
const MAX_GAIN: f32 = 300.0;
/// Only turn up a recording whose loudest moment stands this far above the room's
/// background noise: a voice does, an empty room's hiss doesn't.
const STANDS_OUT: f32 = 8.0;

/// Automatic volume: a quiet microphone (Windows' level set low, or speaking from a
/// distance) is turned up so its loudest moment reaches `TARGET_PEAK`. Loud recordings, and
/// recordings of nothing but hiss, are left alone.
pub fn boost(samples: &mut [f32], rate: u32) {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak <= 0.0 || peak >= TARGET_PEAK || peak < noise_floor(samples, rate) * STANDS_OUT {
        return;
    }
    let gain = (TARGET_PEAK / peak).min(MAX_GAIN);
    samples.iter_mut().for_each(|s| *s *= gain);
}

/// How loud the room is when nobody speaks: the quietest fifth of the 20 ms slices.
fn noise_floor(samples: &[f32], rate: u32) -> f32 {
    let frame = ((rate as f32 * FRAME_SECS) as usize).max(1);
    let mut levels: Vec<f32> = samples
        .chunks(frame)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    if levels.is_empty() {
        return 0.0;
    }
    levels.sort_by(f32::total_cmp);
    levels[levels.len() / 5]
}

/// The whole of block 3: mono → 16 kHz → louder if quiet → trim.
/// `None` means "too short to bother the model".
pub fn prepare(rec: &Recording) -> anyhow::Result<Option<Vec<f32>>> {
    let mono = to_mono(&rec.samples, rec.channels);
    let mut at_16k = resample(&mono, rec.sample_rate, TARGET_RATE)?;
    boost(&mut at_16k, TARGET_RATE);
    // Measure the speech itself, before padding: a single click must not count as 0.3 s.
    let Some((start, end)) = speech_span(&at_16k, TARGET_RATE, DEFAULT_SILENCE_RMS) else {
        return Ok(None);
    };
    if ((end - start) as f32) < MIN_SPEECH_SECS * TARGET_RATE as f32 {
        return Ok(None);
    }
    Ok(Some(trim_silence(&at_16k, TARGET_RATE, DEFAULT_SILENCE_RMS)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of a 200 Hz "voice" at `loud`, between half-seconds of hiss at `hiss`.
    fn quiet_voice(loud: f32, hiss: f32) -> Recording {
        let mut samples = Vec::new();
        for i in 0..32_000 {
            let t = i as f32 / 16_000.0;
            let noise = hiss * ((i * 7919 % 101) as f32 / 50.0 - 1.0);
            let voice = if (0.5..1.5).contains(&t) { loud * (t * 200.0 * std::f32::consts::TAU).sin() } else { 0.0 };
            samples.push(voice + noise);
        }
        Recording { samples, sample_rate: 16_000, channels: 1 }
    }

    #[test]
    fn a_quiet_microphone_is_still_heard() {
        // Like a laptop mic set low in Windows: speech peaking at only 0.03.
        let out = prepare(&quiet_voice(0.03, 0.001)).unwrap().expect("quiet speech must not be skipped");
        let peak = out.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.4..=0.55).contains(&peak), "turned up to about 0.5, got {peak}");
    }

    #[test]
    fn a_silent_room_is_not_turned_into_speech() {
        // Holding the key and saying nothing: only the room's hiss.
        assert_eq!(prepare(&quiet_voice(0.0, 0.003)).unwrap(), None);
    }

    #[test]
    fn loud_recordings_are_left_alone() {
        let mut loud = quiet_voice(0.8, 0.001).samples;
        let before = loud.clone();
        boost(&mut loud, 16_000);
        assert_eq!(loud, before);
    }

    #[test]
    fn a_very_faint_voice_is_turned_up_fully() {
        // 0.005 needs 100x, within the limit, so it reaches about 0.5.
        let mut faint = quiet_voice(0.005, 0.0001).samples;
        boost(&mut faint, 16_000);
        let peak = faint.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.45..0.55).contains(&peak), "{peak}");
    }

    #[test]
    fn boost_is_capped() {
        // 0.0005 would need 1000x; it gets 300x at most.
        let mut faint = quiet_voice(0.0005, 0.00001).samples;
        boost(&mut faint, 16_000);
        let peak = faint.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.14..0.16).contains(&peak), "{peak}");
    }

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
    fn a_short_noise_inside_a_longer_hold_is_skipped() {
        // Review finding: a 40 ms click in a 1 s hold used to count as 340 ms (padding included).
        let mut samples = vec![0.0f32; 16_000];
        samples[8_000..8_640].fill(0.3); // 40 ms burst
        let rec = Recording { samples, sample_rate: 16_000, channels: 1 };
        assert!(prepare(&rec).unwrap().is_none());
    }

    #[test]
    fn just_enough_speech_still_counts() {
        let mut samples = vec![0.0f32; 16_000];
        samples[4_000..9_600].fill(0.3); // 350 ms of speech
        let rec = Recording { samples, sample_rate: 16_000, channels: 1 };
        assert!(prepare(&rec).unwrap().is_some());
    }

    #[test]
    fn prepare_gives_16k_mono() {
        // 1 s of stereo 48 kHz "speech"
        let rec = Recording { samples: vec![0.3; 96_000], sample_rate: 48_000, channels: 2 };
        let out = prepare(&rec).unwrap().expect("1 s of speech is long enough");
        assert!((out.len() as i32 - 16_000).abs() < 400, "got {}", out.len());
    }
}
