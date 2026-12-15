# Bundled files and their sources

## timing-speech.pcm

One spoken English sentence, used once per model to time the graphics card against the
processor (`setup::timing_clip`). Real speech is needed: a synthetic tone makes Whisper invent
long text, which made a slow graphics chip look three times faster than it is.

- **Source:** FLEURS test set, English (en_us), clip `10052240106321793346.wav`.
  Google, https://huggingface.co/datasets/google/fleurs, pinned revision `70bb2e8`.
- **Licence:** CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).
- **Changes:** volume raised to a peak of 0.5, stored as raw 16-bit 16 kHz mono (8.76 s).
- **Words:** "All nouns, alongside the word Sie for you, always begin with a capital letter,
  even in the middle of a sentence."

## opencc/

OpenCC's Simplified → Traditional Chinese tables, used to write Cantonese in Traditional
characters (`stt::traditional`).

- **Source:** https://github.com/BYVoid/OpenCC, `data/dictionary/STCharacters.txt` and
  `STPhrases.txt`, pinned commit `4a864b33bb70ebd3254a05e332e8a8c64d3895b5`.
- **Licence:** Apache 2.0 (`opencc/LICENSE`). Copyright Carbo Kuo and the OpenCC contributors.
- **Changes:** none.
