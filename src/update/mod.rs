//! Block 27: updates from inside Quiet Type. See docs/learn/27-updates.md.
//!
//! 1. **Check.** At most once a day (and when you press "Check for updates" in About),
//!    Quiet Type asks GitHub's public address for the newest release of Quiet Type: one plain
//!    HTTPS request with nothing about you in it. Each check is written in the privacy log.
//! 2. **Trust.** A release holds a signed list (`quiet-type-update.json`) of its files with
//!    their sizes and SHA-256 fingerprints, and every file has its own signature. Quiet Type
//!    holds only the owner's public key and refuses an update whose signature, fingerprint or
//!    version (it must be newer) doesn't check out.
//! 3. **Install** when you press Update: Windows runs the new installer silently, which closes
//!    and reopens Quiet Type; a Mac swaps the app in Applications for the new one; Linux
//!    installs the new .deb after asking for your password.

pub mod manifest;
pub mod sign;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::{AppEvent, MenuChoice, Notify};
use crate::db::{self, repo};
use manifest::{FileEntry, Manifest};

/// The trusted public update keys, one per line as 64 hex characters (made by
/// `scripts/new-update-key.ps1`): the main key, which signs every release, and a spare kept
/// apart in case the main one is ever lost. "none" until the keys exist: Quiet Type then still
/// says a new version is out, but never installs anything itself.
const PUBLIC_KEYS: &str = include_str!("update-key.pub");

/// Where the newest release is described.
pub const LATEST_URL: &str = "https://api.github.com/repos/musahyderr/quiettype/releases/latest";
/// Release files are only ever fetched from here.
const DOWNLOAD_PREFIX: &str = "https://github.com/musahyderr/quiettype/releases/download/";
/// Release pages start with this; anything else falls back to `RELEASES_PAGE`.
const PAGE_PREFIX: &str = "https://github.com/musahyderr/quiettype/releases/";
pub const RELEASES_PAGE: &str = "https://github.com/musahyderr/quiettype/releases/latest";

/// The saved switch "Check for updates automatically" (on unless you turn it off).
pub const AUTO_SETTING: &str = "update_auto";
/// When Quiet Type last asked (seconds since 1970), so it asks at most once a day.
pub const LAST_CHECK_SETTING: &str = "update_last_check";
/// The saved setting: the update last found, as the window shows it. It is shown again after a
/// restart, without asking GitHub more than once a day.
const FOUND_SETTING: &str = "update_found";
const DAY: i64 = 24 * 60 * 60;

/// This computer's kind of package. A system or processor with no package of its own (an
/// Intel Mac, an ARM Linux) matches nothing, so it is only offered the release page.
pub const PLATFORM: &str = if cfg!(all(windows, target_arch = "x86_64")) {
    "windows-x64"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "mac-arm64"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "linux-x64-deb"
} else {
    "none"
};

/// The public keys built into this copy of Quiet Type (none: it installs nothing itself).
pub fn public_keys() -> Vec<[u8; 32]> {
    sign::parse_keys(PUBLIC_KEYS).unwrap_or_default()
}

// ---- Versions ----

/// A version number like 1.1.0 or 1.2.0-beta.1 (semantic versioning).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    /// The part after "-": a test version, older than the same numbers without it.
    pre: Vec<String>,
}

impl Version {
    /// Reads "1.2.3", "v1.2.3", "1.2.3-beta.1" (anything after "+" is ignored).
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split('+').next()?;
        let (main, pre) = match text.split_once('-') {
            Some((m, p)) => (m, Some(p)),
            None => (text, None),
        };
        let mut numbers = [0u64; 3];
        let mut parts = main.split('.');
        for n in &mut numbers {
            let part = parts.next()?;
            if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            *n = part.parse().ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(p) => {
                let ids: Vec<String> = p.split('.').map(str::to_string).collect();
                if ids.iter().any(|i| i.is_empty() || !i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
                    return None;
                }
                ids
            }
        };
        Some(Version { numbers, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        self.numbers.cmp(&other.numbers).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Equal,
            (true, false) => Greater, // 1.1.0 is newer than 1.1.0-beta
            (false, true) => Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&other.pre) {
                    let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                        (Ok(x), Ok(y)) => x.cmp(&y),
                        (Ok(_), Err(_)) => Less,
                        (Err(_), Ok(_)) => Greater,
                        (Err(_), Err(_)) => a.cmp(b),
                    };
                    if order != Equal {
                        return order;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Whether `candidate` is newer than `current`. Anything unreadable is not.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (Version::parse(candidate), Version::parse(current)) {
        (Some(c), Some(now)) => c > now,
        _ => false,
    }
}

// ---- What GitHub says ----

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// A newer Quiet Type that's out.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub version: String,
    /// What's new, shortened (shown as plain text, never as a page).
    pub notes: String,
    /// The release's page on GitHub.
    pub page: String,
    /// How to install it from here. `None`: only the page can be offered (no key built in,
    /// or no package for this system in this release).
    pub install: Option<Install>,
}

/// A checked package for this computer: its signature and the list's signature both passed.
#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub file: FileEntry,
    pub url: String,
    /// The package's own signature line, checked again once it is downloaded.
    pub signature: String,
}

/// Fetches `url` (at most `limit` bytes) for `examine`. Tests pass a stand-in.
pub type Fetch<'a> = &'a mut dyn FnMut(&str, u64) -> anyhow::Result<Vec<u8>>;

/// Looks at GitHub's description of the newest release and decides whether it is a newer
/// Quiet Type for this computer, checking every signature against `keys` (a signature must
/// fit one of them; with no keys, only the page is offered). `Ok(None)`: nothing newer.
/// An `Err` means something didn't check out, and nothing will be installed.
pub fn examine(release_json: &str, current: &str, platform: &str, keys: &[[u8; 32]], fetch: Fetch) -> anyhow::Result<Option<Offer>> {
    let release: Release = serde_json::from_str(release_json).map_err(|e| anyhow::anyhow!("GitHub's answer was unreadable: {e}"))?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let Some(version) = Version::parse(&release.tag_name) else { return Ok(None) };
    if !is_newer(&release.tag_name, current) {
        return Ok(None);
    }
    let shown = release.tag_name.trim().trim_start_matches('v').to_string();
    let page = if release.html_url.starts_with(PAGE_PREFIX) && crate::app::window::safe_link(&release.html_url) {
        release.html_url.clone()
    } else {
        RELEASES_PAGE.to_string()
    };
    let notes = summary(release.body.as_deref().unwrap_or(""));
    let install = if keys.is_empty() { None } else { installable(&release, &version, platform, keys, fetch)? };
    Ok(Some(Offer { version: shown, notes, page, install }))
}

/// The release's asset called `name`, only if it is fetched from Quiet Type's own releases.
fn asset<'r>(release: &'r Release, name: &str) -> anyhow::Result<&'r Asset> {
    let a = release.assets.iter().find(|a| a.name == name).ok_or_else(|| anyhow::anyhow!("the release has no {name}"))?;
    if !a.browser_download_url.starts_with(DOWNLOAD_PREFIX) {
        anyhow::bail!("{name} is not on Quiet Type's own release page");
    }
    Ok(a)
}

fn installable(release: &Release, version: &Version, platform: &str, keys: &[[u8; 32]], fetch: Fetch) -> anyhow::Result<Option<Install>> {
    // 1. The release list, and its signature.
    let list = asset(release, manifest::NAME)?;
    let list_sig = asset(release, &format!("{}.sig", manifest::NAME)).map_err(|_| anyhow::anyhow!("the release list has no signature"))?;
    let list_bytes = fetch(&list.browser_download_url, 64 * 1024)?;
    let list_sig = String::from_utf8(fetch(&list_sig.browser_download_url, 4 * 1024)?).unwrap_or_default();
    sign::verify_file(keys, manifest::NAME, &list_bytes, &list_sig)?;
    let list = Manifest::parse(&String::from_utf8_lossy(&list_bytes))?;
    // 2. The signed list must be for this very version (an old signed list can't be passed off as new).
    if Version::parse(&list.version).as_ref() != Some(version) {
        anyhow::bail!("the release list is for version {}, not {}", list.version, release.tag_name);
    }
    // 3. This computer's package, as the list describes it, and its own signature.
    let Some(file) = list.for_platform(platform) else { return Ok(None) };
    let package = asset(release, &file.name)?;
    if package.size != file.size {
        anyhow::bail!("{} is not the size the release list says", file.name);
    }
    let sig = asset(release, &format!("{}.sig", file.name)).map_err(|_| anyhow::anyhow!("{} has no signature", file.name))?;
    let signature = String::from_utf8(fetch(&sig.browser_download_url, 4 * 1024)?).unwrap_or_default();
    sign::verify_fingerprint(keys, &file.name, file.size, &file.sha256, &signature)?;
    Ok(Some(Install { file: file.clone(), url: package.browser_download_url.clone(), signature }))
}

/// The release notes, short: no markdown marks, at most 12 lines of 400 characters in all.
pub fn summary(body: &str) -> String {
    let mut out = Vec::new();
    let mut used = 0;
    for line in body.lines() {
        let line = line.trim().trim_start_matches(['#', '*', '-', '>']).trim().replace("**", "").replace('`', "");
        if line.is_empty() || line.starts_with("<!--") {
            continue;
        }
        let line: String = line.chars().take(400 - used.min(400)).collect();
        used += line.chars().count();
        out.push(line);
        if out.len() == 12 || used >= 400 {
            break;
        }
    }
    out.join("\n")
}

/// Whether a check is due: never checked, a day has passed, or the clock went backwards.
pub fn due(last: Option<i64>, now: i64) -> bool {
    last.is_none_or(|l| now - l >= DAY || l > now)
}

// ---- Asking GitHub ----

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn fetch_small(url: &str, limit: u64) -> anyhow::Result<Vec<u8>> {
    let mut response = agent().get(url).call()?;
    Ok(response.body_mut().with_config().limit(limit).read_to_vec()?)
}

/// One check, now: asks GitHub and examines the answer. Writes the privacy log first.
pub fn check_now(conn: &db::Connection) -> anyhow::Result<Option<Offer>> {
    repo::record_privacy(conn, "api.github.com", "update check", "newest Quiet Type version")?;
    let answer = agent()
        .get(LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .call();
    if reached(&answer) {
        let _ = repo::set_setting(conn, LAST_CHECK_SETTING, &json!(now()));
    }
    let mut response = answer?;
    let text = response.body_mut().with_config().limit(1 << 20).read_to_string()?;
    let mut logged = false;
    let mut fetch = |url: &str, limit: u64| {
        if !logged {
            let _ = repo::record_privacy(conn, "github.com", "update check", "signed release list");
            logged = true;
        }
        fetch_small(url, limit)
    };
    examine(&text, env!("CARGO_PKG_VERSION"), PLATFORM, &public_keys(), &mut fetch)
}

/// GitHub answered, even if only to say no: that was today's check. Offline (a laptop just
/// woken, say) nobody was asked, so the next hour may try again.
fn reached<T>(answer: &Result<T, ureq::Error>) -> bool {
    matches!(answer, Ok(_) | Err(ureq::Error::StatusCode(_)))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---- What the window shows ----

/// The newest update found, kept while Quiet Type runs.
static OFFER: Mutex<Option<Offer>> = Mutex::new(None);
/// What the window was last told about updates (sent again when it opens).
static SHOWN: Mutex<Option<Value>> = Mutex::new(None);
/// A check or an install is running: a second press waits for it.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Holds BUSY while a check or an install runs, and lets go of it even if the work panics.
struct Busy;

impl Busy {
    fn take() -> Option<Busy> {
        (!BUSY.swap(true, Ordering::SeqCst)).then_some(Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn tell(notify: &Notify, state: Value) {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(state.clone());
    notify(AppEvent::Update(state));
}

/// What the window should show now (null: nothing to say).
pub fn shown() -> Value {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(Value::Null)
}

fn offer_state(offer: &Offer) -> Value {
    json!({ "state": "available", "version": offer.version, "notes": offer.notes, "page": offer.page,
            "install": offer.install.is_some() })
}

/// The update found before Quiet Type was last closed, unless it is installed by now.
fn remembered(conn: &db::Connection, current: &str) -> Option<Value> {
    let state = repo::get_setting(conn, FOUND_SETTING).ok().flatten()?;
    is_newer(state["version"].as_str()?, current).then_some(state)
}

/// Whether automatic checks are on (the default).
pub fn auto_on(conn: &db::Connection) -> bool {
    repo::get_setting(conn, AUTO_SETTING).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true)
}

/// The daily check: a little after Quiet Type starts, then once an hour it looks whether a day
/// has passed since the last check. Off when you turn the switch off. Never shows a problem.
pub fn start_daily(notify: Notify) {
    let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
        if let Ok(conn) = db::open(&crate::paths::db_path()) {
            match remembered(&conn, env!("CARGO_PKG_VERSION")) {
                Some(state) => tell(&notify, state),
                None => drop(repo::forget_setting(&conn, FOUND_SETTING)),
            }
        }
        std::thread::sleep(Duration::from_secs(45));
        loop {
            if let Ok(conn) = db::open(&crate::paths::db_path()) {
                let last = repo::get_setting(&conn, LAST_CHECK_SETTING).ok().flatten().and_then(|v| v.as_i64());
                if auto_on(&conn) && due(last, now()) {
                    check(&notify, false);
                }
            }
            std::thread::sleep(Duration::from_secs(60 * 60));
        }
    });
}

/// "Check for updates" (by hand) or the daily check. By hand, every outcome is shown; the
/// daily check only speaks when there is something new.
pub fn check(notify: &Notify, by_hand: bool) {
    let Some(_busy) = Busy::take() else { return };
    if by_hand {
        tell(notify, json!({ "state": "checking" }));
    }
    let result = db::open(&crate::paths::db_path()).and_then(|conn| {
        let found = check_now(&conn)?;
        let _ = match &found {
            Some(offer) => repo::set_setting(&conn, FOUND_SETTING, &offer_state(offer)),
            None => repo::forget_setting(&conn, FOUND_SETTING),
        };
        Ok(found)
    });
    match result {
        Ok(Some(offer)) => {
            println!("Quiet Type {} is out{}.", offer.version, if offer.install.is_some() { " (signature checked)" } else { "" });
            tell(notify, offer_state(&offer));
            *OFFER.lock().unwrap_or_else(|e| e.into_inner()) = Some(offer);
        }
        Ok(None) => {
            if by_hand {
                tell(notify, json!({ "state": "current", "version": env!("CARGO_PKG_VERSION") }));
            }
        }
        Err(e) => {
            println!("Update check: {e:#}");
            if by_hand {
                tell(notify, json!({ "state": "failed", "detail": "Couldn't check for updates. Are you online? Try again later." }));
            }
        }
    }
}

/// The Update button: download, check, install, and (where it can) restart.
pub fn install(notify: &Notify) {
    let known = || OFFER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if known().is_none() {
        // Found before a restart: only its name was kept, so its signed list is fetched now.
        let mut state = shown();
        if !state["version"].is_string() {
            return;
        }
        state["state"] = json!("checking");
        tell(notify, state.clone());
        check(notify, false);
        if known().is_none() {
            state["state"] = json!("failed");
            state["detail"] = json!("Couldn't check for updates. Are you online? Try again later.");
            tell(notify, state);
            return;
        }
    }
    let Some(Offer { version, install: Some(package), page, .. }) = known() else { return };
    let Some(_busy) = Busy::take() else {
        // A check is still running: say so, rather than ignoring the press.
        tell(notify, json!({ "state": "failed", "detail": "Quiet Type is still checking for updates. Try again in a moment.",
                             "version": version, "page": page, "install": true }));
        return;
    };
    let result = fetch_package(&package, &version, notify).and_then(|path| launch(&path, &package.file.sha256));
    match result {
        Ok(Launched::Restarting) => {
            // A Mac and Linux: the new version is in place and waits for this one to close.
            wait_for_your_words(&version, notify);
            println!("Updating to Quiet Type {version}: closing so the new one can start.");
            tell(notify, json!({ "state": "restarting", "version": version }));
            std::thread::sleep(Duration::from_millis(600));
            notify(AppEvent::Menu(MenuChoice::Quit));
        }
        Ok(Launched::Manual { how, path }) => {
            crate::control::stay_open();
            let _ = crate::system::open(crate::system::Place::FileInFolder(&path));
            tell(notify, json!({ "state": "manual", "how": how, "path": path.display().to_string(), "version": version, "page": page }));
        }
        Err(e) => {
            crate::control::stay_open();
            println!("Update to {version} failed: {e:#}");
            tell(notify, json!({ "state": "failed", "detail": format!("The update didn't install: {e:#}"), "version": version, "page": page, "install": true }));
        }
    }
}

/// Waits until nothing you said is still being recorded, written out, typed or saved, and from
/// then on lets nothing new start: closing Quiet Type now loses no words.
fn wait_for_your_words(version: &str, notify: &Notify) {
    let mut told = false;
    while !crate::control::close_for_update() {
        if !told {
            println!("The update waits until you've finished speaking.");
            tell(notify, json!({ "state": "waiting", "version": version }));
            told = true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Downloads the package (carrying on from a broken download), then checks its fingerprint
/// and signature once more, just before it is used.
fn fetch_package(package: &Install, version: &str, notify: &Notify) -> anyhow::Result<PathBuf> {
    let conn = db::open(&crate::paths::db_path())?;
    repo::record_privacy(&conn, "github.com", "update download", version)?;
    let dir = crate::paths::data_dir().join("updates");
    tidy(&dir, &package.file.name);
    let mut shown = u64::MAX;
    let path = crate::download::download_file(&package.url, &dir, &package.file.name, package.file.size, &package.file.sha256, &mut |done, total| {
        let pct = done * 100 / total.max(1);
        if pct != shown {
            shown = pct;
            tell(notify, json!({ "state": "downloading", "done": done, "total": total, "version": version }));
        }
    })?;
    // Windows' installer closes Quiet Type by itself, so the wait comes before it starts (and
    // before the last check of the file, which belongs right before its use).
    if cfg!(windows) {
        wait_for_your_words(version, notify);
    }
    tell(notify, json!({ "state": "installing", "version": version }));
    crate::download::verify(&path, &package.file.sha256)?;
    let keys = public_keys();
    anyhow::ensure!(!keys.is_empty(), "this copy of Quiet Type has no update key");
    sign::verify_fingerprint(&keys, &package.file.name, package.file.size, &package.file.sha256, &package.signature)?;
    Ok(path)
}

/// Removes older downloaded updates, keeping `keep` (and its half-downloaded part).
fn tidy(dir: &Path, keep: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name != keep && name != format!("{keep}.part") && e.path().is_file() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// What happened after the package was checked.
#[cfg_attr(windows, allow(dead_code))] // Windows always installs; the others may not
enum Launched {
    /// The new version is being put in place and will open by itself.
    Restarting,
    /// It can't be put in place from here: the checked file is shown, with words on what to do.
    Manual { how: &'static str, path: PathBuf },
}

/// Windows: the installer, silently. It closes Quiet Type, replaces it and opens the new one
/// (`/RELAUNCH=1`, see installer/quiet-type.iss).
#[cfg(windows)]
fn launch(path: &Path, _sha256: &str) -> anyhow::Result<Launched> {
    let mut child = std::process::Command::new(path)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"])
        .spawn()
        .map_err(|e| anyhow::anyhow!("couldn't start the installer: {e}"))?;
    // An installer stopped at once (by antivirus, say) must not leave you with Quiet Type closed
    // and nothing installed: only report "restarting" once it has kept running for a moment.
    std::thread::sleep(Duration::from_secs(2));
    if let Some(status) = child.try_wait()? {
        if !status.success() {
            anyhow::bail!("the installer stopped straight away ({status})");
        }
    }
    Ok(Launched::Restarting)
}

/// A Mac: copy the new app out of the disk image next to the one running, then, once Quiet
/// Type has closed, swap them and open the new one. If the app can't be replaced from here
/// (it runs from the disk image, a read-only place, or macOS's "translocation"), the checked
/// disk image is shown instead.
#[cfg(target_os = "macos")]
fn launch(path: &Path, _sha256: &str) -> anyhow::Result<Launched> {
    use std::process::Command;
    let manual = || Ok(Launched::Manual { how: "mac", path: path.to_path_buf() });
    let exe = std::env::current_exe()?;
    // .../Quiet Type.app/Contents/MacOS/mello
    let Some(app) = exe.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app")) else { return manual() };
    let Some(folder) = app.parent() else { return manual() };
    if app.to_string_lossy().contains("/AppTranslocation/") || app.starts_with("/Volumes") {
        return manual();
    }
    let staged = folder.join(".Quiet Type update.app");
    let old = folder.join(".Quiet Type old.app");
    let _ = std::fs::remove_dir_all(&staged);
    let mount = std::env::temp_dir().join(format!("quiet-type-update-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&mount);
    let attached = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
        .arg(&mount)
        .arg(path)
        .status()?;
    if !attached.success() {
        anyhow::bail!("couldn't open the disk image");
    }
    let copied = Command::new("/usr/bin/ditto").arg(mount.join("Quiet Type.app")).arg(&staged).status();
    let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-quiet"]).arg(&mount).status();
    let _ = std::fs::remove_dir(&mount);
    if !copied.is_ok_and(|s| s.success()) || !staged.join("Contents/MacOS/mello").exists() {
        let _ = std::fs::remove_dir_all(&staged);
        return manual(); // most likely the Applications folder isn't writable for this user
    }
    // Waits for this Quiet Type to close, swaps the apps (putting the old one back if the swap
    // fails half way), and opens whichever is in place.
    const SWAP: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$4"
if mv "$2" "$4"; then
  if mv "$3" "$2"; then rm -rf "$4"; else mv "$4" "$2"; rm -rf "$3"; fi
else
  rm -rf "$3"
fi
open "$2""#;
    Command::new("/bin/sh")
        .args(["-c", SWAP, "quiet-type-update"])
        .arg(std::process::id().to_string())
        .arg(app)
        .arg(&staged)
        .arg(&old)
        .spawn()?;
    Ok(Launched::Restarting)
}

/// Linux: the .deb, installed by the system's package tool after it asks for your password
/// (pkexec). Quiet Type then closes and the new one opens. Without pkexec, or if Quiet Type
/// wasn't installed from the .deb, the checked file is shown to double-click.
#[cfg(target_os = "linux")]
fn launch(path: &Path, sha256: &str) -> anyhow::Result<Launched> {
    use std::process::Command;
    const INSTALLED: &str = "/opt/quiet-type/quiet-type";
    let manual = Ok(Launched::Manual { how: "linux", path: path.to_path_buf() });
    let from_deb = std::env::current_exe().is_ok_and(|e| e == Path::new(INSTALLED));
    let pkexec = ["/usr/bin/pkexec", "/bin/pkexec"].into_iter().find(|p| Path::new(p).exists());
    let apt = ["/usr/bin/apt-get", "/bin/apt-get"].into_iter().find(|p| Path::new(p).exists());
    let (true, Some(pkexec), Some(apt)) = (from_deb, pkexec, apt) else { return manual };
    // As root: copy the package into a folder only root can write, check its fingerprint
    // there against the signed one, and install that copy. So nothing can swap the file
    // between Quiet Type's check and the install.
    const INSTALL: &str = r#"set -e
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cp "$1" "$dir/quiet-type.deb"
echo "$2  $dir/quiet-type.deb" | sha256sum -c --status || exit 3
"$3" install -y --no-install-recommends "$dir/quiet-type.deb""#;
    let status = Command::new(pkexec)
        .args(["/bin/sh", "-c", INSTALL, "quiet-type-update"])
        .arg(path)
        .arg(sha256)
        .arg(apt)
        .status()?;
    match status.code() {
        Some(0) => {}
        // 126: the password window was closed; 127: not allowed. Nothing changed.
        Some(126) | Some(127) => anyhow::bail!("it needs your password to install; nothing was changed"),
        Some(3) => anyhow::bail!("the package changed after it was checked; nothing was installed"),
        _ => return manual,
    }
    Command::new("/bin/sh")
        .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\" --open", "quiet-type-update"])
        .arg(std::process::id().to_string())
        .arg(INSTALLED)
        .spawn()?;
    Ok(Launched::Restarting)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_found_update_is_remembered_until_it_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let conn = db::open(&dir.path().join("t.db")).unwrap();
        assert_eq!(remembered(&conn, "1.2.1"), None);
        let state = json!({ "state": "available", "version": "1.2.2", "install": true });
        repo::set_setting(&conn, FOUND_SETTING, &state).unwrap();
        assert_eq!(remembered(&conn, "1.2.1"), Some(state));
        assert_eq!(remembered(&conn, "1.2.2"), None, "installed by now");
        repo::set_setting(&conn, FOUND_SETTING, &json!("odd")).unwrap();
        assert_eq!(remembered(&conn, "1.2.1"), None);
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(is_newer("1.1.0", "1.0.1"));
        assert!(is_newer("v1.1.1", "1.1.0"));
        assert!(is_newer("1.10.0", "1.9.9"), "numbers, not text");
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.1.0", "1.1.0"), "the same is not newer");
        assert!(!is_newer("1.0.9", "1.1.0"), "older is not newer");
        assert!(is_newer("1.1.0", "1.1.0-beta.2"));
        assert!(!is_newer("1.1.0-beta.2", "1.1.0"));
        assert!(is_newer("1.1.0-beta.10", "1.1.0-beta.2"));
        assert!(is_newer("1.1.0-rc.1", "1.1.0-beta.9"));
        assert!(is_newer("1.1.0-beta.1", "1.1.0-beta"));
        assert!(is_newer("1.1.0+build7", "1.0.0"));
        for nonsense in ["", "1", "1.1", "1.1.x", "1.1.1.1", "v", "one.two.three", "1.1.1-", "1.-1.0", "1.1.1-a..b"] {
            assert!(Version::parse(nonsense).is_none(), "{nonsense:?}");
            assert!(!is_newer(nonsense, "0.0.1"), "{nonsense:?}");
        }
    }

    #[test]
    fn a_check_is_due_once_a_day() {
        assert!(due(None, 1000));
        assert!(!due(Some(1000), 1000 + DAY - 1));
        assert!(due(Some(1000), 1000 + DAY));
        assert!(due(Some(5000), 1000), "the clock went back: check");
    }

    #[test]
    fn notes_are_shortened_to_plain_lines() {
        let body = "## What's Changed\n* **Mac and Linux** by @someone in #10\n\n<!-- hidden -->\n- `fix` the pill\n";
        assert_eq!(summary(body), "What's Changed\nMac and Linux by @someone in #10\nfix the pill");
        assert_eq!(summary(&"word ".repeat(500)).chars().count(), 400);
        assert_eq!(summary(&"line\n".repeat(50)).lines().count(), 12);
    }

    // ---- A pretend release, signed with a key made here ----

    const DL: &str = "https://github.com/musahyderr/quiettype/releases/download/v1.1.1/";

    struct Fake {
        key: sign::SecretKey,
        files: HashMap<String, Vec<u8>>,
        version: String,
    }

    impl Fake {
        fn new(version: &str) -> Fake {
            let key = sign::SecretKey::generate().unwrap();
            let mut f = Fake { key, files: HashMap::new(), version: version.into() };
            f.add(&format!("QuietType-{version}-x64-setup.exe"), b"windows installer".to_vec());
            f.add(&format!("quiet-type_{version}_amd64.deb"), b"debian package".to_vec());
            f.sign_list(version);
            f
        }

        fn add(&mut self, name: &str, bytes: Vec<u8>) {
            self.files.insert(format!("{name}.sig"), self.key.sign_file(name, &bytes).into_bytes());
            self.files.insert(name.into(), bytes);
        }

        /// Writes and signs the release list, saying it is for `version`.
        fn sign_list(&mut self, version: &str) {
            let mut packages: Vec<_> = self
                .files
                .iter()
                .filter(|(n, _)| manifest::platform_of(n).is_some())
                .map(|(n, b)| (n.clone(), b.len() as u64, sign::sha256_hex(b)))
                .collect();
            packages.sort();
            let list = Manifest::build(version, &packages).unwrap();
            self.add(manifest::NAME, list.to_text().into_bytes());
        }

        fn release_json(&self) -> String {
            let assets: Vec<_> = self
                .files
                .iter()
                .map(|(n, b)| json!({ "name": n, "size": b.len(), "browser_download_url": format!("{DL}{n}") }))
                .collect();
            json!({ "tag_name": format!("v{}", self.version), "body": "## Notes\n* new", "draft": false, "prerelease": false,
                    "html_url": format!("https://github.com/musahyderr/quiettype/releases/tag/v{}", self.version), "assets": assets })
            .to_string()
        }

        fn examine(&self, current: &str, platform: &str) -> anyhow::Result<Option<Offer>> {
            self.examine_with(current, platform, &self.key.public())
        }

        fn examine_with(&self, current: &str, platform: &str, key: &[u8; 32]) -> anyhow::Result<Option<Offer>> {
            let files = self.files.clone();
            let mut fetch = |url: &str, limit: u64| -> anyhow::Result<Vec<u8>> {
                let name = url.strip_prefix(DL).ok_or_else(|| anyhow::anyhow!("asked for {url}"))?;
                let bytes = files.get(name).cloned().ok_or_else(|| anyhow::anyhow!("404 {name}"))?;
                anyhow::ensure!(bytes.len() as u64 <= limit, "too big");
                Ok(bytes)
            };
            examine(&self.release_json(), current, platform, &[*key], &mut fetch)
        }
    }

    #[test]
    fn a_signed_newer_release_is_offered_with_its_checked_package() {
        let fake = Fake::new("1.1.1");
        let offer = fake.examine("1.1.0", "windows-x64").unwrap().expect("an update");
        assert_eq!(offer.version, "1.1.1");
        assert_eq!(offer.notes, "Notes\nnew");
        assert_eq!(offer.page, "https://github.com/musahyderr/quiettype/releases/tag/v1.1.1");
        let install = offer.install.expect("installable");
        assert_eq!(install.file.name, "QuietType-1.1.1-x64-setup.exe");
        assert_eq!(install.url, format!("{DL}QuietType-1.1.1-x64-setup.exe"));
        assert_eq!(install.file.sha256, sign::sha256_hex(b"windows installer"));
        // Linux gets its own package; a Mac (no package in this release) gets the page only.
        assert_eq!(fake.examine("1.1.0", "linux-x64-deb").unwrap().unwrap().install.unwrap().file.name, "quiet-type_1.1.1_amd64.deb");
        assert!(fake.examine("1.1.0", "mac-arm64").unwrap().unwrap().install.is_none());
    }

    #[test]
    fn the_same_or_an_older_version_is_not_offered() {
        let fake = Fake::new("1.1.1");
        assert_eq!(fake.examine("1.1.1", "windows-x64").unwrap(), None);
        assert_eq!(fake.examine("1.2.0", "windows-x64").unwrap(), None);
    }

    #[test]
    fn an_old_signed_list_cannot_pass_for_a_new_release() {
        // A correctly signed 1.1.0 list in a release tagged 1.1.1 (a "replay"): refused.
        let mut fake = Fake::new("1.1.1");
        fake.sign_list("1.1.0");
        let err = fake.examine("1.0.1", "windows-x64").unwrap_err();
        assert!(err.to_string().contains("version"), "{err}");
    }

    #[test]
    fn a_tampered_package_is_refused() {
        let mut fake = Fake::new("1.1.1");
        // The installer is swapped after signing (the list keeps the real fingerprint).
        fake.files.insert("QuietType-1.1.1-x64-setup.exe".into(), b"windows installeR".to_vec());
        // Same size, so only its fingerprint can tell. The download is checked against the
        // signed list's fingerprint (download_file), never against anything GitHub says.
        let install = fake.examine("1.1.0", "windows-x64").unwrap().unwrap().install.unwrap();
        assert_eq!(install.file.sha256, sign::sha256_hex(b"windows installer"));
        let dir = tempfile::tempdir().unwrap();
        let swapped = dir.path().join("QuietType-1.1.1-x64-setup.exe");
        std::fs::write(&swapped, b"windows installeR").unwrap();
        assert!(crate::download::verify(&swapped, &install.file.sha256).is_err());
        // A package of another size is caught before any download.
        fake.files.insert("QuietType-1.1.1-x64-setup.exe".into(), b"a bigger windows installer".to_vec());
        assert!(fake.examine("1.1.0", "windows-x64").is_err());
    }

    #[test]
    fn a_tampered_list_is_refused() {
        let mut fake = Fake::new("1.1.1");
        let text = String::from_utf8(fake.files[manifest::NAME].clone()).unwrap();
        let evil = text.replace(&sign::sha256_hex(b"windows installer"), &sign::sha256_hex(b"evil installer"));
        fake.files.insert(manifest::NAME.into(), evil.into_bytes());
        let err = fake.examine("1.1.0", "windows-x64").unwrap_err();
        assert!(err.to_string().contains("doesn't match"), "{err}");
    }

    #[test]
    fn a_release_signed_with_another_key_is_refused() {
        let fake = Fake::new("1.1.1");
        let ours = sign::SecretKey::generate().unwrap();
        let err = fake.examine_with("1.1.0", "windows-x64", &ours.public()).unwrap_err();
        assert!(err.to_string().contains("different key"), "{err}");
    }

    #[test]
    fn a_release_signed_with_the_spare_key_is_accepted() {
        // The main key is lost; the release was signed with the spare, which is on the list.
        let fake = Fake::new("1.1.1");
        let main = sign::SecretKey::generate().unwrap();
        let mut fetch = |url: &str, limit: u64| -> anyhow::Result<Vec<u8>> {
            let name = url.strip_prefix(DL).unwrap();
            let bytes = fake.files.get(name).cloned().ok_or_else(|| anyhow::anyhow!("404 {name}"))?;
            anyhow::ensure!(bytes.len() as u64 <= limit, "too big");
            Ok(bytes)
        };
        let trusted = [main.public(), fake.key.public()];
        let offer = examine(&fake.release_json(), "1.1.0", "windows-x64", &trusted, &mut fetch).unwrap().unwrap();
        assert!(offer.install.is_some());
        // A key on nobody's list is still refused.
        let stranger = sign::SecretKey::generate().unwrap();
        assert!(examine(&fake.release_json(), "1.1.0", "windows-x64", &[main.public(), stranger.public()], &mut fetch).is_err());
    }

    #[test]
    fn a_key_list_of_none_means_no_installs() {
        let keys = sign::parse_keys("none\n").unwrap();
        assert!(keys.is_empty());
        let fake = Fake::new("1.1.1");
        let mut fetch = |url: &str, _: u64| -> anyhow::Result<Vec<u8>> { panic!("fetched {url}") };
        let offer = examine(&fake.release_json(), "1.1.0", "windows-x64", &keys, &mut fetch).unwrap().unwrap();
        assert!(offer.install.is_none(), "only the page is offered");
    }

    #[test]
    fn missing_signatures_are_refused() {
        let mut fake = Fake::new("1.1.1");
        fake.files.remove("QuietType-1.1.1-x64-setup.exe.sig");
        assert!(fake.examine("1.1.0", "windows-x64").unwrap_err().to_string().contains("no signature"));
        let mut fake = Fake::new("1.1.1");
        fake.files.remove(&format!("{}.sig", manifest::NAME));
        assert!(fake.examine("1.1.0", "windows-x64").unwrap_err().to_string().contains("no signature"));
        let mut fake = Fake::new("1.1.1");
        fake.files.remove(manifest::NAME);
        assert!(fake.examine("1.1.0", "windows-x64").is_err());
    }

    #[test]
    fn files_from_elsewhere_are_never_fetched() {
        let fake = Fake::new("1.1.1");
        let json = fake.release_json().replace("https://github.com/musahyderr/quiettype/releases/download/", "https://evil.example/");
        let mut fetch = |url: &str, _: u64| -> anyhow::Result<Vec<u8>> { panic!("fetched {url}") };
        let err = examine(&json, "1.1.0", "windows-x64", &[fake.key.public()], &mut fetch).unwrap_err();
        assert!(err.to_string().contains("own release page"), "{err}");
    }

    #[test]
    fn without_a_key_only_the_page_is_offered() {
        let fake = Fake::new("1.1.1");
        let mut fetch = |url: &str, _: u64| -> anyhow::Result<Vec<u8>> { panic!("fetched {url}") };
        let offer = examine(&fake.release_json(), "1.1.0", "windows-x64", &[], &mut fetch).unwrap().unwrap();
        assert!(offer.install.is_none());
    }

    #[test]
    fn github_answers_are_read_carefully() {
        let mut never = |url: &str, _: u64| -> anyhow::Result<Vec<u8>> { panic!("fetched {url}") };
        let key = sign::SecretKey::generate().unwrap().public();
        // Drafts, test versions and unreadable tags are not offered.
        for json in [
            r#"{"tag_name":"v9.0.0","draft":true,"assets":[]}"#,
            r#"{"tag_name":"v9.0.0","prerelease":true,"assets":[]}"#,
            r#"{"tag_name":"nightly","assets":[]}"#,
        ] {
            assert_eq!(examine(json, "1.0.0", "windows-x64", &[key], &mut never).unwrap(), None, "{json}");
        }
        assert!(examine("not json", "1.0.0", "windows-x64", &[key], &mut never).is_err());
        // A page address that isn't Quiet Type's falls back to the releases page.
        let json = r#"{"tag_name":"v9.0.0","html_url":"https://evil.example/","assets":[]}"#;
        let offer = examine(json, "1.0.0", "windows-x64", &[], &mut never).unwrap().unwrap();
        assert_eq!(offer.page, RELEASES_PAGE);
        // Extra fields GitHub adds are fine; a missing body is fine.
        let json = r#"{"tag_name":"v9.0.0","id":1,"author":{"login":"x"},"assets":[]}"#;
        assert_eq!(examine(json, "1.0.0", "windows-x64", &[], &mut never).unwrap().unwrap().notes, "");
    }

    #[test]
    fn the_built_in_key_is_readable_or_none() {
        assert!(sign::parse_keys(PUBLIC_KEYS).is_some(), "src/update/update-key.pub: one key (64 hex characters) per line, or \"none\"");
    }
}

/// Real-internet check, off by default so normal test runs stay offline.
/// Run with:  $env:MELLO_NET_TESTS=1; cargo test real_update_check -- --ignored
#[cfg(test)]
mod net_tests {
    use super::*;

    #[test]
    fn a_refusal_counts_as_todays_check_but_being_offline_does_not() {
        assert!(reached(&Ok(())));
        assert!(reached::<()>(&Err(ureq::Error::StatusCode(403))));
        assert!(!reached::<()>(&Err(ureq::Error::HostNotFound)));
    }

    #[test]
    #[ignore = "uses the internet; set MELLO_NET_TESTS=1"]
    fn real_update_check_reads_github() {
        if std::env::var("MELLO_NET_TESTS").as_deref() != Ok("1") {
            return; // offline guard
        }
        let mut response = agent().get(LATEST_URL).header("Accept", "application/vnd.github+json").call().unwrap();
        let text = response.body_mut().with_config().limit(1 << 20).read_to_string().unwrap();
        // As if this were a very old Quiet Type: the newest release must read as newer. Older
        // releases have no signed list, so with a key it may refuse; without one it offers the page.
        let mut fetch = |url: &str, limit: u64| fetch_small(url, limit);
        let offer = examine(&text, "0.0.1", PLATFORM, &[], &mut fetch).unwrap().expect("a release newer than 0.0.1");
        assert!(Version::parse(&offer.version).is_some());
        assert!(offer.page.starts_with(PAGE_PREFIX) || offer.page == RELEASES_PAGE);
    }
}
