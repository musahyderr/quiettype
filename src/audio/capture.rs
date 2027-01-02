//! Block 2: the microphone. Records while the talk key is held.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, TryLockError};

use anyhow::Context;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

/// One finished recording, exactly as the microphone gave it.
#[derive(Debug, Clone)]
pub struct Recording {
    /// The sound, as numbers from -1.0 to 1.0. With 2 channels they alternate: left, right, left, right...
    pub samples: Vec<f32>,
    /// How many samples per second, per channel (often 44 100 or 48 000).
    pub sample_rate: u32,
    /// 1 = mono, 2 = stereo.
    pub channels: u16,
}

impl Recording {
    /// How long the recording lasts, in seconds.
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / (self.sample_rate as f32 * self.channels.max(1) as f32)
    }
}

/// Keeps the microphone open and saves sound only while `recording` is switched on.
///
/// The stream is opened once, up front, so pressing the key starts recording instantly:
/// `start()` and `stop()` just flip a switch.
pub struct Recorder {
    /// Set when the default microphone was opened directly (see `open_default`): its name then.
    direct: Option<String>,
    _stream: Option<cpal::Stream>, // kept alive: dropping it closes the microphone (none in tests)
    tape: Arc<Tape>,
    /// Set by cpal's error callback when Windows says the device is gone (e.g. unplugged).
    failed: Arc<AtomicBool>,
    /// Set when sound came back after a long gap: the laptop slept.
    slept: Arc<AtomicBool>,
    /// When sound last arrived (see `Pulse`).
    pulse: Arc<Pulse>,
    sample_rate: u32,
    channels: u16,
}

/// The sound of one recording, filled by the microphone's thread, which must never wait: if
/// Windows' audio thread is held up, sound is lost ("buffer overrun"). So while a preview is
/// copying `kept`, new sound goes to `waiting` and joins it about 10 ms later, or at the stop.
#[derive(Default)]
struct Tape {
    on: AtomicBool,
    kept: Mutex<Vec<f32>>,
    /// Held only for a moment, by the microphone or by `start` and `stop`: whoever holds it
    /// decides where a recording begins and ends. Always locked before `kept`.
    waiting: Mutex<Vec<f32>>,
}

impl Tape {
    fn lock(samples: &Mutex<Vec<f32>>) -> std::sync::MutexGuard<'_, Vec<f32>> {
        samples.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn try_lock(samples: &Mutex<Vec<f32>>) -> Option<std::sync::MutexGuard<'_, Vec<f32>>> {
        match samples.try_lock() {
            Ok(samples) => Some(samples),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// Begins a new recording, with room for `room` samples set aside.
    fn start(&self, room: usize) {
        let mut waiting = Self::lock(&self.waiting);
        waiting.clear();
        waiting.reserve(room / 60);
        let mut kept = Self::lock(&self.kept);
        kept.clear();
        kept.reserve(room);
        self.on.store(true, Ordering::SeqCst);
    }

    /// New sound from the microphone. Never waits.
    fn hear(&self, sound: impl Iterator<Item = f32>) {
        // Taken: a recording is being started or stopped this very moment, so this isn't in it.
        let Some(mut waiting) = Self::try_lock(&self.waiting) else { return };
        if !self.on.load(Ordering::SeqCst) {
            return;
        }
        waiting.extend(sound);
        if let Some(mut kept) = Self::try_lock(&self.kept) {
            kept.append(&mut waiting);
        }
    }

    /// Ends the recording: everything heard, the sound still waiting to join it included.
    fn stop(&self) -> Vec<f32> {
        let mut waiting = Self::lock(&self.waiting);
        self.on.store(false, Ordering::SeqCst);
        let mut all = std::mem::take(&mut *Self::lock(&self.kept));
        all.append(&mut waiting);
        all
    }
}

/// Notices a microphone that went quiet without a word, as after the laptop slept. An open one
/// sends sound about every 10 ms, recording or not, so a long gap means trouble. Measured with
/// the clock on the wall: the other kind stands still during sleep on some systems.
/// 0 until the first sound: some microphones send nothing while they are silent, and those must
/// not be opened again and again.
struct Pulse(AtomicU64);

/// Longer than any hiccup of a busy laptop, shorter than any sleep.
const TOO_LONG_MS: u64 = 3000;

impl Pulse {
    fn now_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }

    /// Sound arrived at `now`. False if it hadn't for too long: the stream lived through a sleep
    /// and can't be trusted (it may send only silence).
    fn beat(&self, now: u64) -> bool {
        let last = self.0.swap(now, Ordering::Relaxed);
        last == 0 || now.saturating_sub(last) < TOO_LONG_MS
    }

    fn stopped(&self, now: u64) -> bool {
        let last = self.0.load(Ordering::Relaxed);
        last != 0 && now.saturating_sub(last) >= TOO_LONG_MS
    }
}

/// Every microphone Windows knows about, with its name, plus the name of the default one.
pub fn input_devices() -> anyhow::Result<(Vec<(String, cpal::Device)>, Option<String>)> {
    let host = cpal::default_host();
    let name = |d: &cpal::Device| d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "(no name)".into());
    let default = host.default_input_device().map(|d| name(&d));
    let devices: Vec<_> = host.input_devices().context("Couldn't list microphones")?.collect();
    let names = told_apart(devices.iter().map(name).collect());
    Ok((names.into_iter().zip(devices).collect(), default))
}

/// Two microphones of the same make have the same name: the second becomes "… (2)", so each can
/// be picked.
pub fn told_apart(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    for name in &names {
        let mut this = name.clone();
        let mut n = 2;
        while out.contains(&this) || (n > 2 && names.contains(&this)) {
            this = format!("{name} ({n})");
            n += 1;
        }
        out.push(this);
    }
    out
}

/// For tests: every microphone has just been unplugged.
#[cfg(test)]
pub static UNPLUGGED: AtomicBool = AtomicBool::new(false);

/// A Mac hands over sound a whole buffer at a time, so a big one would lose the end of what you
/// say; its own small one is right there, and it keeps enough in reserve by itself.
const BUFFER_MS: u32 = if cfg!(target_os = "macos") { 0 } else { 100 };

/// `ms` of sound as a buffer size, kept within what the microphone allows (Macs refuse more than
/// 4096, which is 85 ms). 0: the microphone's own.
fn buffer_for(rate: u32, ms: u32, allowed: &cpal::SupportedBufferSize) -> cpal::BufferSize {
    match (rate * ms / 1000, allowed) {
        (0, _) => cpal::BufferSize::Default,
        (n, cpal::SupportedBufferSize::Range { min, max }) if min <= max => cpal::BufferSize::Fixed(n.clamp(*min, *max)),
        (n, _) => cpal::BufferSize::Fixed(n),
    }
}

/// Turns "maybe a device" into "a device, or a clear message".
fn pick_input(device: Option<cpal::Device>) -> anyhow::Result<cpal::Device> {
    device.ok_or_else(|| {
        anyhow::anyhow!("No microphone found. Plug one in or check Windows sound settings.")
    })
}

impl Recorder {
    /// Opens Windows' default microphone.
    pub fn open_default() -> anyhow::Result<Recorder> {
        let host = cpal::default_host();
        let device = pick_input(host.default_input_device())?;
        let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "(no name)".into());
        println!("Microphone: {name}");
        match Self::open(device) {
            // Windows' "whichever is the default" can jam inside a running program after a headset
            // is plugged in ("Cannot change thread mode"), for half a minute or more, while the
            // microphones themselves open fine.
            Err(e) if cfg!(windows) => {
                println!("  the default wouldn't open ({e:#}); opening that microphone directly");
                Self::open_default_directly().map_err(|_| e)
            }
            other => other,
        }
    }

    /// Opens the microphone that is the default now, by itself. It doesn't follow when you pick
    /// another default: see `default_moved`.
    fn open_default_directly() -> anyhow::Result<Recorder> {
        let host = cpal::default_host();
        let default = pick_input(host.default_input_device())?;
        let (id, name) = (default.id()?, default.description()?.name().to_string());
        let device = pick_input(host.input_devices()?.find(|d| d.id().is_ok_and(|i| i == id)))?;
        Ok(Recorder { direct: Some(name), ..Self::open(device)? })
    }

    /// Opened directly, and the default is another microphone by now?
    pub fn default_moved(&self) -> bool {
        let Some(name) = &self.direct else { return false };
        let now = cpal::default_host().default_input_device().and_then(|d| d.description().ok());
        now.is_some_and(|d| d.name() != name)
    }

    /// Opens the microphone with this name (as `input_devices` lists it).
    pub fn open_named(name: &str) -> anyhow::Result<Recorder> {
        let (list, _) = input_devices()?;
        let (_, device) = list
            .into_iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| anyhow::anyhow!("The microphone {name} isn't connected"))?;
        println!("Microphone: {name}");
        Self::open(device)
    }

    /// A microphone for tests that hears a steady hum.
    #[cfg(test)]
    pub fn pretend() -> Recorder {
        let tape = Arc::new(Tape::default());
        let hum = Arc::downgrade(&tape);
        std::thread::spawn(move || {
            while let Some(tape) = hum.upgrade() {
                tape.hear(std::iter::repeat_n(0.1, 160));
                drop(tape);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
        Recorder { direct: None, _stream: None, tape, failed: Default::default(), slept: Default::default(), pulse: Arc::new(Pulse(AtomicU64::new(0))), sample_rate: 16_000, channels: 1 }
    }

    /// Opens one particular microphone (see `input_devices`).
    pub fn open(device: cpal::Device) -> anyhow::Result<Recorder> {
        let supported = device
            .default_input_config()
            .context("The microphone didn't say which format it records in")?;
        let mut config = supported.config();
        // Windows' ring buffer for the microphone. Left at the default it is the smallest
        // possible (about 10 ms), so whenever the capture thread is a moment late Windows
        // throws sound away ("buffer underrun or overrun", lost words). 100 ms gives room to
        // spare; sound is still collected every 10 ms, so nothing waits longer.
        // `MELLO_MIC_BUFFER_MS=0` goes back to the default (for comparing).
        let ms: u32 = std::env::var("MELLO_MIC_BUFFER_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(BUFFER_MS);
        config.buffer_size = buffer_for(config.sample_rate, ms, supported.buffer_size());
        let tape = Arc::new(Tape::default());
        let failed = Arc::new(AtomicBool::new(false));
        let slept = Arc::new(AtomicBool::new(false));
        let pulse = Arc::new(Pulse(AtomicU64::new(0)));

        // Microphones hand over numbers in different formats; we convert all of them to f32.
        let open = |config: &cpal::StreamConfig| match supported.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, config, &tape, &failed, &slept, &pulse),
            cpal::SampleFormat::I16 => build::<i16>(&device, config, &tape, &failed, &slept, &pulse),
            cpal::SampleFormat::U16 => build::<u16>(&device, config, &tape, &failed, &slept, &pulse),
            cpal::SampleFormat::I32 => build::<i32>(&device, config, &tape, &failed, &slept, &pulse),
            other => anyhow::bail!("This microphone uses a sound format Quiet Type can't read yet: {other:?}"),
        };
        let stream = match open(&config) {
            // Refused with a buffer of our choosing? Any sound is better than none: its own then.
            Err(e) if config.buffer_size != cpal::BufferSize::Default => {
                println!("  the microphone refused our buffer ({e:#}); using its own");
                config.buffer_size = cpal::BufferSize::Default;
                open(&config)?
            }
            other => other?,
        };
        stream.play().context("Couldn't start the microphone")?;

        Ok(Recorder {
            direct: None,
            _stream: Some(stream),
            tape,
            failed,
            slept,
            pulse,
            sample_rate: config.sample_rate,
            channels: config.channels,
        })
    }

    /// True once Windows has said this microphone is gone, or it stopped sending sound (the
    /// laptop slept); it must be reopened.
    pub fn failed(&self) -> bool {
        self.unplugged() || self.slept.load(Ordering::SeqCst) || self.pulse.stopped(Pulse::now_ms())
    }

    /// True only once the system itself has said so. A long gap isn't enough to end what you are
    /// saying: some microphones send nothing while you think.
    pub fn unplugged(&self) -> bool {
        #[cfg(test)]
        if UNPLUGGED.load(Ordering::SeqCst) {
            return true;
        }
        self.failed.load(Ordering::SeqCst)
    }

    /// Starts saving sound (throws away anything from before). Room for a minute of sound
    /// is set aside now, so the buffer doesn't have to grow (copying itself while the
    /// microphone waits) in the middle of a dictation.
    pub fn start(&mut self) {
        self.tape.start(self.sample_rate as usize * self.channels as usize * 60);
    }

    /// How loud the last moment of the recording is, 0.0 (silent) to 1.0 (very loud).
    /// For the pill, which moves with your voice.
    pub fn level(&self) -> f32 {
        let buffer = Tape::lock(&self.tape.kept);
        // The last ~50 ms of sound.
        let n = (self.sample_rate as usize * self.channels as usize / 20).max(1);
        loudness(&buffer[buffer.len().saturating_sub(n)..])
    }

    /// Samples a second, per channel.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// How many samples (all channels counted) have been recorded since `start()`.
    pub fn len(&self) -> usize {
        Tape::lock(&self.tape.kept).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A copy of the samples from `from` to `to` (all channels counted), while recording
    /// carries on. Both ends are rounded down to a whole moment (one sample per channel).
    pub fn copy_range(&self, from: usize, to: usize) -> Recording {
        let buffer = Tape::lock(&self.tape.kept);
        let ch = self.channels.max(1) as usize;
        let to = to.min(buffer.len()) / ch * ch;
        let from = (from / ch * ch).min(to);
        Recording { samples: buffer[from..to].to_vec(), sample_rate: self.sample_rate, channels: self.channels }
    }

    /// Stops saving and hands over everything recorded since `start()`.
    pub fn stop(&mut self) -> Recording {
        Recording { samples: self.tape.stop(), sample_rate: self.sample_rate, channels: self.channels }
    }
}

/// How a dictation's loudness looks, from its loudest moment (raw, before mello's boost).
/// The lines come from tests on an 80 s recording made quieter step by step: mello types
/// as well at 0.005 as at full level, but a quiet microphone leaves less room for distance
/// and room noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicVerdict {
    /// Under 0.01: works close up, but little to spare.
    VeryQuiet,
    /// 0.01 to 0.1: fine close up; turn it up to speak from further away.
    Quiet,
    Good,
    /// At the top of the scale: the sound is cut off (clipped) and distorted.
    TooLoud,
}

impl MicVerdict {
    pub fn of(peak: f32) -> MicVerdict {
        if peak < 0.01 {
            MicVerdict::VeryQuiet
        } else if peak < 0.1 {
            MicVerdict::Quiet
        } else if peak < 0.98 {
            MicVerdict::Good
        } else {
            MicVerdict::TooLoud
        }
    }

    /// The name the app window uses.
    pub fn name(self) -> &'static str {
        match self {
            MicVerdict::VeryQuiet => "very_quiet",
            MicVerdict::Quiet => "quiet",
            MicVerdict::Good => "good",
            MicVerdict::TooLoud => "too_loud",
        }
    }
}

/// The loudest moment of some samples (0 to 1).
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0f32, |m, s| m.max(s.abs()))
}

/// Loudness of some samples on a 0–1 scale. Speech is quiet in raw numbers (often 0.01–0.1),
/// so the root-mean-square is scaled up and capped.
pub fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    (rms * 8.0).min(1.0)
}

/// Prints microphone errors at most once every 10 seconds (with how many happened),
/// instead of hundreds of lines when the sound system hiccups.
/// Errors that mean the microphone is gone for good (until reopened). Glitches such as
/// "buffer underrun" happen constantly and are harmless, so they don't count.
fn is_fatal(kind: cpal::ErrorKind) -> bool {
    matches!(kind, cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::HostUnavailable
        // Windows now uses another microphone (you plugged in headphones): this one has ended.
        | cpal::ErrorKind::StreamInvalidated)
}

/// Did nothing usable arrive, so the microphone must be reopened and there is nothing to type?
/// One that failed halfway doesn't count: what it did hear is still typed, and it is reopened
/// for the next time (`Recorder::failed`).
/// - you held the key a while but not a single sample arrived (an unplugged mic), or
/// - every sample is exactly zero (muted, or a stream that died silently).
pub fn needs_reopen(rec: &Recording, held: std::time::Duration) -> bool {
    let nothing_arrived = rec.samples.is_empty() && held >= std::time::Duration::from_millis(200);
    let all_zero = !rec.samples.is_empty() && rec.samples.iter().all(|&s| s == 0.0);
    nothing_arrived || all_zero
}

/// How many times Windows has said sound was lost ("underrun or overrun") since mello started.
static GLITCHES: AtomicU32 = AtomicU32::new(0);

pub fn glitches() -> u32 {
    GLITCHES.load(Ordering::Relaxed)
}

fn error_reporter(failed: Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
    let mut last_print: Option<std::time::Instant> = None;
    let mut unprinted = 0u32;
    move |err| {
        if is_fatal(err.kind()) {
            failed.store(true, Ordering::SeqCst);
        } else {
            GLITCHES.fetch_add(1, Ordering::Relaxed);
        }
        unprinted += 1;
        let due = last_print.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(10));
        if due {
            eprintln!("microphone warning ({unprinted}x): {err}");
            last_print = Some(std::time::Instant::now());
            unprinted = 0;
        }
    }
}

/// Builds the microphone stream for one sample format `T`.
/// cpal calls the closure below roughly every 10 ms with a fresh batch of samples.
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tape: &Arc<Tape>,
    failed: &Arc<AtomicBool>,
    slept: &Arc<AtomicBool>,
    pulse: &Arc<Pulse>,
) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let tape = Arc::clone(tape);
    let (pulse, slept) = (Arc::clone(pulse), Arc::clone(slept));
    let stream = device.build_input_stream(
        *config,
        move |data: &[T], _info: &cpal::InputCallbackInfo| {
            if !pulse.beat(Pulse::now_ms()) {
                slept.store(true, Ordering::SeqCst);
            }
            tape.hear(data.iter().map(|s| s.to_sample::<f32>()));
        },
        error_reporter(Arc::clone(failed)),
        None,
    )?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[test]
    #[ignore = "needs a microphone"]
    fn the_default_microphone_opens_directly_too() {
        let mut mic = Recorder::open_default_directly().unwrap();
        mic.start();
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert!(mic.len() > mic.sample_rate() as usize / 4, "only {} samples", mic.len());
        assert!(mic.direct.is_some() && !mic.default_moved() && !mic.failed());
        mic.direct = Some("Another microphone".into());
        assert!(mic.default_moved());
    }

    #[test]
    fn a_long_gap_reopens_the_microphone_but_isnt_unplugged() {
        let mic = Recorder::pretend();
        assert!(!mic.failed() && !mic.unplugged());
        mic.slept.store(true, Ordering::SeqCst); // sound came back after a long gap
        assert!(mic.failed() && !mic.unplugged());
        mic.slept.store(false, Ordering::SeqCst);
        mic.pulse.beat(Pulse::now_ms() - 2 * TOO_LONG_MS); // nothing for a while
        assert!(mic.failed() && !mic.unplugged());
        mic.failed.store(true, Ordering::SeqCst);
        assert!(mic.unplugged());
    }

    #[test]
    fn two_microphones_with_one_name_can_be_told_apart() {
        let names = |n: &[&str]| super::told_apart(n.iter().map(|s| s.to_string()).collect());
        assert_eq!(names(&["USB", "Headset"]), ["USB", "Headset"]);
        assert_eq!(names(&["USB", "Headset", "USB", "USB"]), ["USB", "Headset", "USB (2)", "USB (3)"]);
        let odd = names(&["USB", "USB", "USB (2)"]);
        assert!(odd[0] != odd[1] && odd[1] != odd[2] && odd[0] != odd[2], "{odd:?}");
    }

    #[test]
    fn a_microphone_that_slept_is_noticed() {
        use super::{AtomicU64, Pulse, TOO_LONG_MS};
        let pulse = Pulse(AtomicU64::new(0));
        assert!(!pulse.stopped(1_000_000), "never sent anything: nothing to miss");
        assert!(pulse.beat(1_000_000));
        assert!(pulse.beat(1_000_010), "sound every 10 ms");
        assert!(pulse.beat(1_000_900), "a hiccup is fine");
        assert!(!pulse.stopped(1_001_000));
        assert!(pulse.stopped(1_000_900 + TOO_LONG_MS), "nothing came any more");
        assert!(!pulse.beat(1_000_900 + 60_000), "it came back after a minute's sleep: open it afresh");
        assert!(pulse.beat(1_000_900 + 60_010));
        assert!(pulse.beat(5), "the clock was set back: not a sleep");
    }

    #[test]
    fn the_buffer_stays_within_what_the_microphone_allows() {
        use cpal::{BufferSize::*, SupportedBufferSize as Allowed};
        let mac = Allowed::Range { min: 15, max: 4096 };
        assert_eq!(super::buffer_for(48_000, 100, &mac), Fixed(4096), "4800 was refused: no microphone at all");
        assert_eq!(super::buffer_for(48_000, 100, &Allowed::Unknown), Fixed(4800));
        assert_eq!(super::buffer_for(48_000, 100, &Allowed::Range { min: 480, max: 96_000 }), Fixed(4800));
        assert_eq!(super::buffer_for(48_000, 0, &mac), Default);
    }

    #[test]
    fn microphone_verdicts() {
        use super::MicVerdict::*;
        use super::{MicVerdict, peak};
        assert_eq!(MicVerdict::of(0.004), VeryQuiet);
        assert_eq!(MicVerdict::of(0.019), Quiet, "the owner's laptop, Windows level low");
        assert_eq!(MicVerdict::of(0.4), Good);
        assert_eq!(MicVerdict::of(1.0), TooLoud);
        assert_eq!(peak(&[0.1, -0.3, 0.2]), 0.3);
    }

    #[test]
    fn loudness_is_zero_to_one() {
        use super::loudness;
        assert_eq!(loudness(&[]), 0.0);
        assert_eq!(loudness(&[0.0; 100]), 0.0);
        let speech = loudness(&[0.05, -0.05, 0.05, -0.05]);
        assert!((0.3..0.5).contains(&speech), "{speech}");
        assert_eq!(loudness(&[0.9; 10]), 1.0, "capped");
    }

    fn rec(samples: Vec<f32>) -> Recording {
        Recording { samples, sample_rate: 16_000, channels: 1 }
    }

    #[test]
    fn unplugging_is_fatal_but_glitches_are_not() {
        assert!(is_fatal(cpal::ErrorKind::DeviceNotAvailable));
        assert!(is_fatal(cpal::ErrorKind::HostUnavailable));
        assert!(!is_fatal(cpal::ErrorKind::DeviceBusy));
        assert!(!is_fatal(cpal::ErrorKind::DeviceChanged)); // Windows reroutes; the stream lives on
    }

    #[test]
    fn when_the_mic_needs_reopening() {
        let one_s = Duration::from_secs(1);
        // Review finding: an unplugged mic sends nothing at all, so the clip is empty.
        assert!(needs_reopen(&rec(vec![]), one_s), "held 1 s, got nothing");
        assert!(!needs_reopen(&rec(vec![]), Duration::from_millis(50)), "a quick tap may be empty");
        assert!(needs_reopen(&rec(vec![0.0; 16_000]), one_s), "pure zeros: muted or dead");
        assert!(!needs_reopen(&rec(vec![0.1; 16_000]), one_s), "what was heard is typed, even if the microphone then went");
    }
    use super::*;

    #[test]
    fn the_last_sound_ends_its_own_recording_and_never_starts_the_next() {
        let tape = Tape::default();
        tape.start(100);
        tape.hear([0.1, 0.1].into_iter());
        let preview = Tape::lock(&tape.kept); // a preview is copying as the last sound comes in
        tape.hear([0.9, 0.9].into_iter());
        drop(preview);
        assert_eq!(tape.stop(), [0.1, 0.1, 0.9, 0.9], "the end is there");
        tape.hear([0.5].into_iter()); // between dictations nothing is kept
        tape.start(100);
        tape.hear([0.2].into_iter());
        assert_eq!(tape.stop(), [0.2], "nothing from before");
    }

    #[test]
    fn no_device_is_an_error_not_a_panic() {
        let err = pick_input(None).unwrap_err();
        assert!(err.to_string().contains("No microphone found"));
    }

    #[test]
    fn seconds_counts_every_channel() {
        // 1 second of stereo at 48 kHz = 96 000 numbers
        let rec = Recording { samples: vec![0.0; 96_000], sample_rate: 48_000, channels: 2 };
        assert!((rec.seconds() - 1.0).abs() < 1e-6);
    }
}
