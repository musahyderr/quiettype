//! Makes sure only one copy of mello runs at a time. Two copies would both hear the
//! hotkey and both type your words (we saw this happen with the demos).

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::core::HSTRING;

/// What the running copy is known by. A copy with its own data folder (`MELLO_DATA_DIR`: a
/// preview, say) counts separately, so it can be tried beside the installed one.
pub fn name() -> String {
    name_for(std::env::var_os("MELLO_DATA_DIR").as_deref())
}

fn name_for(data_dir: Option<&std::ffi::OsStr>) -> String {
    match data_dir {
        None => "mello-single-instance".into(),
        Some(dir) => {
            let hash = crate::download::hex(&<sha2::Sha256 as sha2::Digest>::digest(dir.to_string_lossy().to_lowercase().as_bytes()));
            format!("mello-single-instance-{}", &hash[..16])
        }
    }
}

/// While this is alive, this copy of mello is "the" copy. Dropping it frees the claim.
#[cfg(windows)]
pub struct InstanceGuard(HANDLE);

#[cfg(windows)]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: we own this handle and close it exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// SAFETY: a mutex handle may be closed from any thread.
#[cfg(windows)]
unsafe impl Send for InstanceGuard {}

/// Tries to become the only running copy. `Ok(None)` means another copy already is.
///
/// Uses a named Windows mutex: a name every copy of mello asks for. The first gets it;
/// later ones are told "that name already exists".
#[cfg(windows)]
pub fn claim(name: &str) -> anyhow::Result<Option<InstanceGuard>> {
    let full = HSTRING::from(format!("Local\\{name}"));
    // SAFETY: plain Win32 call; we check the result and the last error right after.
    let handle = unsafe { CreateMutexW(None, false, &full) }?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Ok(None);
    }
    Ok(Some(InstanceGuard(handle)))
}

/// While this is alive, this copy of mello is "the" copy. Dropping it (closing the file)
/// frees the claim; so does the program ending, even by a crash.
#[cfg(not(windows))]
pub struct InstanceGuard(#[allow(dead_code)] std::fs::File);

/// Tries to become the only running copy. `Ok(None)` means another copy already is.
///
/// On a Mac and Linux: a lock on a small file of yours in the temporary folder. The first
/// copy gets the lock; later ones are refused it.
#[cfg(not(windows))]
pub fn claim(name: &str) -> anyhow::Result<Option<InstanceGuard>> {
    let user = std::env::var("USER").unwrap_or_default();
    let path = std::env::temp_dir().join(format!("{name}-{user}.lock"));
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(InstanceGuard(file))),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

// ---- Asking the running copy to open its window ----
// Opening Quiet Type from the Start menu while it already waits by the clock starts a second
// copy. That copy can't run (see above), so it asks the first one to show its window, then quits.

/// Starts a thread in the running copy that calls `open` whenever another copy asks.
#[cfg(windows)]
pub fn listen_for_open(name: &str, open: impl Fn() + Send + 'static) -> anyhow::Result<()> {
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    let full = HSTRING::from(format!("Local\\{name}-open"));
    // SAFETY: plain Win32 call: an auto-reset event, unsignalled, that other copies can open by name.
    let event = unsafe { CreateEventW(None, false, false, &full) }?;
    let event = event.0 as usize; // a handle is just a number; this lets the thread own it
    std::thread::Builder::new().name("open-requests".into()).spawn(move || loop {
        // SAFETY: the handle stays open for the life of the program (it is never closed).
        let r = unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) };
        if r != WAIT_OBJECT_0 {
            return;
        }
        open();
    })?;
    Ok(())
}

/// Asks the running copy to show its window. `true` if it was asked.
#[cfg(windows)]
pub fn ask_to_open(name: &str) -> bool {
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    let full = HSTRING::from(format!("Local\\{name}-open"));
    // SAFETY: plain Win32 calls; the handle is closed before returning.
    unsafe {
        // Windows only lets a program bring itself to the front if the one the person just
        // started passes that right on.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &full) else { return false };
        let ok = SetEvent(event).is_ok();
        let _ = CloseHandle(event);
        ok
    }
}

#[cfg(not(windows))]
fn open_socket(name: &str) -> std::path::PathBuf {
    let user = std::env::var("USER").unwrap_or_default();
    std::env::temp_dir().join(format!("{name}-{user}.sock"))
}

/// Starts a thread in the running copy that calls `open` whenever another copy asks.
#[cfg(not(windows))]
pub fn listen_for_open(name: &str, open: impl Fn() + Send + 'static) -> anyhow::Result<()> {
    let path = open_socket(name);
    // Only the copy holding the lock gets here, so an old socket file is left from a crash.
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path)?;
    std::thread::Builder::new().name("open-requests".into()).spawn(move || {
        for stream in listener.incoming() {
            if stream.is_ok() {
                open();
            }
        }
    })?;
    Ok(())
}

/// Asks the running copy to show its window. `true` if it was asked.
#[cfg(not(windows))]
pub fn ask_to_open(name: &str) -> bool {
    std::os::unix::net::UnixStream::connect(open_socket(name)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_with_its_own_folder_is_a_separate_copy() {
        assert_eq!(name_for(None), "mello-single-instance", "the installed app keeps its name");
        let a = name_for(Some(r"C:\one".as_ref()));
        assert_ne!(a, name_for(None));
        assert_ne!(a, name_for(Some(r"C:\two".as_ref())));
        assert_eq!(a, name_for(Some(r"c:\ONE".as_ref())));
    }

    #[test]
    fn second_claim_is_refused_until_first_is_dropped() {
        let name = format!("mello-test-{}", std::process::id());
        let first = claim(&name).unwrap();
        assert!(first.is_some(), "first copy gets the lock");
        assert!(claim(&name).unwrap().is_none(), "second copy is refused");
        drop(first);
        assert!(claim(&name).unwrap().is_some(), "free again once the first copy exits");
    }

    #[test]
    fn a_second_copy_can_ask_the_first_to_open() {
        let name = format!("mello-open-test-{}", std::process::id());
        assert!(!ask_to_open(&name), "nobody is listening yet");
        let (tx, rx) = std::sync::mpsc::channel();
        listen_for_open(&name, move || { let _ = tx.send(()); }).unwrap();
        assert!(ask_to_open(&name));
        rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the first copy heard it");
    }
}
