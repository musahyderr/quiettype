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

use crate::audio::capture::Recording;
use crate::db::{Connection, repo};

/// How many dictations are kept.
pub const KEEP: usize = 7;
/// The rate recordings are kept at: enough for speech, a third of a microphone's usual size.
const RATE: u32 = 16_000;

/// The sound of the dictation being finished now, with its session number.
static PENDING: Mutex<Option<(u64, Vec<f32>)>> = Mutex::new(None);

/// Holds a finished recording (as 16 kHz mono) until its text is typed.
pub fn hold_audio(session: u64, rec: &Recording) {
    let mono = crate::audio::prep::to_mono(&rec.samples, rec.channels);
    let audio = crate::audio::prep::resample(&mono, rec.sample_rate, RATE).unwrap_or(mono);
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some((session, audio));
}

/// The held sound of `session`, if it is the one held. Whatever was held is let go.
pub fn take_audio(session: u64) -> Option<Vec<f32>> {
    match PENDING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        Some((s, audio)) if s == session => Some(audio),
        _ => None,
    }
}

/// Lets go of a held sound (the dictation was cancelled or gave no words).
pub fn drop_audio() {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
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
    if let Ok(files) = std::fs::read_dir(dir()) {
        for f in files.flatten() {
            let id = f.path().file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i64>().ok());
            if !id.is_some_and(|id| kept.contains(&id)) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    Ok(gone)
}

/// Deletes one dictation, its text and its sound, for good.
pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<()> {
    repo::delete_transcript(conn, id)?;
    match std::fs::remove_file(wav_path(id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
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
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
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

/// Copies the sound of dictation `id` to your Downloads folder and returns where it went.
pub fn save_copy(id: i64, created_at: &str) -> anyhow::Result<PathBuf> {
    let folder = downloads_folder().filter(|p| p.is_dir()).unwrap_or_else(crate::paths::data_dir);
    // "2026-12-15T16:50:02Z" becomes "Quiet Type 2026-12-15 16-50-02.wav".
    let stamp: String = created_at.trim_end_matches('Z').replace('T', " ").replace(':', "-");
    let mut to = folder.join(format!("Quiet Type {stamp}.wav"));
    let mut n = 2;
    while to.exists() {
        to = folder.join(format!("Quiet Type {stamp} ({n}).wav"));
        n += 1;
    }
    std::fs::copy(wav_path(id), &to)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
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
                duration_ms: 1_000, language: "en".into(), model_id: None, text: text.into(), latency_ms: 500, app_name: None,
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
    fn only_the_held_session_is_given_back() {
        let rec = Recording { samples: vec![0.1; 4800], sample_rate: 48_000, channels: 1 };
        hold_audio(7, &rec);
        assert!(take_audio(6).is_none(), "another dictation's sound is never saved");
        assert!(take_audio(7).is_none(), "and asking for the wrong one let it go");
        hold_audio(8, &rec);
        let audio = take_audio(8).unwrap();
        assert!((audio.len() as i64 - 1600).abs() < 20, "0.1 s at 16 kHz: {}", audio.len());
        hold_audio(9, &rec);
        drop_audio();
        assert!(take_audio(9).is_none());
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
