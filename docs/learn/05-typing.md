# Lesson 05: Typing: putting the words at your cursor

File: `src/typing.rs`. You'll see it work in lesson 06, when everything is joined up.

## Two jobs

1. **`clean_text`**: tidy what the model wrote (remove `[BLANK_AUDIO]`, `(music)`, extra spaces).
2. **`type_text`**: get the text into *whatever app you're in*: Notepad, Chrome, Word, WhatsApp.

## 1. Cleaning the text

Whisper sometimes writes tags for sounds instead of words: `[BLANK_AUDIO]`, `[Music]`,
`(laughs)`. `clean_text` walks through the text looking for brackets:

| It finds | It does | Why |
|---|---|---|
| `[anything]` | removes it | nobody dictates square brackets |
| `(music)`, `(silence)`, `(laughs)`… | removes it | a known sound word from the `SOUND_WORDS` list |
| `(in short)` | **keeps it** | that's something you actually said |

Then `split_whitespace().join(" ")` squashes any run of spaces into one and trims the ends.

The rule it never breaks: **it doesn't change your words or punctuation.** The test
`keeps_lowercase_brackets_that_are_words` guards that.

## 2. Typing into any app: why we *paste*

We could "type" each letter as a fake key press, but:
- it's slow for long text (a key press per letter),
- letters outside the keyboard layout (é, ü, emoji, Urdu) are awkward to fake,
- some apps drop fast fake keys.

**Pasting** is instant and handles any text. So:

```
1. remember what's on your clipboard        saved = clipboard.get_text()
2. put our text on the clipboard            clipboard.set_text("hello world ")
3. press Left Ctrl + V                      SendInput([Ctrl down, V down, V up, Ctrl up])
4. wait 150 ms for the app to paste
5. put your old clipboard back              clipboard.set_text(saved)
```

### Details worth knowing

- **The trailing space** (`"{text} "`) means two dictations in a row don't glue together:
  `hello world how are you`, not `hello worldhow are you`.
- **Why *Left* Ctrl?** mello listens for *Right* Ctrl. Pressing Left Ctrl for the paste
  means our own fake key press can never trigger a recording. (The hotkey also ignores keys
  marked *injected*, so that's two layers of protection.)
- **`SendInput`** is the Windows function that pretends keys were pressed. It returns how
  many key events it managed to send; if that's fewer than 4, Windows blocked it (this
  happens when the app in front runs as administrator), and we say so clearly.
- **The waits** (30 ms and 150 ms) give Windows and the app time to read the clipboard. Too
  short, and some apps paste your *old* clipboard.

### A known limit

If your clipboard held a **picture**, mello can only restore text, so the picture is cleared.
That's written down in the project ledger as a decision to revisit later.

## Try it yourself

In lesson 06 the whole app runs: hold Right Ctrl in Notepad, talk, let go, and the text appears.
For now, read `clean_text` and work out by hand what it returns for:

```
"  [BLANK_AUDIO] so (music) the plan (step one) is   ready "
```

(Answer: `so the plan (step one) is ready`.)
