//! Block 8b: safe downloads. A model file is only ever used if its sha256 fingerprint
//! matches the catalog exactly. A half-finished or tampered download never gets its real name.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Context;
use sha2::{Digest, Sha256};

use crate::catalog::ModelInfo;
use crate::db::repo::{self, Connection, ModelFileRow, ModelRow};

/// Set by the × beside a voice that is downloading: its download stops and its files are deleted.
/// Only voice downloads read it, so an app update downloading at the same time carries on.
static VOICE_STOP: AtomicBool = AtomicBool::new(false);
/// Never set: for downloads that can't be stopped from the window.
static NEVER: AtomicBool = AtomicBool::new(false);

/// Asks the voice download under way to stop.
pub fn stop_voice() {
    VOICE_STOP.store(true, Ordering::SeqCst);
}

/// Clears an old stop, before a new voice download starts.
pub fn clear_voice_stop() {
    VOICE_STOP.store(false, Ordering::SeqCst);
}

/// The error a download ends with when you stopped it (not a fault: nothing to report).
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The download was stopped.")
    }
}

impl std::error::Error for Stopped {}

/// The sha256 fingerprint of some bytes, as 64 lowercase hex characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Re-reads a file and checks its fingerprint. Run on every model file every time it loads:
/// a stored "it was fine last time" is never trusted.
pub fn verify(path: &Path, sha256: &str) -> anyhow::Result<()> {
    verify_counting(path, sha256, &mut |_| {})
}

/// `verify`, telling `read` how many bytes it has checked so far (for a progress bar).
pub fn verify_counting(path: &Path, sha256: &str, read: &mut dyn FnMut(u64)) -> anyhow::Result<()> {
    let file = File::open(path).with_context(|| format!("Model file missing: {}", path.display()))?;
    let mut done = 0u64;
    let mut reader = BufReader::with_capacity(1 << 20, file);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        read(done);
    }
    let got = hex(&hasher.finalize());
    if got != sha256 {
        anyhow::bail!(
            "Model file {} doesn't match its fingerprint (damaged or changed).",
            path.display()
        );
    }
    Ok(())
}

/// Downloads one file into `dir/name`, unless a correct copy is already there.
///
/// It's written to `name.part` while downloading and only renamed to `name` once its
/// fingerprint matches, so a half or wrong file never sits under the real name.
/// If the connection drops, the part is kept and the download carries on from where it
/// stopped: straight away (up to three tries), or the next time you ask for this voice.
/// `progress(done, total)` is called as bytes arrive.
pub fn download_file(
    url: &str,
    dir: &Path,
    name: &str,
    size_bytes: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> anyhow::Result<PathBuf> {
    download_file_until(url, dir, name, size_bytes, sha256, progress, &NEVER)
}

/// `download_file`, which also stops, deleting its part, as soon as `stop` is set.
fn download_file_until(
    url: &str,
    dir: &Path,
    name: &str,
    size_bytes: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
    stop: &AtomicBool,
) -> anyhow::Result<PathBuf> {
    let dest = dir.join(name);
    if dest.exists() && verify(&dest, sha256).is_ok() {
        progress(size_bytes, size_bytes);
        return Ok(dest);
    }
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{name}.part"));
    let size = || std::fs::metadata(&part).map_or(0, |m| m.len());
    let mut tries = 0;
    loop {
        let had = size();
        match fetch_to(url, &part, size_bytes, sha256, progress, stop) {
            Ok(()) => {
                std::fs::rename(&part, &dest).with_context(|| format!("saving {}", dest.display()))?;
                return Ok(dest);
            }
            Err(Fetch::Stopped) => {
                let _ = std::fs::remove_file(&part); // you asked for it gone, not kept for later
                return Err(Stopped.into());
            }
            Err(Fetch::Bad(e)) => {
                let _ = std::fs::remove_file(&part); // wrong data: never resume from it
                return Err(e);
            }
            Err(Fetch::Interrupted(e)) => {
                // Weak Wi-Fi drops a big download many times: as long as more of it arrives, go on.
                tries = if size() > had { 1 } else { tries + 1 };
                let refused = matches!(e.downcast_ref::<ureq::Error>(), Some(ureq::Error::StatusCode(400..=407 | 409..=428)));
                if tries >= TRIES || refused {
                    return Err(e); // the part stays, to carry on from next time
                }
                // 1, 2, 4, then 8 seconds, still listening for the ×.
                for _ in 0..(10 << (tries - 1).min(3)) {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(PAUSE);
                }
            }
        }
    }
}

/// Why a download didn't finish: the connection (worth carrying on), the data (start again),
/// or you stopped it.
/// Tries in a row that brought nothing before giving up: about 40 seconds without internet.
const TRIES: u32 = 8;
const PAUSE: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 1 } else { 100 });

enum Fetch {
    Interrupted(anyhow::Error),
    Bad(anyhow::Error),
    Stopped,
}

/// Streams `url` into `part`, hashing as it goes, and checks size and fingerprint. If `part`
/// already holds the start of the file, only the rest is asked for (an HTTP "Range"); a server
/// that sends the whole file instead is fine too: the part is started again.
fn fetch_to(url: &str, part: &Path, size_bytes: u64, sha256: &str, progress: &mut dyn FnMut(u64, u64), stop: &AtomicBool) -> Result<(), Fetch> {
    let interrupted = |e: anyhow::Error| Fetch::Interrupted(e);
    let have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let have = if have > 0 && have < size_bytes { have } else { 0 };
    let mut request = ureq::get(url);
    if have > 0 {
        request = request.header("Range", &format!("bytes={have}-"));
    }
    let response = request.call().with_context(|| format!("Couldn't download {url}")).map_err(interrupted)?;
    let resuming = have > 0 && response.status().as_u16() == 206;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut out = if resuming {
        // Fingerprint the part already here, then add to its end.
        let mut old = File::open(part).map_err(|e| interrupted(e.into()))?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = old.read(&mut buf).map_err(|e| interrupted(e.into()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            done += n as u64;
        }
        progress(done, size_bytes);
        std::fs::OpenOptions::new().append(true).open(part).map_err(|e| interrupted(e.into()))?
    } else {
        File::create(part).map_err(|e| interrupted(e.into()))?
    };
    let mut body = response.into_body().into_reader();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if stop.load(Ordering::SeqCst) {
            return Err(Fetch::Stopped);
        }
        let n = body.read(&mut buf).context("The download was interrupted").map_err(interrupted)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > size_bytes {
            return Err(Fetch::Bad(anyhow::anyhow!("The server sent more data than expected; download stopped.")));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| interrupted(e.into()))?;
        progress(done, size_bytes);
    }
    out.flush().map_err(|e| interrupted(e.into()))?;
    if done != size_bytes {
        return Err(interrupted(anyhow::anyhow!("The download stopped early ({done} of {size_bytes} bytes).")));
    }
    if hex(&hasher.finalize()) != sha256 {
        return Err(Fetch::Bad(anyhow::anyhow!("The downloaded file doesn't match its fingerprint, so it was thrown away.")));
    }
    Ok(())
}

/// Downloads every file of a voice (see `fetch_files`) and records it as installed.
pub fn download(
    info: &ModelInfo,
    models_dir: &Path,
    conn: &Connection,
    progress: &mut dyn FnMut(u64, u64),
) -> anyhow::Result<PathBuf> {
    let dir = fetch_files(info, models_dir, conn, progress)?;
    record_model(conn, info)?;
    Ok(dir)
}

/// Downloads every file of a model into `models_dir/<model id>/` and writes one line to the
/// privacy log.
pub fn fetch_files(
    info: &ModelInfo,
    models_dir: &Path,
    conn: &Connection,
    progress: &mut dyn FnMut(u64, u64),
) -> anyhow::Result<PathBuf> {
    let dir = models_dir.join(info.id);
    let total = info.total_bytes();
    let mut before = 0u64;
    let mut used_internet = false;
    for f in info.files {
        let already = dir.join(f.name).exists() && verify(&dir.join(f.name), f.sha256).is_ok();
        if !already && !used_internet {
            // Logged before the first byte is fetched, so the receipt is never missing a download.
            let host = f.url.split('/').nth(2).unwrap_or("?");
            repo::record_privacy(conn, host, "model download", info.id)?;
            used_internet = true;
        }
        if already {
            progress(before + f.size_bytes, total); // checked just above; no need to read it twice
        } else {
            download_file_until(f.url, &dir, f.name, f.size_bytes, f.sha256, &mut |done, _| progress(before + done, total), &VOICE_STOP)?;
        }
        before += f.size_bytes;
    }
    Ok(dir)
}

/// Notes in the database which model is on this laptop and its files' fingerprints.
pub fn record_model(conn: &Connection, info: &ModelInfo) -> anyhow::Result<()> {
    repo::upsert_model(
        conn,
        &ModelRow {
            id: info.id.into(),
            family: info.family.into(),
            display_name: info.display_name.into(),
            licence: info.licence.into(),
            source_url: info.source_url.into(),
            languages: info.languages.iter().map(|l| l.to_string()).collect(),
        },
        &info
            .files
            .iter()
            .map(|f| ModelFileRow { file_name: f.name.into(), size_bytes: f.size_bytes, sha256: f.sha256.into() })
            .collect::<Vec<_>>(),
    )?;
    Ok(())
}

/// Deletes a voice from this laptop: its folder (whole or half downloaded) and its record.
/// Your dictations stay; they just no longer name the voice that wrote them.
pub fn delete_voice(id: &str, models_dir: &Path, conn: &Connection) -> anyhow::Result<()> {
    // Only a plain folder name inside the voices folder, never a path out of it.
    anyhow::ensure!(!id.is_empty() && !id.contains(['/', '\\', ':']) && !id.starts_with('.'), "not a voice name: {id:?}");
    match std::fs::remove_dir_all(models_dir.join(id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("deleting the files of {id}"));
        }
        _ => {}
    }
    repo::delete_model(conn, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A one-shot local web server: answers the first request with `head` then `body`, then hangs up.
    fn serve_once(head: String, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
            // dropping `s` closes the connection
        });
        format!("http://{addr}/file.bin")
    }

    #[test]
    fn sha256_of_known_text() {
        assert_eq!(sha256_hex(b"hello"), "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
    }

    #[test]
    fn checking_reports_real_progress() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.bin");
        let body = vec![7u8; 3 * (1 << 20) + 5]; // a little over 3 MB: four reads
        std::fs::write(&path, &body).unwrap();
        let mut seen = Vec::new();
        verify_counting(&path, &sha256_hex(&body), &mut |n| seen.push(n)).unwrap();
        assert_eq!(seen.len(), 4, "progress after every read: {seen:?}");
        assert!(seen.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(*seen.last().unwrap(), body.len() as u64);
        assert!(verify_counting(&path, &sha256_hex(b"other"), &mut |_| {}).is_err());
    }

    #[test]
    fn tampered_file_fails_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.bin");
        std::fs::write(&path, b"hello").unwrap();
        assert!(verify(&path, &sha256_hex(b"hello")).is_ok());
        let err = verify(&path, &sha256_hex(b"hellO")).unwrap_err();
        assert!(err.to_string().contains("fingerprint"), "{err}");
    }

    #[test]
    fn missing_file_fails_verify() {
        let err = verify(Path::new("no-such-file.bin"), &"0".repeat(64)).unwrap_err();
        assert!(err.to_string().contains("missing"), "{err}");
    }

    #[test]
    fn good_download_is_saved_under_its_name() {
        let body = b"pretend model".to_vec();
        let url = serve_once(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()), body.clone());
        let dir = tempfile::tempdir().unwrap();
        let path = download_file(&url, dir.path(), "m.bin", body.len() as u64, &sha256_hex(&body), &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), body);
        assert!(!dir.path().join("m.bin.part").exists());
    }

    #[test]
    fn interrupted_download_keeps_its_part_to_carry_on() {
        // The server promises 1000 bytes but hangs up after 100 (and is gone for the retries).
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n".into(), vec![7u8; 100]);
        let dir = tempfile::tempdir().unwrap();
        let result = download_file(&url, dir.path(), "m.bin", 1000, &"0".repeat(64), &mut |_, _| {});
        assert!(result.is_err());
        assert!(!dir.path().join("m.bin").exists(), "no half file under the real name");
        assert_eq!(std::fs::read(dir.path().join("m.bin.part")).unwrap().len(), 100, "the 100 bytes are kept");
    }

    #[test]
    fn a_connection_that_keeps_dropping_still_finishes() {
        // Ten connections in a row, each hanging up after 100 more bytes.
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.bin", listener.local_addr().unwrap());
        let served = body.clone();
        std::thread::spawn(move || {
            for i in 0..10 {
                let (mut s, _) = listener.accept().unwrap();
                let _ = s.read(&mut [0u8; 2048]);
                let status = if i == 0 { "200 OK" } else { "206 Partial Content" };
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", 1000 - i * 100).as_bytes());
                let _ = s.write_all(&served[i * 100..(i + 1) * 100]);
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let path = download_file(&url, dir.path(), "m.bin", 1000, &sha256_hex(&body), &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), body);
    }

    #[test]
    fn a_stopped_download_leaves_nothing_behind() {
        let body = vec![7u8; 1000];
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n".into(), body.clone());
        let dir = tempfile::tempdir().unwrap();
        let stop = AtomicBool::new(true); // the × was pressed
        let err = download_file_until(&url, dir.path(), "m.bin", 1000, &sha256_hex(&body), &mut |_, _| {}, &stop).unwrap_err();
        assert!(err.downcast_ref::<Stopped>().is_some(), "{err:#}");
        assert!(!dir.path().join("m.bin").exists());
        assert!(!dir.path().join("m.bin.part").exists(), "no half file kept");
    }

    #[test]
    fn deleting_a_voice_removes_its_folder_and_record() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("mello.db")).unwrap();
        let models = dir.path().join("models");
        let info = crate::catalog::find("whisper-base-en").unwrap();
        std::fs::create_dir_all(models.join(info.id)).unwrap();
        std::fs::write(models.join(info.id).join("half.bin.part"), b"half").unwrap();
        record_model(&conn, info).unwrap();
        delete_voice(info.id, &models, &conn).unwrap();
        assert!(!models.join(info.id).exists());
        assert!(repo::installed_models(&conn, "en").unwrap().is_empty());
        assert!(models.exists(), "only that voice's folder goes");
        delete_voice(info.id, &models, &conn).unwrap(); // already gone: fine
    }

    #[test]
    fn delete_voice_refuses_paths() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("mello.db")).unwrap();
        for bad in ["", "..", "../x", "a/b", "a\\b", "C:x"] {
            assert!(delete_voice(bad, dir.path(), &conn).is_err(), "{bad:?}");
        }
        assert!(dir.path().join("mello.db").exists());
    }

    #[test]
    fn a_kept_part_is_finished_with_only_the_rest() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.bin.part"), &body[..400]).unwrap();
        let rest = body[400..].to_vec();
        let url = serve_once(format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\n\r\n", rest.len()), rest);
        let mut last = 0;
        let path = download_file(&url, dir.path(), "m.bin", 1000, &sha256_hex(&body), &mut |d, _| last = d).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), body);
        assert_eq!(last, 1000);
        assert!(!dir.path().join("m.bin.part").exists());
    }

    #[test]
    fn a_server_that_ignores_range_sends_it_all_and_that_works_too() {
        let body = b"the whole pretend model".to_vec();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.bin.part"), &body[..5]).unwrap();
        let url = serve_once(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()), body.clone());
        let path = download_file(&url, dir.path(), "m.bin", body.len() as u64, &sha256_hex(&body), &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), body);
    }

    #[test]
    fn wrong_fingerprint_download_leaves_no_file() {
        let body = b"not the real model".to_vec();
        let url = serve_once(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()), body.clone());
        let dir = tempfile::tempdir().unwrap();
        let err = download_file(&url, dir.path(), "m.bin", body.len() as u64, &sha256_hex(b"expected"), &mut |_, _| {})
            .unwrap_err();
        assert!(err.to_string().contains("fingerprint"), "{err}");
        assert!(!dir.path().join("m.bin").exists());
        assert!(!dir.path().join("m.bin.part").exists());
    }

    #[test]
    fn file_already_present_and_correct_is_not_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.bin"), b"hello").unwrap();
        // An address nothing listens on: if it tried to download, this would fail.
        let path = download_file("http://127.0.0.1:9/m.bin", dir.path(), "m.bin", 5, &sha256_hex(b"hello"), &mut |_, _| {})
            .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"hello");
    }

    #[test]
    fn server_error_is_reported() {
        let url = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(), vec![]);
        let dir = tempfile::tempdir().unwrap();
        assert!(download_file(&url, dir.path(), "m.bin", 10, &"0".repeat(64), &mut |_, _| {}).is_err());
        assert!(!dir.path().join("m.bin").exists());
    }
}

/// Real-internet check, off by default so normal test runs stay offline.
/// Run with:  $env:MELLO_NET_TESTS=1; cargo test real_download -- --ignored
#[cfg(test)]
mod net_tests {
    use super::*;

    #[test]
    #[ignore = "uses the internet; set MELLO_NET_TESTS=1"]
    fn real_download_of_parakeet_tokens_file() {
        if std::env::var("MELLO_NET_TESTS").as_deref() != Ok("1") {
            return; // offline guard
        }
        let info = crate::catalog::find("parakeet-tdt-0.6b-v2-en").unwrap();
        let f = info.files.iter().find(|f| f.name == "tokens.txt").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = download_file(f.url, dir.path(), f.name, f.size_bytes, f.sha256, &mut |_, _| {}).unwrap();
        verify(&path, f.sha256).unwrap();
    }

    #[test]
    #[ignore = "downloads 510 MB; set MELLO_NET_TESTS=1"]
    fn real_download_of_tidy_up() {
        if std::env::var("MELLO_NET_TESTS").as_deref() != Ok("1") {
            return; // offline guard
        }
        let f = &crate::meant::SMALL.files[0];
        let dir = tempfile::tempdir().unwrap();
        let path = download_file(f.url, dir.path(), f.name, f.size_bytes, f.sha256, &mut |_, _| {}).unwrap();
        verify(&path, f.sha256).unwrap();
    }
}
