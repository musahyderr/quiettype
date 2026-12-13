# mello: more languages (design)

Status: approved by the owner on 2026-12-14 ("Use your design"). Builds on the English core
(`docs/specs/2026-12-13-english-core-design.md`), merged to `main` in musahyderr/mello#1.

## Intent

People speak to mello in their own language and get their words typed, offline, just like
English today. Each person sees only their own language's models, about 3, with one marked
recommended (the owner's earlier rule: never a list of 50+). A language is offered only after
it has passed a test on real speech. A bad language is worse than a missing one.

## Goals

- About 37 languages:
  - **The 25 Parakeet v3 languages:** English plus 24 European languages.
  - **12 more through Whisper:** Hindi, Urdu, Arabic, Chinese (Mandarin), Japanese, Korean,
    Turkish, Indonesian, Vietnamese, Persian, Thai and Bengali.
- One download can serve many languages. Parakeet v3 is downloaded once for all 25.
- Every language is checked on 5 real recorded clips with known text before it's offered.
- The console shows every script correctly (Hindi, Arabic, Chinese…), and pasting works in any
  script.
- Lessons 10 and 11 in `docs/learn/`, in plain words.

## Non-goals (this phase)

- Mixed-language speech such as Hinglish, and automatic language detection. The user picks one
  language.
- Indian-language specialist models (AI4Bharat and similar). Their licences still need checking.
- Translation, rewriting, the voice agent, and the design. Those are later phases; see the
  roadmap in memory.

## Anti-goals

- Offering a language that types nonsense.
- Making English slower or worse: English stays on Parakeet v2, Whisper small.en and Whisper base.en.
- Any download that isn't a model the user chose, plus the small test-clip fetch in the
  developer check tool, which never runs in the app.

## Approaches considered

1. **One catalog entry per model, with a list of the languages it serves.** *(chosen)* One
   download, one `models` row; picking another language served by the same model needs nothing
   new.
2. One entry per language and model pair. This is simpler to list, but it would duplicate the
   Parakeet v3 download (670 MB) or need special cases to share it.
3. Whisper for every language, including the European ones. This is simpler, but slower: Parakeet
   took 0.33 s against Whisper's 2.6 s on a short clip. It would throw away the speed the owner
   asked for.

## The design

### Models per language (recommended first)
| Languages | 1 (recommended) | 2 | 3 |
|---|---|---|---|
| English | Parakeet v2 (as today) | Whisper small.en | Whisper base.en |
| 24 European (bg hr cs da nl et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk) | Parakeet v3 int8 (670 MB) | Whisper large-v3-turbo q5_0 (574 MB) | Whisper small q5_1 (190 MB, for slow laptops) |
| hi ur ar zh ja ko tr id vi fa th bn | Whisper large-v3-turbo q5_0 | Whisper large-v3-turbo q8_0 (874 MB, most accurate) | Whisper small q5_1 |

Sources, all pinned and fingerprinted, all from the original makers:
- Parakeet v3: `csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` at commit `ed5d7456…`
  (NVIDIA weights, CC BY 4.0, sherpa-onnx export).
- Whisper multilingual: `ggerganov/whisper.cpp` at commit `5359861c…`, the same commit as today.

### Changes
- **Catalog.** `ModelInfo.language` becomes `languages: &[&str]`. The new entries are
  `parakeet-tdt-0.6b-v3`, `whisper-large-v3-turbo-q5`, `whisper-large-v3-turbo-q8` and
  `whisper-small-q5`, with sizes and sha256 fingerprints read from Hugging Face. Which model is
  "recommended" depends on the language, so `for_language` puts the recommended one first per
  language.
- **Languages list.** Each language has a code, an English name and its own name (e.g.
  `hi`, "Hindi", "हिन्दी"). The first-run picker groups them: English first, then the rest
  alphabetically. Only languages marked as tested are shown.
- **Database, migration 2 (appended; migration 1 is never edited).** A new table
  `model_languages(model_id → models.id ON DELETE CASCADE, language, PRIMARY KEY(model_id, language))`.
  Existing rows are copied over from `models.language`, then that column is dropped.
  `installed_models(lang)` joins through the new table.
- **Whisper knows the language.** `WhisperEngine::load` takes the language code and passes it to
  `set_language`. `load_engine(info, dir, language)` passes it through. Parakeet v3 doesn't need
  to be told: it recognises its 25 languages on its own.
- **Text cleanup.** `clean_text` must keep non-Latin scripts and full-width punctuation unchanged.
  Tests cover Hindi, Arabic and Chinese.
- **Console.** At start-up, switch the console to UTF-8 (`SetConsoleOutputCP(65001)`) so typed
  Hindi, Arabic and Chinese show correctly in the terminal.
- **Switching language.** `--choose-model` becomes `--choose-language`, which asks for the
  language and then the model. `--choose-model` keeps working and asks only for the model.

### Testing each language
- **The check tool.** A developer tool, `examples/language_check.rs`, takes a language and a
  model.
- **Where the clips come from.** It takes 5 test clips from Google's FLEURS dataset (CC BY 4.0,
  pinned dataset commit `70bb2e84…`). It streams the start of that language's `test.tar.gz` and
  stops after 5 clips, so only a few MB are fetched. The expected text comes from `test.tsv`.
- **Where the clips go.** They're saved under `%LOCALAPPDATA%\mello\debug\fleurs\<lang>\`.
  They're never committed: `*.wav` is ignored and blocked by the privacy check.
- **Scoring.** Each clip is transcribed. Before comparing, both texts are lowercased and stripped
  of punctuation.
- **Pass rule.** The average must be:
  - word error rate ≤ 30%, or
  - character error rate ≤ 20% for Chinese, Japanese and Thai (written without spaces).

  It also prints the time per clip.
- **Results.** They're recorded in `docs/languages.md` (a table of language, model, error rate
  and time). Only languages that pass with their recommended model are marked tested and shown.
  A failing language is listed there with its numbers, and the owner is told.
- **Unit tests.** Plain tests cover the error-rate maths, the catalog rules (every language has
  1 to 3 models, exactly one recommended, URLs pinned, no Handy sources), migration 2 on a
  database that already holds English rows, and the language and model ordering. Tests that need
  models stay ignored by default.

## Constraints carried over

- **Original makers only.**
- **Fingerprints rechecked** on every load.
- **The only network use is a model download** the user chose; each one writes one `privacy_log`
  row.
- **Every dependency pinned with `=`**, and `Cargo.lock` committed.
- **Nothing private committed.**
- **A lesson for each block.**
- **Commits** as musahyderr with the noreply address.
- **Never merge to `main`** without the owner saying so.

## Left to the builder

- The exact English and native names of each language.
- How the check tool's output looks.
- Whether the check tool's tar reader is `tar` + `flate2` as dev-dependencies, pinned.
