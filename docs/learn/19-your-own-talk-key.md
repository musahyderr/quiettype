# 19. Your own talk key, a welcome you can skip, and honest progress

## Choosing the talk key
mello watches the keyboard with a *low-level keyboard hook*: Windows shows it every key
press before any app sees it. Until now the hook compared each key with Right Ctrl. Now it
compares it with a number kept in an `AtomicU32`, a value that one thread can change while
another reads it, with no lock. Settings can change the key, and the very next press uses it.

**Picking a key.** When you press *Change*, mello sets a "picking" flag. The hook reports the
next real key press to the main program instead of passing it on to your app, then clears the
flag. A deadline of 10 seconds (Windows' tick count) means a forgotten *Change* can't capture a
key you press much later.

**Keys that type.** If the talk key is P, holding it would type ppppp into your document.
So for any key except Ctrl, Alt and Shift, the hook *swallows* it: it returns 1 instead of
passing the key on. Ctrl, Alt and Shift still pass through, so Right Ctrl+C still copies.
Esc can't be the talk key, because Esc cancels.

**Key names.** Windows numbers keys ("virtual key codes"): 0xA3 is Right Ctrl, 0x50 is P, 0x77
is F8. `hotkey::key_name` turns them into the names people know. The window shows that name
everywhere it used to say "Right Ctrl".

## Uh and um
Speech models write down hesitation sounds. `typing::drop_fillers` removes them and fixes the
punctuation and capitals they leave behind. Some sounds are words in other languages: "um" is
"a" in Portuguese, "er" is "he" in German. So the list says which sounds are fillers in every
language and which only in English.

## A welcome that lets you go
- **Skip** and **Choose later** download nothing. mello opens on Voices so you can pick one.
- **Continue while it downloads**: the download carries on, and the Voices page shows its progress.

## Progress that means something
Setting up a voice has three real steps, and Rust reports each one:
1. *download*: bytes received. Each file is fingerprinted as it arrives.
2. *verify*: bytes re-read and checked against the maker's fingerprint (SHA-256). This is
   the same check made before every load, and it now reports its progress.
3. *load*: loading the voice and timing the processor against the graphics card.

Before this, the files were read four times; now they are read once. If two steps tick
together, one of them isn't a step.
