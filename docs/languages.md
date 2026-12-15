# Languages: what was tested, and what passed

mello only offers a language once a model has passed a test on real speech. This page holds
every result, including the failures. The code's copy of the passes is `catalog::PASSED_CHECK`.

## How the test works

- **Speech:** the first 10 clips of each language's test set in Google's FLEURS
  (CC BY 4.0, pinned version `70bb2e8`). These are people reading sentences aloud, 4 to 15 s each.
- **Tool:** `cargo run --release --example language_check -- <lang>`, plus `--all-models`
  or `--model <id>`. Clips are cached in `%LOCALAPPDATA%\mello\debug\fleurs\`, never in git.
- **Score:** word error rate (WER), the share of words wrong, missing or extra, after removing
  punctuation and capitals. For Chinese, Cantonese, Japanese and Thai, which don't put spaces
  between words, character error rate (CER) is used instead.
- **Pass:** WER ≤ 30%, or CER ≤ 20%. The same bar for every language.
- **Fairness:** every clip is brought to a normal volume first. A few FLEURS recordings are
  so quiet that mello's silence trimmer would throw them away, and that would test the
  recording rather than the model.
- **Speed:** measured on the owner's laptop (Intel i7-10750H, 6 cores, 16 GB) with nothing
  else running. It is the time to transcribe one 4–15 s clip, so a short dictation is quicker.

## Results (December 2026)

### Offered: 31 languages

| Language | Model | Error | Time per clip |
|---|---|---|---|
| English | Parakeet v2 | 2.8% | 1.1 s |
| English | Whisper small (English) | 4.8% | 6.3 s |
| English | Whisper base (English) | 6.9% | 2.0 s |
| Italian | Parakeet v3 | 3.8% | 2.3 s |
| Spanish | Parakeet v3 | 4.5% | 2.2 s |
| Russian | Parakeet v3 | 6.7% | 2.5 s |
| Portuguese | Parakeet v3 | 7.4% | 3.5 s |
| Ukrainian | Parakeet v3 | 8.5% | 2.6 s |
| German | Parakeet v3 | 9.8% | 2.7 s |
| French | Parakeet v3 | 10.1% | 2.1 s |
| Polish | Parakeet v3 | 10.2% | 2.0 s |
| Bulgarian | Parakeet v3 | 12.5% | 2.4 s |
| Dutch | Parakeet v3 | 13.8% | 1.9 s |
| Slovak | Parakeet v3 | 16.8% | 2.6 s |
| Finnish | Parakeet v3 | 17.6% | 2.6 s |
| Croatian | Parakeet v3 | 18.4% | 1.9 s |
| Czech | Parakeet v3 | 20.3% | 2.2 s |
| Estonian | Parakeet v3 | 22.0% | 2.4 s |
| Romanian | Parakeet v3 | 27.7% | 3.4 s |
| Greek | Whisper turbo | 14.9% | 16.7 s |
| Slovenian | Whisper turbo | 22.9% | 8.6 s |
| Hungarian | Whisper turbo | 23.2% | 21.5 s |
| Danish | Whisper turbo | 24.5% | 17.5 s |
| Thai | Whisper turbo (high precision) | 12.1% CER | 12.7 s |
| Cantonese | SenseVoice | 3.4% CER | 0.5 s |
| Chinese (Mandarin) | SenseVoice | 6.4% CER | 0.5 s |
| Japanese | SenseVoice | 10.5% CER | 0.5 s |
| Thai | Dolphin | 15.9% CER | 0.7 s |
| Vietnamese | Dolphin | 25.1% | 0.9 s |
| Korean | Whisper turbo (high precision) | 18.8% | 25.4 s* |
| Arabic | Whisper turbo (high precision) | 19.7% | 35.5 s* |
| Indonesian | Whisper turbo (high precision) | 20.3% | 9.7 s |
| Urdu | Whisper turbo (high precision) | 22.6% | 13.6 s |
| Urdu | Whisper turbo | 23.7% | 22.2 s |
| Hindi | Whisper turbo (high precision) | 28.6% | 11.5 s |
| Hindi | Whisper turbo | 28.8% | 13.5 s |

\* Measured while something else was using the laptop. Hindi's time on an idle laptop was
about a third of its time on a busy one.

### Not offered: 12 languages

| Language | Best result | Why it's hidden |
|---|---|---|
| Latvian | 35.5% (Whisper turbo), 58.5% (Parakeet v3) | over 30% |
| Lithuanian | 32.3% (Parakeet v3), 55.3% (Whisper turbo) | over 30% |
| Maltese | 39.9% (Parakeet v3), 74.9% (Whisper turbo) | over 30% |
| Swedish | 31.1% (Parakeet v3), 44.3% (Whisper turbo) | over 30% |
| Turkish | 30.3% (Whisper turbo) | just over 30% |
| Tamil | 69.6% (Dolphin) | far over 30% |
| Telugu | 60.2% (Dolphin) | far over 30% |
| Marathi | 66.2% (Dolphin) | far over 30% |
| Gujarati | 81.6% (Dolphin) | far over 30% |
| Punjabi | 63.8% (Dolphin) | far over 30% |
| Persian | 30.2% (Whisper turbo) | just over 30% |
| Bengali | 87.7% (Whisper turbo) | far over 30% |

Turkish and Persian missed by under a point. They stay hidden, because
the bar is the same for every language. A test on more clips, or on a speaker's own
recordings, could bring them in.

### Models that failed where they were tried

| Language | Model | Error |
|---|---|---|
| Hindi | Whisper small | 65.0% |
| Chinese | Whisper turbo | 20.5% CER |
| Japanese | Whisper turbo | 27.9% CER |
| Korean | SenseVoice | 38.9% (doubles syllables, 를를; spaces words differently) |
| Vietnamese | Whisper turbo | 30.1% |
| Hindi, Urdu, Bengali, Korean, Persian | Dolphin | 51.5%, 84.8%, 46.6%, 68.7%, 31.5% |
| Urdu | Whisper small | 35.1% |
| Danish, Greek, Hungarian, Slovenian | Parakeet v3 | 31.8%, 43.0%, 31.6%, 41.5% |

The old Quiet Type used Whisper small for Hindi and Urdu. On this test, it gets about two
words in three wrong in Hindi.

Whisper small was never checked for the European languages, so it isn't offered for them.
A model is offered only for the languages it has passed.

## SenseVoice and Cantonese

SenseVoice (Alibaba) writes a clip in about half a second, where Whisper turbo takes 10–35 s.
It passed Chinese, Cantonese and Japanese, and is recommended for them. For Korean it failed,
so Korean stays on Whisper turbo.

Cantonese first scored 35.3%, though almost every sentence was heard right: SenseVoice writes
Simplified characters (两周), and Hong Kong writes Traditional (兩週). mello now rewrites its
Cantonese in Traditional characters with OpenCC's tables (`stt::traditional`), which brought it
to 3.4%. Mandarin stays in Simplified.

## Dolphin

Dolphin (DataoceanAI and Tsinghua University, Apache 2.0) knows 40 Asian languages and writes a
clip in under a second. It passed only Thai and Vietnamese, and is recommended for both.

Its failures were real, not a writing-system mix-up: in Hindi it dropped whole stretches
(one sentence came back as three words); in Urdu it often wrote Hindi script or nothing. The
sherpa-onnx build uses only Dolphin's quicker half (CTC) and can't be told the language, so it
guesses, and guesses wrong between close languages. Hindi and Urdu stay on Whisper turbo.

## Speed findings

- **Whisper's window.** Whisper normally works through a full 30 s of audio, even for a
  3 s clip. mello now tells it to use only the length that was spoken. Hindi went from 31 s
  to 11.5 s per clip with the same accuracy.
- **Threads.** For Hindi with Whisper turbo: 4 threads 19.8 s, 6 threads 13.7 s, 8 threads
  11.0 s, 12 threads 16.9 s. mello already uses 8.
- **High precision vs compressed.** On this laptop, the high-precision turbo was both faster
  and as accurate as the compressed one. Strong laptops get high precision. Medium laptops
  get the compressed one, which is smaller in memory.
- **Still slow.** Whisper turbo takes about as long as you spoke on the processor.
- **Graphics card (Vulkan build, `scripts\build-gpu.cmd`).** On the owner's laptop, the built-in
  Intel UHD chip took 15.5 s per Hindi clip, against 11.0 s on the processor, with the same
  accuracy (29.5% against 29.3%). mello times both once per model and keeps the faster one, so
  this laptop stays on the processor. The NVIDIA Quadro P620 is switched off by Windows (error
  43), so a real card's speed hasn't been measured yet.

## Test your own voice

FLEURS is read speech, recorded on decent microphones. Everyday dictation is different. To
check a language with your own recordings, put `<lang>-1.wav` with `<lang>-1.txt` (exactly
what you said), `<lang>-2.wav`, and so on in a folder, then run:

```powershell
cargo run --release --example language_check -- --clips C:\path\to\folder --all-models
```
