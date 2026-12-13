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

Nothing to run yet: the language picker comes in Task 4. Once it's in, run
`cargo run --release -- --choose-language` and pick German. If you later switch to Polish,
mello will say the model is *already downloaded*.
