# Lesson 07: The database: a tidy, private memory

Files: `src/db/mod.rs` (the tables), `src/db/repo.rs` (every query), `src/foreground.rs`.
See your history: `cargo run --example history`

## What a database is, in mello's terms

A **database** is a file that stores information in **tables**, like spreadsheets that can't get
messy. mello's is one file: `%LOCALAPPDATA%\mello\mello.db`, using **SQLite**, a tiny database
engine that lives inside our program (no server, no account, nothing online).

| Word | Meaning | Example in mello |
|---|---|---|
| **Table** | one kind of thing | `transcripts` = your dictations |
| **Row** | one item | one dictation |
| **Column** | one fact about each item | `text`, `latency_ms`, `app_name` |
| **Primary key** | the column that names each row uniquely | `transcripts.id` = 1, 2, 3… |
| **Foreign key** | a column that points at a row in another table | `transcripts.model_id` → `models.id` |

## Our six tables

```
 models ──────────────┐            settings      key → value (e.g. language = "en")
   id  (primary key)  │            meta          mello's own notes to itself
   family, language   │            privacy_log   every time mello went online, and why
   display_name …     │
   │                  │
   │ 1 model has      │ 1 model was used for
   │ many files       │ many dictations
   ▼                  ▼
 model_files        transcripts
   model_id → models.id (ON DELETE CASCADE)
   file_name, size_bytes, sha256
                      id, created_at, duration_ms, language,
                      model_id → models.id (ON DELETE SET NULL),
                      text, latency_ms, app_name
```

The two arrows show what happens when a model is deleted:
- **`ON DELETE CASCADE`**: its `model_files` rows are deleted too. A file list for a model that's
  gone makes no sense.
- **`ON DELETE SET NULL`**: your `transcripts` **stay**, and their `model_id` becomes empty. Deleting a
  model never deletes your history.

The test `deleting_a_model_removes_its_files_rows_and_keeps_history` proves both.

## Migrations: how the tables are made and changed

```rust
fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up("CREATE TABLE meta ...; CREATE TABLE settings ...; ..."),   // 1.
        // 2. (later) M::up("CREATE TABLE vocabulary ..."),
    ])
}
```

The database remembers which numbered step it has reached. On start-up, `open()` runs only the
steps it hasn't seen yet. The golden rule: **only add new steps at the end; never edit an old one.**
Someone whose file is at step 1 must always be able to reach step 5 by running 2, 3, 4, 5.

`open()` also switches on two things:
- `foreign_keys = ON`: SQLite ignores foreign keys unless asked. Without this, CASCADE wouldn't work.
- `journal_mode = WAL`: saving a dictation never blocks reading history at the same moment.

## `repo.rs`: every SQL statement in one place

Nothing else in mello writes SQL. The rest of the code calls plain functions:

```rust
repo::insert_transcript(&conn, &NewTranscript { text, latency_ms, app_name, .. })?;
repo::recent_transcripts(&conn, 20)?;
repo::set_setting(&conn, "language", &json!("en"))?;
```

Notice `?1, ?2, …` in the SQL:

```rust
conn.execute("INSERT INTO transcripts (... text ...) VALUES (?1, ?2, ...)", params![..., t.text, ...])
```

The values are passed **separately** from the SQL, never glued into it as text. So a dictation
containing quotes or SQL words (`'; DROP TABLE transcripts;`) is stored as plain text and can't
break anything. This is called a *parameterised query*.

`upsert_model` uses a **transaction**: the model row and all its file rows are saved together or
not at all, so a crash halfway can never leave a model with half its file list.

## Which app you dictated into

When you let go of Right Ctrl, `foreground_app()` asks Windows which window is in front, which
program owns it, and that program's file name, e.g. `notepad.exe` or `chrome.exe`. It's saved
with the dictation. Later this powers per-app modes (e.g. "in Gmail, make it professional").

## Privacy

- The database is **outside the code folder** and `*.db` is blocked by `.gitignore` *and* by the
  pre-commit check, so it can't reach GitHub.
- `privacy_log` exists so mello can always show you exactly when it used the internet. Today
  that's only model downloads (lesson 08).
- Later, the `text` column will be encrypted, as in the old design.

## Try it yourself

1. Run mello (`cargo run --release`) and dictate twice: once in Notepad, once in your browser.
2. Close it, then run `cargo run --example history`. You'll see something like:

   ```
   #2 2026-12-13T17:10:42Z  chrome.exe  spoke 3.1 s, waited 1.6 s, whisper-base-en
       testing in the browser
   #1 2026-12-13T17:10:20Z  notepad.exe  spoke 4.0 s, waited 1.9 s, whisper-base-en
       hello this is mello
   ```

   The time is in **UTC** (that's what the `Z` means). Your laptop's clock is UTC + 5:30, so
   17:10 UTC is 22:40 for you. Storing UTC keeps history correct even if you travel.
