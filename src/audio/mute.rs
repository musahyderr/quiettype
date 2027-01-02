//! Asks Windows about the microphone mello listens to: whether it is muted, and how far up
//! its level is set. A muted mic records pure silence, which looks like "mello is broken"
//! unless we say what's going on; a level set low makes the voice quiet.
//!
//! The microphone is found by its name, the same name the picker shows (Windows calls it
//! the "friendly name", e.g. "Microphone Array (Realtek(R) Audio)"). No name means Windows'
//! default microphone.
//!
//! A Mac and Linux don't let apps change the microphone's level this way, so there the level
//! is "unknown" and the window hides its slider; muting can't be told apart from silence.

#[cfg(windows)]
use anyhow::Context;
#[cfg(windows)]
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
#[cfg(windows)]
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
#[cfg(windows)]
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole};
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ};

/// The level control of the microphone called `name` (or the default one).
#[cfg(windows)]
fn volume_of(name: Option<&str>) -> anyhow::Result<IAudioEndpointVolume> {
    // SAFETY: standard COM calls. CoInitializeEx may report "already initialised", which is fine.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .context("Couldn't ask Windows about audio devices")?;
        let mic = match name {
            Some(name) => find_by_name(&devices, name)?,
            None => devices.GetDefaultAudioEndpoint(eCapture, eConsole).context("No default microphone")?,
        };
        mic.Activate(CLSCTX_ALL, None).context("Couldn't read the microphone's volume settings")
    }
}

/// The working microphone with this name.
#[cfg(windows)]
unsafe fn find_by_name(devices: &IMMDeviceEnumerator, name: &str) -> anyhow::Result<IMMDevice> {
    // SAFETY: COM calls on live objects; the name string is freed after copying.
    unsafe {
        let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let (mut mics, mut names) = (Vec::new(), Vec::new());
        for i in 0..all.GetCount()? {
            let mic = all.Item(i)?;
            let value = mic.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?;
            let text = PropVariantToStringAlloc(&value)?;
            names.push(text.to_string().unwrap_or_default());
            CoTaskMemFree(Some(text.0 as *const _));
            mics.push(mic);
        }
        // The same names as in the list you pick from.
        let at = crate::audio::capture::told_apart(names).iter().position(|n| n == name);
        at.map(|i| mics.swap_remove(i)).with_context(|| format!("No microphone called {name}"))
    }
}

/// True if Windows has this microphone (or the default one) muted.
#[cfg(windows)]
pub fn mic_muted(name: Option<&str>) -> anyhow::Result<bool> {
    // SAFETY: a COM call on a live object.
    Ok(unsafe { volume_of(name)?.GetMute()?.as_bool() })
}

/// The microphone's level in Windows, 0.0 to 1.0 (the slider in Windows' sound settings).
#[cfg(windows)]
pub fn mic_level(name: Option<&str>) -> anyhow::Result<f32> {
    // SAFETY: a COM call on a live object.
    Ok(unsafe { volume_of(name)?.GetMasterVolumeLevelScalar()? })
}

/// Sets the microphone's level in Windows (0.0 to 1.0). Only ever done when you ask.
#[cfg(windows)]
pub fn set_mic_level(name: Option<&str>, level: f32) -> anyhow::Result<()> {
    // SAFETY: a COM call on a live object.
    unsafe { volume_of(name)?.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())? };
    Ok(())
}

/// Not known on this system (see the top of this file).
#[cfg(not(windows))]
pub fn mic_muted(_name: Option<&str>) -> anyhow::Result<bool> {
    Ok(false)
}

#[cfg(not(windows))]
pub fn mic_level(_name: Option<&str>) -> anyhow::Result<f32> {
    anyhow::bail!("this system doesn't let apps read the microphone's level")
}

#[cfg(not(windows))]
pub fn set_mic_level(_name: Option<&str>, _level: f32) -> anyhow::Result<()> {
    anyhow::bail!("this system doesn't let apps change the microphone's level")
}

/// Where "Turn it up for me" takes a quiet microphone: to 80%, or from there to the top.
pub fn turned_up(level: f32) -> f32 {
    if level < 0.75 { 0.8 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_up_goes_to_eighty_then_the_top() {
        assert_eq!(turned_up(0.3), 0.8);
        assert_eq!(turned_up(0.8), 1.0);
        assert_eq!(turned_up(1.0), 1.0);
    }

    #[test]
    #[ignore = "needs a microphone; reports this laptop's real mute state and level"]
    fn can_read_mute_state_and_level() {
        println!("default microphone muted: {}", mic_muted(None).unwrap());
        println!("default microphone level: {}", mic_level(None).unwrap());
        let (list, default) = crate::audio::capture::input_devices().unwrap();
        for (name, _) in list {
            println!("{name}: level {:?}", mic_level(Some(&name)).map_err(|e| e.to_string()));
        }
        println!("default: {default:?}");
    }
}
