//! Asks Windows whether the default microphone is muted. A muted mic records pure
//! silence, which looks like "mello is broken" unless we say what's going on.

use anyhow::Context;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

/// True if Windows has the default microphone muted.
pub fn default_mic_muted() -> anyhow::Result<bool> {
    // SAFETY: standard COM calls. CoInitializeEx may report "already initialised", which is fine.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .context("Couldn't ask Windows about audio devices")?;
        let mic = devices
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .context("No default microphone")?;
        let volume: IAudioEndpointVolume = mic
            .Activate(CLSCTX_ALL, None)
            .context("Couldn't read the microphone's volume settings")?;
        Ok(volume.GetMute()?.as_bool())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a microphone; reports this laptop's real mute state"]
    fn can_read_mute_state() {
        let muted = default_mic_muted().unwrap();
        println!("default microphone muted: {muted}");
    }
}
