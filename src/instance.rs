//! Makes sure only one copy of mello runs at a time. Two copies would both hear the
//! hotkey and both type your words (we saw this happen with the demos).

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::core::HSTRING;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_claim_is_refused_until_first_is_dropped() {
        let name = format!("mello-test-{}", std::process::id());
        let first = claim(&name).unwrap();
        assert!(first.is_some(), "first copy gets the lock");
        assert!(claim(&name).unwrap().is_none(), "second copy is refused");
        drop(first);
        assert!(claim(&name).unwrap().is_some(), "free again once the first copy exits");
    }
}
