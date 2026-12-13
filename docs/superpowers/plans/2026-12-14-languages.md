# More Languages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** About 37 languages: the 25 Parakeet v3 languages plus 12 more through Whisper. Each
language gets about 3 models, one recommended, and is offered only after passing a test on 5
real FLEURS clips.

**Architecture:** Catalog entries list the languages a model serves (one download, many
languages). Migration 2 moves the language out of `models` into a `model_languages` table. Whisper
is told the language; Parakeet v3 isn't. A developer-only check tool streams 5 FLEURS clips per
language and scores them by word or character error rate. Only languages that pass are listed.

**Tech Stack:** Existing crate; new dev-dependencies `tar` and `flate2` (pinned with `=`).

**Spec:** `docs/specs/2026-12-14-languages-design.md`

## Owner additions (2026-12-14, after the plan was approved)

- **Recommend by laptop power (Task 6).** mello checks the laptop's cores, memory and AVX2 and
  recommends a model that will run well on it, not just the best one.
- **Cross-check with Quiet Type.** The owner's strategy (`musahyderr/orbit`,
  `docs/strategy/2026-12-03-orbit-ceo-strategy.md`) is "South Asian languages first: English,
  Hindi, Urdu, mixed speech", and the old app shipped English, Hindi and Urdu. So **Hindi and
  Urdu are priority languages**:
  - They are checked first in Task 5.
  - If the recommended model fails the bar, every other model for them is tried, and the best
    passing one becomes recommended.
  - They are hidden only if every model fails, and the owner is told.
  - The check tool also accepts the owner's own clips, the old Quiet Type MODEL-TEST layout:
    a folder of `<lang>-N.wav` files, each with a matching `<lang>-N.txt`.
- Nothing is copied from Quiet Type's code; only its decisions are carried over.
  - The old licence rule still holds: only CC BY 4.0, Apache-2.0 or MIT models. Every model in
    this plan passes it.
  - The rest stays for later phases: Hinglish, Bridge, encryption, the privacy receipt and the
    mercury design.

## Global Constraints

- Models come from the original makers only: `ggerganov/whisper.cpp` at commit
  `5359861c739e955e79d9a303bcbc70fb988958b1`, and
  `csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` at commit
  `ed5d745623472f97cfc2e6c2916ee248798fc5a8`. URLs are pinned with `/resolve/<commit>/` and carry
  sha256 fingerprints.
- English is unchanged: Parakeet v2 (recommended), Whisper small.en, Whisper base.en.
- At most 3 models per language, exactly one recommended. The `.en` models are never offered for
  other languages.
- The database changes only through appended migrations. Migration 1 is never edited.
- The only network use in the app is a model download the user chose, writing one `privacy_log`
  row. FLEURS fetching lives only in `examples/language_check.rs`.
- Nothing private is committed: clips go to `%LOCALAPPDATA%\mello\debug\fleurs\`, and `*.wav` is
  ignored.
- Every dependency is pinned with `=`, and `Cargo.lock` is committed.
- A lesson per block: `docs/learn/10-many-languages.md` and `docs/learn/11-whisper-languages.md`.
- Commit as musahyderr with the noreply address. Push at the end. Never merge to `main` without
  the owner.

- Recommendations never pick a model the laptop can't run well (Task 6).

## Review Focus

1. **The owner's existing English `mello.db`** (one migration, `models.language` filled, history)
   upgrades with no loss: history kept, installed models still found for `en`. Test
   `migration_2_keeps_english_install_and_history` (Task 2).
2. **Switching to a language whose model is already installed** must not download again. Test
   `installed_v3_serves_every_v3_language` (Task 2).
3. **A saved model that doesn't serve the newly chosen language** must not be reused. Test
   `saved_model_for_other_language_is_not_reused` (Task 4).
4. **Non-Latin text** passes through `clean_text` unchanged, and sound tags are still removed.
   Test `clean_text_keeps_other_scripts` (Task 3).
5. **A `.en` Whisper model** must never be offered for a non-English language. Test
   `english_only_models_serve_only_english` (Task 1).

---

## File map

```
src/catalog.rs       languages: &[&str]; new models; recommended per language
src/languages.rs     NEW: Language { code, english, native, tested }; LANGUAGES; find()
src/db/mod.rs        migration 2
src/db/repo.rs       ModelRow.languages; upsert writes model_languages; installed_models joins
src/download.rs      upsert with languages
src/stt/whisper.rs   load(model_id, path, language)
src/stt/mod.rs       load_engine(info, dir, language)
src/typing.rs        clean_text tests for other scripts
src/console.rs       NEW: use_utf8()
src/setup.rs         grouped language pick; --choose-language
src/score.rs         NEW: word_error_rate, char_error_rate, normalise
src/main.rs          console::use_utf8; flags; language into load_engine
examples/language_check.rs  NEW: FLEURS fetch + score
docs/languages.md    NEW: results table
docs/learn/10-many-languages.md, docs/learn/11-whisper-languages.md
```

---

### Task 1: The catalog serves many languages

**Files:** Modify `src/catalog.rs`, `src/setup.rs` (callers), `src/download.rs` (callers).

**Interfaces:**
- Produces:
  - `ModelInfo { …, languages: &'static [&'static str], recommended_for: &'static [&'static str], … }`.
    The `language` and `recommended` fields are removed.
  - `ModelInfo::serves(&self, lang: &str) -> bool`
  - `ModelInfo::recommended_in(&self, lang: &str) -> bool`
  - `catalog::for_language(lang) -> Vec<&'static ModelInfo>` (recommended first, then catalog order)
  - The constants `PARAKEET_V3_LANGS`, `WHISPER_ONLY_LANGS`

New entries (sizes and sha256 from Hugging Face; tokens.txt hashed locally):

| id | file(s) | bytes | sha256 |
|---|---|---|---|
| `parakeet-tdt-0.6b-v3` | encoder.int8.onnx | 652282294 | 1afbe69c1ffdabee94755f42e4daf1d93549131a3da11356bda84fcef0f2c479 |
| | decoder.int8.onnx | 11845274 | 0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5 |
| | joiner.int8.onnx | 6355277 | cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98 |
| | tokens.txt | 93939 | d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d |
| `whisper-large-v3-turbo-q5` | ggml-large-v3-turbo-q5_0.bin | 574041195 | 394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2 |
| `whisper-large-v3-turbo-q8` | ggml-large-v3-turbo-q8_0.bin | 874188075 | 317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1 |
| `whisper-small-q5` | ggml-small-q5_1.bin | 190085487 | ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb |

Which model serves which languages:
- **`parakeet-tdt-0.6b-v3`:** serves the 24 non-English v3 languages and is recommended for all of
  them. English stays on v2, so v3 doesn't list `en`.
- **`whisper-large-v3-turbo-q5`:** serves those 24 plus the 12 Whisper-only languages, and is
  recommended for the 12.
- **`whisper-large-v3-turbo-q8`:** serves only the 12.
- **`whisper-small-q5`:** serves those 24 plus the 12.

This gives 3 models for every language.

- [ ] **Step 1: Write the failing tests.**
  - `every_language_has_one_to_three_models_one_recommended` (loops over all codes)
  - `english_only_models_serve_only_english`
  - `english_unchanged` (ids in order: v2, small.en, base.en)
  - `hindi_offers_turbo_first`
  - `german_offers_parakeet_v3_first`
  - Keep `catalog_has_no_handy_sources_and_every_file_is_pinned`.
- [ ] **Step 2: Run `cargo test catalog`.** Expected: FAIL (fields missing).
- [ ] **Step 3: Implement it.** Update the callers in setup and download. For now upsert passes
  `languages[0]`; Task 2 replaces that.
- [ ] **Step 4: Run `cargo test`.** Expected: PASS.
- [ ] **Step 5: Commit** "Catalog: one model serves many languages; Parakeet v3 and multilingual Whisper".

### Task 2: Migration 2, model_languages

**Files:** Modify `src/db/mod.rs`, `src/db/repo.rs`, `src/download.rs`, `src/setup.rs` (its test).

**Interfaces:**
- Produces: `ModelRow { id, family, display_name, licence, source_url, languages: Vec<String> }`
  (`language` and `recommended` removed); `upsert_model` writes `model_languages`;
  `installed_models(conn, lang)` joins through it.

- [ ] **Step 1: Write the failing tests.**
  - `migration_2_keeps_english_install_and_history`: build a database with only migration 1
    applied, insert a model with `language = 'en'` and a transcript, then open it with `open()`.
    The model is listed for `en` and the transcript is still there.
  - `installed_v3_serves_every_v3_language`
  - `fresh_db_has_every_table_and_reopens`, with `model_languages` added to the expected list.
- [ ] **Step 2: Run `cargo test db::`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** Append the migration:
  - create `model_languages`
  - `INSERT INTO model_languages SELECT id, language FROM models`
  - `ALTER TABLE models DROP COLUMN language`
  - `ALTER TABLE models DROP COLUMN recommended` (recommended now comes from the catalog)
- [ ] **Step 4: Run `cargo test`.** Expected: PASS.
- [ ] **Step 5: Write `docs/learn/10-many-languages.md`.** Cover: one model serves many
  languages; a migration on a real user's file; join tables.
- [ ] **Step 6: Commit** "Database: model_languages (migration 2)".

### Task 3: Whisper is told the language; scripts and console

**Files:** Modify `src/stt/whisper.rs`, `src/stt/mod.rs`, `src/typing.rs`; create
`src/console.rs`; modify `src/main.rs` and the examples (`compare`, `transcribe_file`).

**Interfaces:**
- Produces:
  - `WhisperEngine::load(model_id: &str, path: &Path, language: &str) -> Result<Self>`
  - `stt::load_engine(info, dir, language: &str)`
  - `console::use_utf8()` (a no-op off Windows)

- [ ] **Step 1: Write the failing tests.**
  - `clean_text_keeps_other_scripts`:
    - `"नमस्ते दुनिया"`, `"مرحبا بالعالم"` and `"你好，世界。"` pass through unchanged
    - `"[BLANK_AUDIO] नमस्ते"` becomes `"नमस्ते"`
  - `english_model_refuses_other_language`: `load_engine` of a `.en` model with `"hi"` is an error
    that names the language. It checks before touching the file, so no model is needed.
- [ ] **Step 2: Run `cargo test`.** Expected: FAIL.
- [ ] **Step 3: Implement it.** Use `set_language(Some(lang))`. Call `console::use_utf8()` first
  in `main`, then `SetConsoleOutputCP(65001)`. Add the needed `windows` feature (`Win32_System_Console`).
- [ ] **Step 4: Run `cargo test`.** Expected: PASS.
- [ ] **Step 5: Write `docs/learn/11-whisper-languages.md`.** Cover: why Whisper is told the
  language; `.en` models; UTF-8 in the console.
- [ ] **Step 6: Commit** "Whisper speaks the chosen language; UTF-8 console".

### Task 4: Language list and picker

**Files:** Create `src/languages.rs`; modify `src/setup.rs` and `src/main.rs`.

**Interfaces:**
- Produces:
  - `pub struct Language { code: &'static str, english: &'static str, native: &'static str, tested: bool }`
  - `languages::LANGUAGES` (37 entries, `en` first)
  - `languages::find(code)`
  - `languages::offered() -> Vec<&'static Language>` (`tested` only; `en` first, then by English name)
  - `setup::choose(conn, ask_language: bool, ask_model: bool)`

- [ ] **Step 1: Write the failing tests.**
  - `every_catalog_language_is_in_the_list_and_back`
  - `english_is_first_then_alphabetical`
  - `untested_languages_are_hidden`
  - `saved_model_for_other_language_is_not_reused`: saved model `parakeet-tdt-0.6b-v2-en` and a
    language switched to `de`, so `choose` must not return v2. Test it through a pure helper,
    `saved_model_if_it_serves(lang, saved_id, installed) -> Option<&ModelInfo>`.
- [ ] **Step 2: Run the tests.** Expected: FAIL.
- [ ] **Step 3: Implement it.**
  - Only `en` starts with `tested: true`; Task 5 sets the rest.
  - `--choose-language` forgets both `language` and `model_id`.
  - `--choose-model` forgets only `model_id`.
- [ ] **Step 4: Run `cargo test`.** Expected: PASS.
- [ ] **Step 5: Commit** "Language list and picker; --choose-language".

### Task 5: Language check on real speech

**Files:** Create `src/score.rs`, `examples/language_check.rs` and `docs/languages.md`; modify
`src/languages.rs` (the `tested` flags) and `Cargo.toml` (dev-dependencies `tar`, `flate2`).

**Interfaces:**
- Produces:
  - `score::normalise(&str) -> String`: lowercase; punctuation removed, including `।`, `،`, `。`, `，`
  - `score::word_error_rate(reference, hypothesis) -> f32`
  - `score::char_error_rate(reference, hypothesis) -> f32`
  - Both use Levenshtein distance divided by the reference length.

- [ ] **Step 1: Write the failing tests.**
  - `identical_is_zero`
  - `one_wrong_word_in_four_is_quarter`
  - `char_rate_ignores_spaces`
  - `normalise_strips_punctuation_in_every_script`
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement `score.rs`.**
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Write the check tool.** `language_check <lang|all> [model_id]`:
  - Reads `test.tsv` and streams `audio/test.tar.gz` from `google/fleurs` at commit
    `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, stopping after 5 clips that are in the tsv.
  - Caches the clips in `debug/fleurs/<lang>/`.
  - Transcribes each clip with the given model, or the recommended one.
  - Prints the error rate, the pass/fail result and ms per clip.
  - The FLEURS config map lives in the tool:
    - European: `bg_bg hr_hr cs_cz da_dk nl_nl et_ee fi_fi fr_fr de_de el_gr hu_hu it_it lv_lv lt_lt mt_mt pl_pl pt_br ro_ro sk_sk sl_si es_419 sv_se ru_ru uk_ua`
    - The 12: `hi_in ur_pk ar_eg cmn_hans_cn ja_jp ko_kr tr_tr id_id vi_vn fa_ir th_th bn_in`
  - Pass rule: WER ≤ 0.30, or CER ≤ 0.20 for `zh ja th`.
- [ ] **Step 6: Run it on every language** with its recommended model, into a data folder under
  `target/` (models downloaded there).
- [ ] **Step 7: Record the results.** Write them in `docs/languages.md`. Set `tested: true` for
  every language that passed; list the ones that failed with their numbers.
- [ ] **Step 8: Run `cargo test`.** Expected: PASS.
- [ ] **Step 9: Commit** "Language check on FLEURS; mark tested languages". Push.

### Task 6: Recommend by laptop power

**Files:** Create `src/hardware.rs`; modify `src/catalog.rs` and `src/setup.rs`.

**Interfaces:**
- Produces:
  - `hardware::Laptop { cores: usize, ram_gb: f32, avx2: bool }`
  - `hardware::detect() -> Laptop` (`available_parallelism`, `GlobalMemoryStatusEx`,
    `is_x86_feature_detected!("avx2")`)
  - `Laptop::power() -> Power { Low, Medium, High }`:
    - Low: RAM < 8 GB, fewer than 4 threads, or no AVX2
    - High: at least 8 threads and at least 12 GB
    - Medium: anything else
  - `ModelInfo.weight: Weight { Light, Medium, Heavy }`:
    - Light: small/base Whisper
    - Medium: Parakeet v2/v3, turbo-q5
    - Heavy: turbo-q8
  - `catalog::recommended_for(lang, power) -> &'static ModelInfo`: the catalog's recommended model
    if its weight suits the power, else the best lighter model for that language
  - `setup` marks that model "(recommended for this laptop)" and lists it first

- [ ] **Step 1: Write the failing tests.**
  - `low_power_laptop_gets_a_light_model` (Hindi + Low gives `whisper-small-q5`; English + Low
    gives a Light English model)
  - `strong_laptop_gets_the_catalog_choice`
  - `power_levels` (table: 4 GB/8 threads/avx2 gives Low; 16 GB/12/avx2 gives High; 8 GB/4/avx2
    gives Medium; 16 GB/12/no avx2 gives Low)
  - `detect_reads_this_machine` (cores ≥ 1, RAM > 0)
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement it.** The setup line shows what was found, e.g. "This laptop: 12
  threads, 16 GB memory, fast maths (AVX2): strong."
- [ ] **Step 4: Run `cargo test`.** Expected: PASS.
- [ ] **Step 5: Add a section to lesson 10.** How mello reads the laptop's power.
- [ ] **Step 6: Commit** "Recommend a model that suits the laptop". Push.

---

## Done when

- `cargo test` passes, and `cargo test -- --include-ignored` passes with the models installed.
- On the owner's real `mello.db`, `--choose-language` offers the tested languages. Picking
  German downloads Parakeet v3 and types German; English still works and the history is kept.
- `docs/languages.md` lists every language with its numbers.
- Lessons 10 and 11 exist.
