# 17. Quiet microphones

A new user's microphone may be set low in Windows, or they may sit back from the laptop.
mello handles this in four layers, from silent help to asking first.

## 1. mello turns quiet sound up by itself

Before the voice model reads a recording, `audio/prep.rs` makes it louder until its loudest
moment reaches 0.5, up to 300 times louder. It does this only when a voice stands well above
the room's hiss, so an empty room is never turned into "speech".

We tested this with an 80 s recording made 30, 40 and 50 dB quieter. Up to 40 dB quieter it
typed as well as at full level (3.8% words wrong). At 50 dB quieter the old 30× limit left
quiet words below the "is this silence?" line: 14.7% wrong. With 300×: 4.7%.

## 2. The welcome checks the microphone

In "Try it" a bar follows your voice. When you let go, mello looks at the loudest moment
(`MicVerdict` in `audio/capture.rs`) and says whether it was very quiet, a little quiet, good
or too loud, with buttons to turn it up or open Windows' sound settings.

## 3. One tip, once

If five dictations in a row (each over a second long) are quiet, the pill says so once, and
Settings shows a tip with "Turn it up for me". A good dictation starts the count again. The
setting `quiet_tip_given` makes sure it never comes back (`QuietCount` in `control.rs`).

## 4. Picking the microphone and its level

Settings → Microphone lists every microphone Windows knows about, plus "Windows' default".
The choice is saved by name. If that microphone is unplugged, mello uses the default until
it is back. The new choice is opened at your next press, never in the middle of a dictation.

"Level in Windows" is the same slider as in Windows' sound settings. `audio/mute.rs` finds
the microphone by its name and reads or sets it with `IAudioEndpointVolume`. mello changes
it only when you move the slider or press "Turn it up for me" (to 80%, then to 100%).

Windows' audio calls need their own COM setup. The window's thread has already set COM up
differently, so `mic_state` and `change_mic_level` in `main.rs` run them on a short thread
of their own.
