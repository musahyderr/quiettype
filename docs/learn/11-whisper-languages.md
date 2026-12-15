# Lesson 11: Telling Whisper which language you speak

Files: `src/stt/whisper.rs`, `src/stt/mod.rs` (`load_engine`), `src/console.rs`, `src/typing.rs`.

## Why tell it?

Multilingual Whisper can *guess* the language from the first seconds of sound. But guessing
costs time, and it guesses wrong more often than you'd think: Urdu heard as Hindi, a short
English clip heard as Welsh. You already told mello your language when you picked it, so mello
passes that on:

```rust
params.set_language(Some(&self.language));   // e.g. "hi", "ur", "de"
```

The language travels like this:

```
settings table ("language" = "hi")  →  main.rs  →  load_engine(info, dir, "hi")
                                                        →  WhisperEngine::load(…, "hi")
                                                              →  set_language("hi") on every clip
```

Parakeet v3 isn't told anything. It recognises its 24 European languages on its own, without a
separate guessing step, and the language you picked only decides which models you're offered.

## The `.en` models

`ggml-base.en.bin` and `ggml-small.en.bin` are trained on **English only**. Give one Hindi
speech and it doesn't fail: it confidently types English-sounding nonsense. That's the worst kind
of bug, because it looks like it's working.

So `load_engine` checks first:

```rust
anyhow::ensure!(
    info.serves(language),
    "{} can't transcribe the language '{language}'. Pick another model with --choose-model.",
    info.display_name
);
```

The check comes **before** any file is read, so the test `english_model_refuses_other_language`
needs no model on disk. The catalog also never offers a `.en` model for another language (test
`english_only_models_serve_only_english`), so this is a second guard behind the first.

## Text in other scripts

Pasting works for any language: the clipboard holds Unicode, which covers every script. Two
things had to be checked:

1. **`clean_text`** removes tags like `[BLANK_AUDIO]` and `(music)`. The test
   `clean_text_keeps_other_scripts` proves Hindi (नमस्ते दुनिया), Arabic (مرحبا بالعالم),
   Chinese (你好，世界。) and Urdu (یہ اردو ہے۔) pass through untouched, with the tags still removed.
2. **The terminal.** Windows terminals start in an old *code page*, a table of about 256
   characters chosen in the 1980s. Hindi isn't in it, so `typed in 900 ms: नमस्ते` would print
   as `typed in 900 ms: ??????`. The text typed into your app would be fine; only the terminal
   would look broken.

`console::use_utf8()` is the first thing `main` does:

```rust
SetConsoleOutputCP(65001);   // 65001 = UTF-8, the code page that has every script
```

(This is the "Windows consoles default to cp1252" lesson in your global rules, met again.)

## Try it yourself

After Task 4 adds the language picker:

```powershell
cargo run --release -- --choose-language
```

Pick Hindi (हिन्दी) and speak a sentence. Hindi appears in both the app and the terminal.
