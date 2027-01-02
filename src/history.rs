//! Block 20: your last seven dictations, text and sound, kept on this laptop only.
//!
//! When a dictation is typed, its text goes into the database and its sound into
//! `recordings\<id>.wav` in mello's data folder (16 kHz mono, about 32 KB a second). Only the
//! newest `KEEP` are kept: every older dictation is deleted, text and sound, each time a new
//! one is saved and once at start. Nothing here ever goes online.
//!
//! The sound is held in memory between "you let go" and "it was typed" (`hold_audio`,
//! `take_audio`), so a cancelled or empty dictation never reaches the disk at all.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::audio::capture::Recording;
use crate::db::{Connection, repo};

/// How many dictations are kept.
pub const KEEP: usize = 7;
/// The rate recordings are kept at: enough for speech, a third of a microphone's usual size.
const RATE: u32 = 16_000;

/// A finished dictation that isn't typed yet. There can be two: tidying takes a moment, and
/// you may have spoken again meanwhile.
struct Held {
    session: u64,
    audio: Vec<f32>,
    /// The window you were in when you let go (on a Mac, the app; 0 if the system won't say).
    window: isize,
}
static PENDING: Mutex<Vec<Held>> = Mutex::new(Vec::new());

fn pending() -> std::sync::MutexGuard<'static, Vec<Held>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keep the whole take for History and return just the part the voice still needs.
pub fn hold_audio(session: u64, mut rec: Recording, done_upto: usize) -> Recording {
    let window = crate::foreground::front_window(); // first: the rest takes a moment
    let mono = crate::audio::prep::to_mono(&rec.samples, rec.channels);
    let ch = rec.channels.max(1) as usize;
    let start = (done_upto / ch * ch).min(rec.samples.len());
    // Give back a long take's buffer before resampling. If most of it is still
    // needed, reuse it instead of making another large copy.
    if start > rec.samples.len() / 2 {
        rec.samples = rec.samples.split_off(start);
    } else {
        rec.samples.drain(..start);
    }
    let audio = if rec.sample_rate == RATE {
        mono
    } else {
        crate::audio::prep::resample(&mono, rec.sample_rate, RATE).unwrap_or(mono)
    };
    pending().push(Held { session, audio, window });
    rec
}

/// The held sound of `session` and the window it was meant for. Older ones are let go: they
/// are finished in order, so nobody is waiting for them any more.
pub fn take_audio(session: u64) -> Option<(Vec<f32>, isize)> {
    let mut held = pending();
    held.retain(|h| h.session >= session);
    let at = held.iter().position(|h| h.session == session)?;
    let h = held.remove(at);
    Some((h.audio, h.window))
}

/// The oldest held sound and its session, let go: dictations end in the order they were spoken.
pub fn drop_audio() -> Option<(u64, Vec<f32>)> {
    let mut held = pending();
    (!held.is_empty()).then(|| held.remove(0)).map(|h| (h.session, h.audio))
}

/// The folder the recordings are kept in.
pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("recordings")
}

pub fn wav_path(id: i64) -> PathBuf {
    dir().join(format!("{id}.wav"))
}

/// Saves the sound of dictation `id` as 16-bit WAV.
pub fn save(id: i64, audio: &[f32]) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir())?;
    write_wav(&wav_path(id), audio)
}

fn write_wav(path: &std::path::Path, audio: &[f32]) -> anyhow::Result<()> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec)?;
    for &s in audio {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    w.finalize()?;
    Ok(())
}

/// Deletes every dictation but the newest `KEEP`, text and sound, and any sound file
/// without its dictation. Returns how many dictations were deleted.
pub fn prune(conn: &Connection) -> anyhow::Result<usize> {
    let gone = repo::delete_all_but_newest(conn, KEEP)?;
    let kept: Vec<i64> = repo::recent_transcripts(conn, KEEP as u32)?.iter().map(|t| t.id).collect();
    LEFT_BEHIND.store(delete_other_sounds(&dir(), &kept) > 0, Ordering::Relaxed);
    Ok(gone)
}

static LEFT_BEHIND: AtomicBool = AtomicBool::new(false);

/// An old recording is still on disk because another program is using it. Quiet Type tries
/// again after the next dictation and at every start.
pub fn left_behind() -> bool {
    LEFT_BEHIND.load(Ordering::Relaxed)
}

/// Deletes every sound file whose dictation isn't in `kept`. Returns how many wouldn't go.
fn delete_other_sounds(dir: &std::path::Path, kept: &[i64]) -> usize {
    let Ok(files) = std::fs::read_dir(dir) else { return 0 };
    files
        .flatten()
        .filter(|f| {
            let id = f.path().file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i64>().ok());
            !id.is_some_and(|id| kept.contains(&id))
                && std::fs::remove_file(f.path()).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
        })
        .count()
}

/// Deletes one dictation, its text and its sound, for good. The sound goes first: if another
/// program is using it, the row stays in History so you can try again.
pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<()> {
    delete_with(conn, id, &wav_path(id))
}

fn delete_with(conn: &Connection, id: i64, wav: &std::path::Path) -> anyhow::Result<()> {
    match std::fs::remove_file(wav) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    repo::delete_transcript(conn, id)?;
    wipe_leftovers(conn)
}

/// Makes deleted dictations unreadable on disk. New deletes are overwritten as they happen
/// (secure_delete, see db::open); this also rewrites space freed before that was switched on
/// (VACUUM), and empties the write-ahead log, which can still hold old pages.
pub fn wipe_leftovers(conn: &Connection) -> anyhow::Result<()> {
    let free: i64 = conn.query_row("PRAGMA freelist_count", [], |r| r.get(0))?;
    if free > 0 {
        conn.execute_batch("VACUUM")?;
    }
    // The first column says "busy": someone was still reading, so the log wasn't emptied.
    for _ in 0..5 {
        if conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0))? == 0 {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    println!("  (the database is busy: the last traces of deleted text go at the next start)");
    Ok(())
}

/// The sound of dictation `id` as a data address the window can play.
pub fn data_url(id: i64) -> anyhow::Result<String> {
    let bytes = std::fs::read(wav_path(id))?;
    Ok(format!("data:audio/wav;base64,{}", crate::app::window::base64(&bytes)))
}

/// Your Downloads folder, where Windows keeps it: people move it (to OneDrive, another drive),
/// so it is asked for, not assumed to be in your user folder.
#[cfg(windows)]
fn downloads_folder() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath};
    // SAFETY: SHGetKnownFolderPath returns a string Windows allocated; it is read once and
    // freed with CoTaskMemFree, as its documentation asks.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text.map(PathBuf::from)
    }
}

/// Your Downloads folder on a Mac (it can't be moved there).
#[cfg(target_os = "macos")]
fn downloads_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Downloads"))
}

/// Your Downloads folder on Linux, as your desktop names it.
#[cfg(target_os = "linux")]
fn downloads_folder() -> Option<PathBuf> {
    crate::linux::downloads_folder()
}

/// Copies the sound of dictation `id` to your Downloads folder and returns where it went, and
/// whether that is Downloads (without one, it goes to Quiet Type's own folder).
pub fn save_copy(id: i64, created_at: &str) -> anyhow::Result<(PathBuf, bool)> {
    let downloads = downloads_folder().filter(|p| p.is_dir());
    let there = downloads.is_some();
    let folder = downloads.unwrap_or_else(crate::paths::data_dir);
    // "2026-12-15T16:50:02Z" becomes "Quiet Type 2026-12-15 16-50-02.wav".
    let stamp: String = created_at.trim_end_matches('Z').replace('T', " ").replace(':', "-");
    let mut to = folder.join(format!("Quiet Type {stamp}.wav"));
    let mut n = 2;
    while to.exists() {
        to = folder.join(format!("Quiet Type {stamp} ({n}).wav"));
        n += 1;
    }
    std::fs::copy(wav_path(id), &to)?;
    Ok((to, there))
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_old_recording_that_will_not_go_is_noticed_and_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["1.wav", "2.wav"] {
            std::fs::write(dir.path().join(name), "sound").unwrap();
        }
        // A folder can't be deleted as a file: it stands in for a file another program holds.
        std::fs::create_dir(dir.path().join("3.wav")).unwrap();
        assert_eq!(delete_other_sounds(dir.path(), &[2]), 1);
        assert!(!dir.path().join("1.wav").exists() && dir.path().join("2.wav").exists());
        std::fs::remove_dir(dir.path().join("3.wav")).unwrap();
        assert_eq!(delete_other_sounds(dir.path(), &[2]), 0);
    }

    #[test]
    fn a_deleted_dictation_cannot_be_read_back_out_of_the_file() {
        use crate::db::repo::{self, NewTranscript};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mello.db");
        let conn = crate::db::open(&path).unwrap();
        let secret = "my bank PIN is purple-giraffe-4417";
        let mut ids = Vec::new();
        for text in [secret, "an ordinary note"] {
            ids.push(repo::insert_transcript(&conn, &NewTranscript {
                duration_ms: 1_000, language: "en".into(), model_id: None, text: text.into(), latency_ms: 500, app_name: None, said: None,
            }).unwrap());
        }
        assert!(repo::delete_transcript(&conn, ids[0]).unwrap());
        wipe_leftovers(&conn).unwrap();
        drop(conn);
        let mut bytes = std::fs::read(&path).unwrap();
        if let Ok(wal) = std::fs::read(dir.path().join("mello.db-wal")) {
            bytes.extend(wal);
        }
        let find = |needle: &str| bytes.windows(needle.len()).any(|w| w == needle.as_bytes());
        assert!(!find("purple-giraffe"), "the deleted words are gone from the file");
        assert!(find("an ordinary note"), "the other dictation is still there");
    }

    #[test]
    fn saves_go_to_the_downloads_folder_windows_knows() {
        // Where Windows says it is (this laptop keeps it on D:), not assumed under the user folder.
        let folder = super::downloads_folder().expect("Windows names a Downloads folder");
        assert!(folder.is_absolute(), "{folder:?}");
        assert!(folder.ends_with("Downloads"), "{folder:?}");
    }

    use super::*;

    #[test]
    fn history_keeps_every_frame_and_the_voice_gets_the_exact_tail() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        for (done, start) in [(0, 0), (3, 2), (7, 6), (99, 8)] {
            let samples = vec![0.0, 0.2, 0.0, 0.4, 0.0, 0.6, 0.0, 0.8];
            let rec = Recording { samples: samples.clone(), sample_rate: RATE, channels: 2 };
            let original = rec.samples.as_ptr();
            let tail = hold_audio(33, rec, done);
            assert_eq!(take_audio(33).unwrap().0, [0.1, 0.2, 0.3, 0.4]);
            assert_eq!(tail.samples, samples[start..]);
            assert_eq!((tail.sample_rate, tail.channels), (RATE, 2));
            if start == 0 {
                assert_eq!(tail.samples.as_ptr(), original);
            }
        }
    }

    #[test]
    fn only_the_held_session_is_given_back() {
        let rec = Recording { samples: vec![0.1; 4800], sample_rate: 48_000, channels: 1 };
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        hold_audio(7, rec.clone(), 0);
        assert!(take_audio(6).is_none(), "another dictation's sound is never saved");
        assert!(take_audio(8).is_none() && take_audio(7).is_none(), "an older one is let go");
        hold_audio(8, rec.clone(), 0);
        let audio = take_audio(8).unwrap().0;
        assert!((audio.len() as i64 - 1600).abs() < 20, "0.1 s at 16 kHz: {}", audio.len());
        hold_audio(9, rec, 0);
        drop_audio();
        assert!(take_audio(9).is_none());
    }

    /// These share the one place where sounds are held.
    static ALONE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_recording_in_use_keeps_its_row_until_it_can_go() {
        use crate::db::repo::{self, NewTranscript};
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("a.db")).unwrap();
        let id = repo::insert_transcript(&conn, &NewTranscript {
            duration_ms: 1_000, language: "en".into(), model_id: None, text: "hi".into(), latency_ms: 5, app_name: None, said: None,
        }).unwrap();
        let wav = dir.path().join("1.wav");
        // A folder can't be removed as a file: stands in for one another program holds.
        std::fs::create_dir(&wav).unwrap();
        assert!(delete_with(&conn, id, &wav).is_err());
        assert!(repo::transcript(&conn, id).unwrap().is_some(), "still in History, to try again");
        std::fs::remove_dir(&wav).unwrap();
        std::fs::write(&wav, b"sound").unwrap();
        delete_with(&conn, id, &wav).unwrap();
        assert!(!wav.exists() && repo::transcript(&conn, id).unwrap().is_none());
    }

    #[test]
    fn audit_speaking_again_keeps_both_recordings() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let rec = |v| Recording { samples: vec![v; 1600], sample_rate: 16_000, channels: 1 };
        hold_audio(101, rec(0.1), 0); // still being tidied...
        hold_audio(102, rec(0.2), 0); // ...when you finish the next one
        assert!(take_audio(101).is_some_and(|(a, _)| a[0] == 0.1), "the first one's sound");
        assert!(take_audio(102).is_some_and(|(a, _)| a[0] == 0.2), "the second one's sound");
    }

    #[test]
    fn recordings_are_16_bit_mono_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("1.wav");
        write_wav(&path, &[0.0, 0.5, -0.5, 2.0]).unwrap();
        let r = hound::WavReader::open(&path).unwrap();
        assert_eq!((r.spec().channels, r.spec().sample_rate, r.spec().bits_per_sample), (1, 16_000, 16));
        let s: Vec<i16> = r.into_samples::<i16>().map(Result::unwrap).collect();
        assert_eq!(s, [0, 16383, -16383, i16::MAX], "louder than full scale is clipped");
    }
}
