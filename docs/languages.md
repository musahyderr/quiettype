# Languages: what was tested, and what passed

mello only offers a language once a model has passed a test on real speech. This page holds
every result, including the failures. The code's copy of the passes is `catalog::PASSED_CHECK`.

## How the test works

- **Speech:** the first 10 clips of each language's test set in Google's FLEURS
  (CC BY 4.0, pinned version `70bb2e8`). These are people reading sentences aloud, 4 to 15 s each.
- **Tool:** `cargo run --release --example language_check -- <lang>`, plus `--all-models`
  or `--model <id>`. Clips are cached in `%LOCALAPPDATA%\Quiet Type\debug\fleurs\`, never in git.
- **Score:** word error rate (WER), the share of words wrong, missing or extra, after removing
  punctuation and capitals. For Chinese, Cantonese, Japanese and Thai, which don't put spaces
  between words, character error rate (CER) is used instead.
- **Pass:** WER ≤ 25%, or CER ≤ 20%. The same bar for every language. (It was 30% until
  15 December 2026; raising it took out Romanian, Vietnamese, Persian, Punjabi and Whisper
  turbo for Hindi.)
- **Shown in the app:** each voice shows its score as "N% of words right in our test"
  (characters, for the four languages above), from `catalog::accuracy_line`.
- **Fairness:** every clip is brought to a normal volume first. A few FLEURS recordings are
  so quiet that mello's silence trimmer would throw them away, and that would test the
  recording rather than the model.
- **Speed:** measured on the owner's laptop (Intel i7-10750H, 6 cores, 16 GB) with nothing
  else running. It is the time to transcribe one 4–15 s clip, so a short dictation is quicker.

## Results (December 2026)

### Offered: 35 languages

Whisper used to write a sentence twice now and then, because its window was cut close to the
clip. Since 25 December 2026 it listens again with the full window when that happens. Retested
with that fix (Greek 14.6%, Urdu 23.4%; the rest as in the table below):

| Model | Passed |
|---|---|
| Whisper turbo | Vietnamese 8.2%, Indonesian 10.2%, Swedish 14.3%, Romanian 15.0%, Korean 19.6%, Arabic 20.7% (not offered: Arabic has two voices already) |
| Whisper small (190 MB) | Spanish 4.2%, German 7.7%, Italian 8.5%, Portuguese 12.9%, Ukrainian 14.3%, Indonesian 16.0%, Russian 16.4%, French 18.8%, Polish 19.7%, Finnish 21.6%, Dutch 24.9% |

Whisper small failed Arabic 29.6%, Swedish 31.0%, Urdu 34.1%, Korean 35.6%, Czech 35.6%, Bulgarian
35.9%, Croatian 36.5%, Romanian 36.6%, Slovak 40.0%, Greek 40.0%, Danish 41.4%, Slovenian 52.9%,
Estonian 56.5% and Hungarian 67.1%. Whisper turbo still fails Hindi (31.4%).

### Earlier results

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
| Greek | Whisper turbo | 14.9% | 16.7 s |
| Slovenian | Whisper turbo | 22.9% | 8.6 s |
| Hungarian | Whisper turbo | 23.2% | 21.5 s |
| Danish | Whisper turbo | 24.5% | 17.5 s |
| Thai | Whisper turbo (high precision) | 12.1% CER | 12.7 s |
| Cantonese | SenseVoice | 3.4% CER | 0.5 s |
| Chinese (Mandarin) | SenseVoice | 6.4% CER | 0.5 s |
| Japanese | SenseVoice | 10.5% CER | 0.5 s |
| Thai | Dolphin | 15.9% CER | 0.7 s |
| Turkish | Omnilingual | 23.1% | 2.2 s |
| Arabic | Omnilingual | 24.6% | 2.5 s |
| Gujarati | Omnilingual (large) | 22.7% | 10.8 s* |
| Hindi | Omnilingual (large) | 23.1% | 10.9 s* |
| Telugu | Omnilingual (large) | 24.3% | 8.8 s* |
| Korean | Whisper turbo (high precision) | 18.8% | 25.4 s* |
| Arabic | Whisper turbo (high precision) | 19.7% | 35.5 s* |
| Indonesian | Whisper turbo (high precision) | 20.3% | 9.7 s |
| Urdu | Whisper turbo (high precision) | 22.6% | 13.6 s |
| Urdu | Whisper turbo | 23.7% | 22.2 s |

\* Measured while something else was using the laptop. Hindi's time on an idle laptop was
about a third of its time on a busy one.

Two voices passed but are no longer offered, because another does as well or better: Cohere
Transcribe 2 (3.6%, like Nano, at 2.3 GB) and Whisper small for English. Whoever has one keeps
it. Where a language has a choice, the app marks the smallest download.

### Not offered: 8 languages

| Language | Best result | Why it's hidden |
|---|---|---|
| Latvian | 35.5% (Whisper turbo), 58.5% (Parakeet v3) | over 25% |
| Lithuanian | 32.3% (Parakeet v3), 55.3% (Whisper turbo) | over 25% |
| Maltese | 39.9% (Parakeet v3), 74.9% (Whisper turbo) | over 25% |
| Tamil | 48.1% (Omnilingual large), 56.3% (Omnilingual), 69.6% (Dolphin) | over 25% |
| Marathi | 36.6% (Omnilingual large), 51.8% (Omnilingual), 66.2% (Dolphin) | over 25% |
| Bengali | 31.9% (Omnilingual large), 87.7% (Whisper turbo) | over 25% |
| Persian | 27.1% (Omnilingual) | over 25% |
| Punjabi | 29.4% (Omnilingual large), 41.0% (Omnilingual) | over 25% |

These stay hidden because the bar is the same for every
language. A test on more clips, or on a speaker's own recordings, could bring them in.

Hindi's Whisper turbo voices (28.6% and 28.8%) are hidden too; Hindi keeps the larger
Omnilingual (23.1%).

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

## Omnilingual ASR

Meta's Omnilingual ASR (Apache 2.0) knows over 1,600 languages. The 300M version (365 MB)
writes a clip in 2–3 s. It passed Turkish (23.1%) and Persian (27.1%), both new, and Arabic
(24.6%). Whisper turbo stays first for Arabic on laptops that can run it (19.7%, with
punctuation); Omnilingual is picked on lighter laptops, where turbo would take half a minute.

It writes no punctuation and no capitals ("aynı ay başka bir yolcu…"). The test ignores both,
so they don't count against it, but you will see the difference.

It failed Hindi (34.1%), Urdu (61.0%), Bengali, Tamil, Telugu (35.0%), Marathi, Gujarati,
Punjabi and Korean. Hindi and Urdu clips were often right word for word but written in the
other language's script: Hindi in Urdu letters, Urdu in Devanagari. The two are spoken almost
alike, and this build can't be told which one you mean.

### The larger Omnilingual (1B)

The 1B version (1.03 GB, Apache 2.0) passed Hindi (23.1%, better than Whisper turbo's 28.6%,
so it is now Hindi's only voice) and two new languages: Telugu (24.3%) and Gujarati (22.7%).
Punjabi (29.4%) passed the old 30% bar but not today's 25%. It failed Urdu (49.0%), Bengali (31.9%), Tamil (48.1%), Marathi
(36.6%) and Korean (43.1%). Its times (about 9–11 s a clip) were measured with other tests
running, so they are slower than it would be on an idle laptop. Like the 300M version it
writes no punctuation or capitals.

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
