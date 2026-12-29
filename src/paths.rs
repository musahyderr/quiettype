//! Where Quiet Type keeps its data on this computer.
//!
//! Everything the app saves (database, models, recordings, settings) lives in
//! `%LOCALAPPDATA%\Quiet Type` on Windows, `~/Library/Application Support/Quiet Type` on a Mac
//! and `~/.local/share/quiet-type` on Linux: outside the code folder, so it can never be pushed
//! to GitHub.
//!
//! Up to version 1.1.3 the folder was called `mello` (the app's code name) and the database
//! `mello.db`. The first start of a newer version moves them to the new names, once. If the
//! move can't happen (a file in use), nothing is lost: the app keeps using the old names and
//! tries again next time.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The data folder's name before version 1.1.4.
const OLD_FOLDER: &str = "mello";
/// The database's name before version 1.1.4.
const OLD_DB: &str = "mello.db";
/// The database's name.
const DB_FILE: &str = "quiet-type.db";

/// The data folder's name: "Quiet Type" where folder names usually have spaces and capitals
/// (Windows, Mac), "quiet-type" on Linux.
fn folder_name() -> &'static str {
    if cfg!(any(windows, target_os = "macos")) { "Quiet Type" } else { "quiet-type" }
}

/// The folder Quiet Type saves everything in, created if it is missing.
///
/// Tests (and you, when experimenting) can point it somewhere else by setting the
/// `MELLO_DATA_DIR` environment variable.
pub fn data_dir() -> PathBuf {
    // Chosen once per run, so a move from the old folder happens before anything is opened
    // and every part of the app agrees on one folder.
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR
        .get_or_init(|| {
            let dir = resolve_data_dir(std::env::var_os("MELLO_DATA_DIR"), system_data_dir());
            let _ = std::fs::create_dir_all(&dir);
            move_old_database(&dir);
            dir
        })
        .clone();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Where downloaded speech models live.
pub fn models_dir() -> PathBuf {
    models_dir_in(&data_dir())
}

/// The SQLite database file.
pub fn db_path() -> PathBuf {
    db_path_in(&data_dir())
}

/// The system's folder for apps' own data, which Quiet Type makes its folder in.
fn system_data_dir() -> Option<OsString> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| Path::new(&home).join("Library/Application Support").into_os_string())
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| Path::new(&home).join(".local/share").into_os_string()))
    }
}

/// Picks the data folder: the override if given, else `<system data folder>/Quiet Type`
/// (moving an old `mello` folder there first).
/// Kept separate from `data_dir()` so it can be tested without touching real settings.
fn resolve_data_dir(override_dir: Option<OsString>, system_dir: Option<OsString>) -> PathBuf {
    match override_dir {
        Some(dir) => PathBuf::from(dir),
        None => settle_folder(&PathBuf::from(system_dir.unwrap_or_else(|| OsString::from(".")))),
    }
}

/// The data folder inside `base`. If only the old `mello` folder is there, it is renamed to
/// the new name; if that fails, the old folder is used as it is (and the move tried next run).
fn settle_folder(base: &Path) -> PathBuf {
    let new = base.join(folder_name());
    let old = base.join(OLD_FOLDER);
    if new.exists() || !old.is_dir() {
        return new;
    }
    match std::fs::rename(&old, &new) {
        Ok(()) => new,
        Err(_) => old,
    }
}

/// Renames `mello.db` (and its `-wal` and `-shm` companions) to `quiet-type.db`, all or nothing:
/// if one rename fails, the ones already done are put back, so the database is never split
/// between two names. Does nothing if the new database is already there.
fn move_old_database(dir: &Path) {
    if dir.join(DB_FILE).exists() || !dir.join(OLD_DB).exists() {
        return;
    }
    // The -wal file holds the newest changes, so it moves first and the main file last.
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in ["-wal", "-shm", ""] {
        let from = dir.join(format!("{OLD_DB}{suffix}"));
        if !from.exists() {
            continue;
        }
        let to = dir.join(format!("{DB_FILE}{suffix}"));
        if std::fs::rename(&from, &to).is_err() {
            for (from, to) in done.iter().rev() {
                let _ = std::fs::rename(to, from);
            }
            return;
        }
        done.push((from, to));
    }
}

fn models_dir_in(data: &Path) -> PathBuf {
    data.join("models")
}

/// `quiet-type.db`, unless only an old `mello.db` is there (its move didn't happen yet):
/// then that one, so a failed move never looks like lost history.
fn db_path_in(data: &Path) -> PathBuf {
    let new = data.join(DB_FILE);
    let old = data.join(OLD_DB);
    if !new.exists() && old.exists() { old } else { new }
}

/// The folder this program was built in, but only while running from there (tests, developer
/// tools). An installed Quiet Type never takes programs or libraries from anywhere but its own.
pub fn build_folder() -> Option<PathBuf> {
    inside(&std::env::current_exe().ok()?, Path::new(env!("MELLO_BUILD_PROFILE_DIR")))
}

fn inside(exe: &Path, folder: &Path) -> Option<PathBuf> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    real(exe).starts_with(real(folder)).then(|| folder.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_in_the_build_folder_uses_it() {
        assert!(build_folder().is_some(), "tests run from the build folder");
        let build = tempfile::tempdir().unwrap();
        let installed = tempfile::tempdir().unwrap();
        for dir in [&build, &installed] {
            std::fs::write(dir.path().join("app"), "").unwrap();
        }
        assert!(inside(&build.path().join("app"), build.path()).is_some());
        assert!(inside(&installed.path().join("app"), build.path()).is_none());
    }

    #[test]
    fn override_wins() {
        let dir = resolve_data_dir(Some(OsString::from(r"C:\tmp\x")), Some(OsString::from(r"C:\L")));
        assert_eq!(dir, PathBuf::from(r"C:\tmp\x"));
    }

    #[test]
    fn default_is_the_quiet_type_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = resolve_data_dir(None, Some(tmp.path().as_os_str().to_owned()));
        assert_eq!(dir, tmp.path().join(folder_name()));
    }

    #[test]
    fn old_mello_folder_moves_with_everything_in_it() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("mello");
        std::fs::create_dir_all(old.join("models").join("parakeet")).unwrap();
        std::fs::write(old.join("models").join("parakeet").join("model.onnx"), b"voice").unwrap();
        std::fs::write(old.join("words.txt"), b"Quiet Type").unwrap();

        let dir = settle_folder(tmp.path());
        assert_eq!(dir, tmp.path().join(folder_name()));
        assert!(!old.exists());
        assert_eq!(std::fs::read(dir.join("models").join("parakeet").join("model.onnx")).unwrap(), b"voice");
        assert_eq!(std::fs::read(dir.join("words.txt")).unwrap(), b"Quiet Type");
    }

    #[test]
    fn new_folder_wins_when_both_exist() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("mello")).unwrap();
        std::fs::create_dir_all(tmp.path().join(folder_name())).unwrap();
        assert_eq!(settle_folder(tmp.path()), tmp.path().join(folder_name()));
        assert!(tmp.path().join("mello").exists(), "the old folder is left alone, not deleted");
    }

    #[test]
    fn old_database_moves_with_its_wal_and_shm() {
        let tmp = tempfile::tempdir().unwrap();
        for (name, body) in [("mello.db", "main"), ("mello.db-wal", "wal"), ("mello.db-shm", "shm")] {
            std::fs::write(tmp.path().join(name), body).unwrap();
        }
        move_old_database(tmp.path());
        assert_eq!(std::fs::read_to_string(tmp.path().join("quiet-type.db")).unwrap(), "main");
        assert_eq!(std::fs::read_to_string(tmp.path().join("quiet-type.db-wal")).unwrap(), "wal");
        assert_eq!(std::fs::read_to_string(tmp.path().join("quiet-type.db-shm")).unwrap(), "shm");
        assert!(!tmp.path().join("mello.db").exists());
        assert_eq!(db_path_in(tmp.path()), tmp.path().join("quiet-type.db"));
    }

    #[test]
    fn a_real_database_still_opens_after_the_move() {
        let tmp = tempfile::tempdir().unwrap();
        {
            let conn = crate::db::open(&tmp.path().join("mello.db")).unwrap();
            conn.execute_batch("CREATE TABLE kept (v TEXT); INSERT INTO kept VALUES ('history');").unwrap();
        }
        move_old_database(tmp.path());
        let conn = crate::db::open(&db_path_in(tmp.path())).unwrap();
        let v: String = conn.query_row("SELECT v FROM kept", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "history");
    }

    #[test]
    fn new_database_is_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("mello.db"), "old").unwrap();
        std::fs::write(tmp.path().join("quiet-type.db"), "new").unwrap();
        move_old_database(tmp.path());
        assert_eq!(std::fs::read_to_string(tmp.path().join("quiet-type.db")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(tmp.path().join("mello.db")).unwrap(), "old");
    }

    #[test]
    fn old_database_is_used_until_it_can_move() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("mello.db"), "old").unwrap();
        assert_eq!(db_path_in(tmp.path()), tmp.path().join("mello.db"));
    }

    #[test]
    fn models_sit_inside_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(models_dir_in(tmp.path()), tmp.path().join("models"));
        assert_eq!(db_path_in(tmp.path()), tmp.path().join("quiet-type.db"));
    }
}
