# 15. SenseVoice: fast Chinese, Cantonese and Japanese

## What it does

Before this, Chinese and Japanese weren't offered at all (Whisper turbo just missed the bar),
and every Asian language went through Whisper turbo, which takes about as long to write as you
took to speak. SenseVoice, a small speech model from Alibaba, writes a sentence in about half a
second and passed the test for three languages:

| Language | Errors (characters) | Time per clip |
|---|---|---|
| Cantonese | 3.4% | 0.5 s |
| Chinese (Mandarin) | 6.4% | 0.5 s |
| Japanese | 10.5% | 0.5 s |

It failed Korean (38.9%), so Korean stays on Whisper.

## The pieces

- `src/stt/sense_voice.rs`: loads the model through sherpa-onnx, the same engine Parakeet uses,
  so nothing new had to be installed. It is told your language rather than left to guess.
- `src/catalog.rs`: the model's two files (240 MB), pinned to one version, each with its
  fingerprint. It is "Light", so it is recommended even on older laptops.
- `src/stt/traditional.rs`: turns Simplified characters into Traditional ones, for Cantonese.

## Why Cantonese needed a converter

SenseVoice heard Cantonese almost perfectly but wrote it the mainland way, in Simplified
characters. Hong Kong writes Traditional characters, so the test counted a third of every
sentence as wrong. A converter fixes that:

1. Look for the longest known phrase starting here (some Simplified characters stand for
   different Traditional ones depending on the word around them).
2. Otherwise, swap the single character.

The tables come from OpenCC, an open project (Apache 2.0) used by most Chinese software. The
converter is about 60 lines; the tables are built into mello.exe (about 1 MB).

## The lesson

A failing score is worth reading, not just counting. Here the model was right and the writing
system was different. Korean's failure, by contrast, was real: doubled syllables (를를).

## Dolphin: tried for 12 languages, kept for 2

Dolphin (DataoceanAI and Tsinghua University) knows 40 Asian languages and also runs through
sherpa-onnx (`src/stt/dolphin.rs`). It passed Thai (15.9%, 0.7 s, against Whisper's 12.7 s)
and Vietnamese (25.1%, a new language), so it is recommended for those. It failed Hindi, Urdu,
Bengali, Tamil, Telugu, Marathi, Gujarati, Punjabi, Korean and Persian. Unlike SenseVoice it
can't be told the language, and close languages got mixed up: Urdu often came back in Hindi
script. A model that guesses the language needs testing in exactly the languages that sit
next to each other.

## Omnilingual: three more languages

Meta's Omnilingual ASR (`src/stt/omnilingual.rs`) knows over 1,600 languages. It passed
Turkish and Persian (both new) and Arabic, at 2–3 s a clip. It writes no punctuation or
capitals. For Hindi and Urdu it often heard the words right but wrote them in the other's
script, since spoken Hindi and Urdu are nearly the same and it can't be told which you mean.
