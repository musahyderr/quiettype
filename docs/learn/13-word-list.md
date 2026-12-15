# Lesson 13: Your word list

Files: `src/words.rs` (the list), `src/stt/parakeet.rs` and `src/stt/whisper.rs` (hints),
`src/pipeline.rs` (where it's used), `src/main.rs` (`--words`), `examples/word_check.rs`.

## Why

The speech models already know ordinary words in every topic. What they can't know is *your*
words: your name, your friends' names, exams, apps, project names. Heard for the first time,
those come out as the nearest thing that sounds alike: an unusual spelling of a surname
becomes the common one, "NEET" becomes "neat", "mello" becomes "Mellow".

So each person keeps a short list of their own words, usually 10 to 30, and adds one only when
mello gets it wrong. The list lives on their own laptop and is never sent anywhere.

## Using it

```
mello --words
```

This opens `words.txt` (in `%LOCALAPPDATA%\mello`) in Notepad. One word or name per line:

```
Priya Raman
NEET
Aisha -> Ayesha
```

The last line is a **fix**. Some names are spoken differently from how they're spelled, so no
amount of hinting makes the model write them your way. A fix says "whenever mello writes
*Aisha*, type *Ayesha*".

The file is read again every time you let go of the key, so a saved change works on your very
next sentence. There's no restart.

## How it works: before and after

Every dictation uses the list twice.

**Before: hints to the speech engine.** The engine is told your words, so that when it's torn
between two spellings it leans towards yours.

- **Whisper** reads a *prompt*: text it treats as if it came just before your sentence. mello
  gives it your words as a plain list, `Priya Raman, NEET, Ayesha.`, and Whisper then prefers
  those spellings.
- **Parakeet** (through sherpa-onnx) takes **hotwords**, and needs two extra things:
  1. **A different decoder.** The usual one, *greedy search*, keeps only its single best guess
     as it goes. *Modified beam search* keeps a few guesses open (we use 2), and the hotwords
     give a bonus to any guess that's spelling one of your words. That bonus is how your word
     wins.
  2. **Word pieces.** Parakeet doesn't spell in letters; it spells in about 1,000 *pieces* like
     `▁th`, `in`, `ing`. sherpa-onnx must split your words into those same pieces, and to do
     that it wants a `bpe.vocab` file. Parakeet doesn't come with one, but `tokens.txt` has the
     same pieces in the same order, so mello writes `bpe.vocab` from it when needed. Nothing
     extra is downloaded.

**After: tidying the text.** `words::apply` replaces fixes, then gives listed words your
capitals ("neet" becomes "NEET"). Only *whole* words change, so "Priya" never touches
"Priyanka". An apostrophe ends a word, so "priya's" becomes "Priya's".

## What it costs, measured

Test sentences were made with Windows' built-in voice: a name, an exam, a friend's name, app
names. (The real names tested are left out here; the results were these.)

| Without the list | With it |
|---|---|
| a surname in its common spelling | **the listed spelling** (both engines) |
| a friend's name spelled as it sounds | **the listed spelling** (via a fix line) |
| Mellow types… with Sherpa on X | **Mello** types… with **sherpa-onnx** (Parakeet) |
| the neat exam | the **NEET** exam (Whisper) |

Ordinary speech mustn't get worse. On 10 real FLEURS English sentences with a 12-word list,
none of the listed words was wrongly typed. Word errors barely moved: Parakeet went from 3.3%
to 2.8%, and Whisper base from 5.2% to 5.7%. Both changes are one word, which is noise.

Speed:

- **Parakeet:** beam search costs roughly 0.2 s more per short sentence (with 2 guesses open; 4
  guesses cost about 0.4 s and fixed nothing more). So mello uses it **only while your list has
  words**. With an empty list, Parakeet runs exactly as fast as before. Switching decoder takes a
  second or two, once, on the first sentence after you add your first word.
- **Whisper:** about 0.1 s per sentence.

## Limits

- At most 200 words reach the engine, and lines over 60 characters are ignored. A huge list
  slows Parakeet and makes it more likely to "hear" a listed word that wasn't said.
- A listed word changes capitals everywhere it appears as a whole word. If you list "Apple",
  the fruit gets a capital too.

## Try it

```
cargo run --release --example word_check -- parakeet-tdt-0.6b-v2-en "Priya Raman,NEET,Aisha -> Ayesha" a.wav b.wav
```

It runs each WAV through mello's real engine without your words and then with them, and prints
both results plus the time each took.
