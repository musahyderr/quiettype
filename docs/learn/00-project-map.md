# Lesson 00: The project map

Before any speech code, here's how the project is laid out, where its data goes, and how
private things are kept out of GitHub.

## Rust words you'll see everywhere

| Word | What it means here |
|---|---|
| **Cargo** | Rust's helper tool. It downloads libraries, builds the code and runs the tests. You talk to it with `cargo build`, `cargo test` and `cargo run`. |
| **Crate** | A Rust project or library. Ours is called `mello`. The libraries we borrow (like `anyhow`) are crates too. |
| **`Cargo.toml`** | The crate's ID card: its name, plus the list of crates it depends on, each pinned to an exact version with `=` so nothing upgrades behind our back. |
| **`Cargo.lock`** | Cargo's record of the exact version of *every* library, including the libraries our libraries use. We commit it so every build is identical. |
| **`src/lib.rs`** | The library: all the real code, split into modules. |
| **`src/main.rs`** | The program you run. It stays small and just calls into the library. |
| **Module (`mod`)** | One file, one job. `pub mod paths;` in `lib.rs` means "there is a file `paths.rs`, and other code may use it". |
| **Test (`#[test]`)** | A small function that checks one fact about the code. `cargo test` runs them all. |

## The map

```
mello/
├── Cargo.toml         ID card + pinned libraries
├── src/
│   ├── lib.rs         lists the modules
│   ├── main.rs        the program you run
│   ├── paths.rs       where data lives            ← built in this lesson
│   ├── hotkey.rs      Right Ctrl listener          (lesson 01)
│   ├── audio/         microphone + audio cleanup   (lessons 02, 03)
│   ├── stt/           speech-to-text engines       (lessons 04, 09)
│   ├── typing.rs      puts text at the cursor      (lesson 05)
│   ├── pipeline.rs    joins it all up              (lesson 06)
│   ├── db/            the database                 (lesson 07)
│   ├── catalog.rs     list of models               (lesson 08)
│   └── download.rs    safe model downloads         (lesson 08)
├── examples/          small programs to try one block at a time
├── scripts/           the privacy check
└── docs/learn/        these lessons
```

## Where the app keeps its data

Not in the code folder. Everything the app saves goes in:

```
%LOCALAPPDATA%\Quiet Type\   (called mello up to 1.1.3)
├── quiet-type.db the database (your dictation history)
├── models\       downloaded speech models (hundreds of MB)
└── debug\        test recordings
```

Why outside? Two reasons: anything inside the code folder could get pushed to GitHub by
accident, and models are far too big for git.

`src/paths.rs` decides that folder. The lines that matter:

```rust
pub fn data_dir() -> PathBuf {
    let dir = resolve_data_dir(
        std::env::var_os("MELLO_DATA_DIR"),   // 1. a test or experiment can point it elsewhere
        std::env::var_os("LOCALAPPDATA"),     // 2. otherwise Windows' per-user app folder
    );
    let _ = std::fs::create_dir_all(&dir);    // 3. make the folder if it isn't there yet
    dir
}
```

- `PathBuf` is Rust's type for a file path.
- `std::env::var_os("LOCALAPPDATA")` asks Windows for `C:\Users\<you>\AppData\Local`.
- The choosing happens in a separate function, `resolve_data_dir`, which takes the two values
  as inputs. That keeps it easy to test: the tests hand it made-up values and check the answer,
  without touching your real settings.

## Keeping private things out of GitHub

Two layers protect you:

1. **`.gitignore`** tells git to never even notice databases, recordings, models, build output
   and `.env` files.
2. **`scripts/check-private.ps1`** runs before every commit, because git calls it as a
   "pre-commit hook". It blocks the commit if a file:
   - is a database, recording or model file,
   - is bigger than 5 MB, or
   - contains something that looks like a token, a private key or a personal email address.

We tested it by trying to commit a fake database and a fake GitHub token. Both were blocked.

Hooks live inside the hidden `.git` folder, which isn't pushed, so after a fresh clone you
reinstall the check once:

```powershell
powershell -File scripts/install-hooks.ps1
```

## Try it yourself

```powershell
cd mello
cargo test        # runs every test; look for "test result: ok"
cargo run         # prints where the data folder is
```

Then break a test on purpose: in `src/paths.rs`, change `"quiet-type.db"` to `"other.db"` and run
`cargo test` again. Read the failure message, then change it back. Seeing a test catch a
mistake is the whole point of having tests.
