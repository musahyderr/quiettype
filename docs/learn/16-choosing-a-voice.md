# 16. Choosing a language and voice in the window

Before this block, mello asked for a language and a voice in the console the first time it
started. Now the window asks.

## First start

`setup::saved` looks for a saved language and voice that still work. If there are none,
mello starts anyway with a stand-in engine, `NoVoice`, which types nothing and says
"choose a voice in mello's window first". The window opens by itself and shows the welcome.
The old console questions still run with `--choose-language` or `--choose-model`.

## What the window is sent

`voices_on_offer` lists every offered language with its voices. The voice that suits this
laptop comes first. Each voice says whether it is downloaded and whether it is heavy for
this laptop. The welcome and the Voices page both use this list.

## Choosing a voice

The page sends `{"do":"use_voice","language":..,"model":..}`. Rust checks that this voice is
really offered for that language, then does the slow work on its own thread:

1. download any missing files (nothing is fetched if they are already there);
2. check each file's fingerprint;
3. load the voice on the processor or graphics card, whichever is faster;
4. hand the loaded engine to the worker;
5. save the language and voice so the next start uses them.

The window hears each stage (`download` with bytes, `check`, `ready` or `error`) and fills the
drop or the progress bar. Only one voice can be set up at a time.

## Swapping the engine

The worker owns the engine in its own thread. Rather than share it behind a lock, the new
engine is sent down a second channel. Before each batch of jobs the worker takes any new
engine waiting there and drops the old one, which gives its memory back. A dictation in
progress finishes on the old voice; the next one uses the new voice.
