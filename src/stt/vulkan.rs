//! Keeps the graphics-card build of mello starting on PCs that have no Vulkan.
//!
//! The `gpu` build of whisper.cpp needs one function, `vkGetInstanceProcAddr`, from
//! `vulkan-1.dll`. That file comes with graphics drivers, so almost every PC has it, but not all.
//! Normally Windows loads it before mello even starts, and if it is missing mello can't open.
//!
//! So the build script makes the file "delay-loaded": Windows loads it the first time it is
//! needed, and asks our hook below first. The hook:
//! - loads the real file only from Windows' own System32 folder (never a stray copy elsewhere);
//! - if it isn't there, or `MELLO_DEVICE=cpu` says to keep away from the card, hands over a
//!   stand-in that answers "no Vulkan here". whisper.cpp then quietly carries on with the
//!   processor, instead of mello crashing.
//!
//! `MELLO_DEVICE=cpu` matters for broken drivers too: with it, mello never touches the card at all.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::w;

use super::{Device, device_override};

/// Windows' notice codes for delay-loading (from `delayimp.h`).
const PRE_LOAD_LIBRARY: u32 = 1;
const PRE_GET_PROC_ADDRESS: u32 = 2;

/// Vulkan's "it couldn't start" answer (`VK_ERROR_INITIALIZATION_FAILED`).
const VK_ERROR_INITIALIZATION_FAILED: i32 = -3;

/// What Windows tells the hook (`DelayLoadInfo` in `delayimp.h`). Only some fields are read.
#[repr(C)]
pub struct DelayLoadInfo {
    cb: u32,
    pidd: *const c_void,
    ppfn: *mut c_void,
    sz_dll: *const c_char,
    import_by_name: i32,
    sz_proc_name: *const c_char,
    hmod_cur: *mut c_void,
    pfn_cur: *const c_void,
    last_error: u32,
}

type Hook = unsafe extern "system" fn(u32, *const DelayLoadInfo) -> *const c_void;

/// Windows' delay-load helper calls this before loading any delay-loaded DLL. The name is
/// fixed by Windows; defining it replaces the empty default in `delayimp.lib`.
#[unsafe(no_mangle)]
pub static __pfnDliNotifyHook2: Option<Hook> = Some(on_delay_load);

/// The real `vulkan-1.dll` from System32, or `None` if there isn't one (or `MELLO_DEVICE=cpu`).
fn real_vulkan() -> Option<HMODULE> {
    static FOUND: OnceLock<Option<usize>> = OnceLock::new();
    // Keeps the hook in the program: without a use, the linker could drop it.
    std::hint::black_box(&__pfnDliNotifyHook2);
    let found = FOUND.get_or_init(|| {
        if device_override() == Some(Device::Cpu) {
            return None;
        }
        let module = unsafe { LoadLibraryExW(w!("vulkan-1.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        module.ok().map(|m| m.0 as usize)
    });
    found.map(|m| HMODULE(m as *mut c_void))
}

/// Can mello use Vulkan at all on this PC right now?
pub fn ready() -> bool {
    real_vulkan().is_some()
}

/// Is `name` (from Windows, any letter case) the Vulkan DLL?
fn is_vulkan_dll(name: &CStr) -> bool {
    name.to_bytes().eq_ignore_ascii_case(b"vulkan-1.dll")
}

unsafe extern "system" fn on_delay_load(notice: u32, info: *const DelayLoadInfo) -> *const c_void {
    let Some(info) = (unsafe { info.as_ref() }) else { return std::ptr::null() };
    if info.sz_dll.is_null() || !is_vulkan_dll(unsafe { CStr::from_ptr(info.sz_dll) }) {
        return std::ptr::null(); // Not ours (e.g. sherpa-onnx): Windows' normal handling.
    }
    match (notice, real_vulkan()) {
        (PRE_LOAD_LIBRARY, Some(module)) => module.0 as *const c_void,
        // No Vulkan: any loaded module will do as a placeholder, since the next step never
        // looks inside it. mello's own program file is always loaded.
        (PRE_LOAD_LIBRARY, None) => unsafe { GetModuleHandleW(None) }.map_or(std::ptr::null(), |m| m.0 as *const c_void),
        (PRE_GET_PROC_ADDRESS, None) => no_vulkan_get_proc as *const c_void,
        _ => std::ptr::null(),
    }
}

/// Stand-in for `vkGetInstanceProcAddr`. whisper.cpp first asks it for
/// `vkEnumerateInstanceVersion`; we give one that says Vulkan couldn't start, which
/// whisper.cpp catches and then skips the card. Anything else: "not found".
unsafe extern "system" fn no_vulkan_get_proc(_instance: *const c_void, name: *const c_char) -> *const c_void {
    if !name.is_null() && unsafe { CStr::from_ptr(name) } == c"vkEnumerateInstanceVersion" {
        no_vulkan_version as *const c_void
    } else {
        std::ptr::null()
    }
}

unsafe extern "system" fn no_vulkan_version(_version: *mut u32) -> i32 {
    VK_ERROR_INITIALIZATION_FAILED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_the_vulkan_dll_in_any_case() {
        assert!(is_vulkan_dll(c"vulkan-1.dll"));
        assert!(is_vulkan_dll(c"VULKAN-1.DLL"));
        assert!(!is_vulkan_dll(c"sherpa-onnx-c-api.dll"));
        assert!(!is_vulkan_dll(c"vulkan-1.dll.bak"));
    }

    #[test]
    fn stand_in_says_vulkan_could_not_start() {
        let found = unsafe { no_vulkan_get_proc(std::ptr::null(), c"vkEnumerateInstanceVersion".as_ptr()) };
        assert!(!found.is_null());
        let version: unsafe extern "system" fn(*mut u32) -> i32 = unsafe { std::mem::transmute(found) };
        let mut v = 0u32;
        assert_eq!(unsafe { version(&mut v) }, VK_ERROR_INITIALIZATION_FAILED);
        // Anything else it is asked for is "not found".
        assert!(unsafe { no_vulkan_get_proc(std::ptr::null(), c"vkCreateInstance".as_ptr()) }.is_null());
        assert!(unsafe { no_vulkan_get_proc(std::ptr::null(), std::ptr::null()) }.is_null());
    }

    #[test]
    fn other_dlls_get_windows_normal_handling() {
        let info = DelayLoadInfo {
            cb: std::mem::size_of::<DelayLoadInfo>() as u32,
            pidd: std::ptr::null(),
            ppfn: std::ptr::null_mut(),
            sz_dll: c"sherpa-onnx-c-api.dll".as_ptr(),
            import_by_name: 1,
            sz_proc_name: c"anything".as_ptr(),
            hmod_cur: std::ptr::null_mut(),
            pfn_cur: std::ptr::null(),
            last_error: 0,
        };
        for notice in [PRE_LOAD_LIBRARY, PRE_GET_PROC_ADDRESS] {
            assert!(unsafe { on_delay_load(notice, &info) }.is_null());
        }
    }
}
