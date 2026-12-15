# 25 · What if…? Six fixes from imagining things going wrong

Before releasing 1.0.1 we asked "what if…?" about real situations, and fixed the ones that would leave
someone stuck. Each fix is small; each one answers a question a user would otherwise have to
ask.

| What if… | Before | Now | Where |
|---|---|---|---|
| The text feels too big (or small)? | One size | Settings → Text size: Small, Medium, Large | `ui/app.html` (`--z`), `text_size` setting |
| Your laptop has no Right Ctrl key? | The welcome said "hold Right Ctrl" | A link under the key: "No Right Ctrl on your keyboard? Pick another key" | welcome, `#wnokey` |
| Something breaks and you want help? | No easy way to describe your setup | About → Copy details for a bug report: version, Windows, voice, settings. Never your dictations; nothing is sent | `#bugcopy` |
| You update while Quiet Type runs? | The installer could stop to ask you to close it | It closes Quiet Type itself, then reopens it | `installer/quiet-type.iss`, `InitializeSetup` |
| Windows' privacy settings block the microphone? | Quiet Type heard silence and suggested turning the level up | It reads Windows' microphone switches and says so, with a button to the right settings page | `src/mic_access.rs` |
| You dictate into an app running as administrator? | Windows silently dropped the keys: nothing appeared | Quiet Type checks first and leaves the words on the clipboard: "press Ctrl+V" | `src/foreground.rs`, `typing::copy_for_you` |
| Wi-Fi drops during a 1 GB voice download? | The half file was thrown away; it started from zero | The part is kept; it carries on from where it stopped (three quick tries, or next time) | `src/download.rs` |

## Two ideas worth keeping

- **Windows doesn't always say no out loud.** Keys sent to an administrator app vanish without
  an error, so the only safe way is to check before sending. The same goes for the microphone:
  a blocked one doesn't fail, it just gives silence.
- **Keep good work, throw away bad data.** A dropped connection keeps the part (it was right so
  far), but wrong data, or a file that fails its fingerprint, is deleted and never resumed from.
