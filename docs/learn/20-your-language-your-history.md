# 20. mello in your language, your last seven dictations, and how you talk

## mello's own words in ten languages
mello can show its menus, buttons and messages in English, Arabic, Urdu, Hindi, Spanish,
French, German, Portuguese, Chinese or Russian. This is separate from the language you *speak*,
which is chosen in Voices.

**Which one at start.** If you've picked one, that one. If not, mello asks Windows for your
display language (`GetUserDefaultUILanguage`) and uses it when it's one of the ten; otherwise
English. You can change it in the welcome (the globe at the top) or in Settings.

**Dictionaries.** Each language is one file, `ui/lang/xx.json`, mapping the English text to its
translation. `ui/lang/en.json` lists every English text mello shows, with a note for
translators where the context isn't obvious. The files are built into mello.exe
(`include_str!`), so nothing is downloaded.

**Blanks.** Some texts have numbers or names in them: "97% of words right in our test". The
dictionary has `{0}% of words right in our test`, and the 97 is put back into the
translation wherever that language puts it. A sentence with the talk key inside it is
translated whole the same way, with `{0}` for the key, never in pieces, because word order
differs between languages.

**Nothing has to ask.** `ui/i18n.js` watches the page (a `MutationObserver`). Every piece of text
that appears is looked up as it appears, so new messages are translated without each one
calling a function. Anything inside an element marked `data-raw` is left alone: your
dictations and your words are never "translated".

**Right to left.** Arabic and Urdu set `dir="rtl"` on the page, so the browser lays it out from
the right.

**The tray.** The tray menu is Rust, not the page. `i18n::t` reads the same dictionary, and
`Tray::relabel` renames the menu when you switch.

**Tests.** Every dictionary must have exactly the keys of `en.json`, keep every `{0}` blank, and
translate the tray menu.

## Your last seven dictations
mello used to keep only the text. Now History keeps your last **seven** dictations, text and
sound, so you can play one back or save a copy.

- **Held, then saved.** When you let go of the key, the sound is held in memory
  (`history::hold_audio`). Only after the text is typed is it written to
  `recordings\<id>.wav`, next to its text in the database. If you cancel, or nothing was heard,
  it's dropped, so it never touches the disk.
- **Seven, no more.** After each save, and once at start, `history::prune` deletes every
  dictation except the newest seven: the database rows, their sound files, and any sound file
  without a row.
- **Small files.** Sound is kept as 16 kHz mono 16-bit WAV, about 32 KB a second, which is
  enough for speech.
- **Play and Save.** *Play* asks Rust for the file, which sends it back to the page as a data
  address the page can play. *Save* copies it to your Downloads folder and shows it in File
  Explorer.
- **Nothing leaves.** The only code in mello that uses the internet downloads a voice you choose
  (`download.rs`), and each trip is written in the privacy log.

## How you talk
Settings > Talk now has three ways to use the key:
- **Hold or tap** (as before): hold while you speak, or tap, speak, and tap again.
- **Hold**: hold while you speak. A quick tap finishes at once, and mello says to hold it.
- **Press to start and stop**: press once to start and once to stop, however long you hold it.

It's one more argument to `control::on_release(held, chord, mode)`, which decides what letting
go means. Ctrl+C is still never a dictation: if another key joins quickly, it's a shortcut.

## Smooth on any laptop
The animated backgrounds now have a **Background motion** setting: Auto, Full, Light, Still.
Light paints at half resolution and 30 frames a second, and Still paints once. Auto picks Light
on laptops with 4 threads or 4 GB or less, and steps down by itself if frames drop. Painting
pauses while you scroll, so scrolling stays smooth.
