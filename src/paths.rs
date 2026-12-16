//! Where mello keeps its data on this computer.
//!
//! Everything the app saves (database, models, debug recordings) lives in
//! `%LOCALAPPDATA%\mello` on Windows, `~/Library/Application Support/mello` on a Mac and
//! `~/.local/share/mello` on Linux: outside the code folder, so it can never be pushed to GitHub.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The folder mello saves everything in, created if it is missing.
///
/// Tests (and you, when experimenting) can point it somewhere else by setting the
/// `MELLO_DATA_DIR` environment variable.
pub fn data_dir() -> PathBuf {
    let dir = resolve_data_dir(std::env::var_os("MELLO_DATA_DIR"), system_data_dir());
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

/// The system's folder for apps' own data, which mello makes its folder in.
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

/// Picks the data folder: the override if given, else `<system data folder>/mello`.
/// Kept separate from `data_dir()` so it can be tested without touching real settings.
fn resolve_data_dir(override_dir: Option<OsString>, local_app_data: Option<OsString>) -> PathBuf {
    match override_dir {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(local_app_data.unwrap_or_else(|| OsString::from("."))).join("mello"),
    }
}

fn models_dir_in(data: &Path) -> PathBuf {
    data.join("models")
}

fn db_path_in(data: &Path) -> PathBuf {
    data.join("mello.db")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins() {
        let dir = resolve_data_dir(Some(OsString::from(r"C:\tmp\x")), Some(OsString::from(r"C:\L")));
        assert_eq!(dir, PathBuf::from(r"C:\tmp\x"));
    }

    #[test]
    fn default_is_local_app_data_mello() {
        let dir = resolve_data_dir(None, Some(OsString::from(r"C:\L")));
        assert_eq!(dir, PathBuf::from(r"C:\L").join("mello"));
    }

    #[test]
    fn db_and_models_sit_inside_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(db_path_in(tmp.path()), tmp.path().join("mello.db"));
        assert_eq!(models_dir_in(tmp.path()), tmp.path().join("models"));
    }
}
