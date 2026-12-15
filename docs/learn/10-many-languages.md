# Lesson 10: One model, many languages

Files: `src/catalog.rs`, `src/db/mod.rs` (migration 2), `src/db/repo.rs`.

## The idea

Until now every model in mello's list had **one** language. But some models speak many:

| Model | Languages | Download |
|---|---|---|
| Parakeet v3 | 24 European languages | 670 MB, once |
| Whisper large-v3 turbo | 36 languages | 574 MB, once |
| Parakeet v2 (yours) | English only | 670 MB |

If you switch from German to Polish, mello should **not** download Parakeet v3 again: the file
on your laptop already speaks Polish.

So in `catalog.rs`, each model now lists every language it serves, and separately the languages
it is the **recommended** pick for:

```rust
ModelInfo {
    id: "whisper-large-v3-turbo-q5",
    languages: WHISPER_LANGS,             // can do 36 languages
    recommended_for: WHISPER_ONLY_LANGS,  // the pick for Hindi, Urdu, Arabic… (12)
    ...
}
```

Why two lists? For **German**, Whisper turbo *works*, but Parakeet v3 is faster, so Parakeet is
recommended and Whisper is the second choice. For **Hindi**, Parakeet can't help, so Whisper
turbo is the recommended one.

`for_language("de")` collects the models that serve German, puts the recommended one first and
keeps the rest in catalog order: Parakeet v3, Whisper turbo, Whisper small. Always at most 3.

That's what the catalog *could* offer. What mello actually shows is `offered_for("de")`: only the
pairs that passed the real-speech test (`PASSED_CHECK`, results in `docs/languages.md`). For
German that's Parakeet v3 alone, because the others were never tested on German. A pair that
failed, or wasn't tested, stays hidden. That's "fail closed": not knowing counts as no.

## A join table

The database used to store one language per model, in a column of `models`. One column can't
hold "24 languages", so there's a new table:

```
 models                 model_languages               (one row per pair)
   id  ◄──────────────    model_id  ─┐
   family                 language   ┘ PRIMARY KEY (both together)
   display_name …
                          e.g. parakeet-tdt-0.6b-v3 | de
                               parakeet-tdt-0.6b-v3 | pl
                               parakeet-tdt-0.6b-v3 | uk   … 24 rows
```

This is called a **join table**: it joins two things (models and languages) in a
*many-to-many* way. A model has many languages, and a language (German) has many models.

Finding "which installed models speak German?" now **joins** the two tables:

```sql
SELECT m.id, ... FROM models m
JOIN model_languages l ON l.model_id = m.id
WHERE l.language = 'de'
```

`ON DELETE CASCADE` on `model_languages` means that deleting a model removes its language rows
too, just like `model_files` (lesson 07).

## Migration 2: changing a real person's file safely

Your `mello.db` already exists, with your dictations in it. Migration 2 upgrades it in place:

```sql
CREATE TABLE model_languages (...);
INSERT INTO model_languages (model_id, language) SELECT id, language FROM models;  -- copy over
ALTER TABLE models DROP COLUMN language;      -- now stored in the new table
ALTER TABLE models DROP COLUMN recommended;   -- now comes from the catalog
```

The order matters: **copy first, then drop**. If the copy came second, your English models'
language would be gone before it was saved.

Migration 1 was **not edited**. Your file has already run migration 1; mello sees "this file is at
step 1" and runs only step 2. Someone installing fresh runs 1 then 2 and ends up in the same place.

Two checks proved it's safe:
- The test `migration_2_keeps_english_install_and_history` builds a step-1 database exactly like
  yours, upgrades it, and checks the English model and the history are still there.
- A **copy** of your real `mello.db` was upgraded. All 6 dictations and both models were kept.
  The copy was then deleted, because it held your dictations.

## Try it yourself

Run `cargo run --release -- --choose-language` and pick German. If you later switch to Polish,
mello will say the model is *already downloaded*.

## Recommending a model that suits the laptop

The best model isn't always the right one. Whisper turbo on an old 4 GB laptop would take so long
that dictation feels broken. So before showing the model list, mello looks at the laptop
(`src/hardware.rs`):

| What | How mello reads it | Why it matters |
|---|---|---|
| Threads | `available_parallelism()` | Models split their maths across threads |
| Memory | `GlobalMemoryStatusEx` (Windows) | A 670 MB model needs room to load |
| AVX2 | `is_x86_feature_detected!("avx2")` | Fast maths instructions most speech code relies on |

It turns those into a grade. (Why 7 and 11, not 8 and 12? Windows reports the memory you can
*use*, which is a little less than what's printed on the box: an 8 GB laptop shows about 7.8.)

```rust
if ram_gb < 7.0 || cores < 4 || !avx2 { Power::Low }
else if cores >= 8 && ram_gb >= 11.0  { Power::High }
else                                  { Power::Medium }
```

Every model in the catalog has a **weight**: Light (the small Whisper models), Medium (Parakeet,
Whisper turbo) or Heavy (Whisper turbo in high precision). `recommended_for(lang, power)` keeps the
catalog's pick if the laptop can carry it, otherwise it walks down that language's list to the
best lighter model:

| Laptop | Hindi gets | German gets |
|---|---|---|
| Strong (yours: 12 threads, 16 GB, AVX2) | Whisper turbo, high precision | Parakeet v3 |
| Medium | Whisper turbo, compressed | Parakeet v3 |
| Low (e.g. 4 GB, or no AVX2) | Whisper turbo, compressed, with a "expect a wait" note | Parakeet v3 |

On a low-power laptop, why not Whisper small for Hindi? Because it failed the real-speech test:
it got 65% of words wrong. A slow right answer beats a fast wrong one, so when no light model
has passed, mello picks the lightest one that did and warns about the wait.

Nothing is hidden: the other models are still listed underneath, so anyone can pick a bigger one.
mello prints what it found, e.g. *This laptop: 12 threads, 16 GB memory, fast maths (AVX2): strong.*
