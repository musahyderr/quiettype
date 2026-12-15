# 23. Checking it as a user would

Before Quiet Type went public we walked through it as a new user from Spain would, asking
the questions people actually ask, and checked each answer in the code or on the real
computer. Five answers were wrong, and they're fixed.

## "I copied a picture, dictated a sentence, and my picture was gone"

Quiet Type types by pasting: it puts your words on the clipboard, presses Ctrl+V, then puts
the clipboard back. It used to put back **text only**. A copied picture, a copied file, or
formatted text from Word was replaced by nothing.

Now it takes a **snapshot** of the clipboard first: every *format* on it. The clipboard holds
the same thing several ways at once (plain text, formatted text, a picture as a DIB, a list
of files), and each format is a block of memory. The snapshot copies each block and puts
them all back afterwards, byte for byte (`ClipboardSnapshot` in `src/typing.rs`). It skips the
few formats that are Windows drawing handles rather than memory; Windows rebuilds those from
the copies it keeps. The put-back copy is kept out of Win+V history, where it already is.

## "Saved to Downloads... where?"

Saving a recording wrote to `C:\Users\<you>\Downloads`. But people move Downloads (to
OneDrive, to another drive), and on the computer this was built on it lives on `D:`. The file
went to a folder Windows doesn't show as Downloads. Now Quiet Type asks Windows where
Downloads is (`SHGetKnownFolderPath`, in `src/history.rs`).

## "Can I delete what I said?"

You couldn't. Each dictation in History now has **Delete**: its text and its sound go.

And *gone* means gone. A database normally only marks deleted rows as free space, and the
words stay in the file until something overwrites them, readable by anyone who opens the
file. So the database now runs with SQLite's `secure_delete` (deleted rows are overwritten
with zeros), and after a delete Quiet Type empties its write-ahead log too. Once, at start,
it also rewrites the space older deletes left behind (`VACUUM`). A test writes a secret,
deletes it, and searches the raw file for it.

## "Euh" and "eh"

The "um eraser" knew English hesitations only. Spanish (eh, emm), French (euh) and German (äh,
ähm) ones go now, each only in its own language: "eh" is a real word in Italian.

## Small ones

- History said "4.2 s" in every language; Spanish writes 4,2. Numbers now follow the app's
  language.
- The installer was English only. It now speaks Spanish, French, German, Portuguese, Russian
  and Arabic, chosen from Windows' language, with the app's own words for Voices, History and
  Settings.

## Still open

- The talk key's name ("Right Ctrl") is shown in English in every language.
- Start with Windows: was an installer tick; now a switch in Settings → Listening (1.0.1, `src/autostart.rs`).
- No update check: Quiet Type only goes online for voices. A new version means downloading
  the new installer, which installs over the old one and keeps your data.
