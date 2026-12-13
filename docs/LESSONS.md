# Lessons

One entry per surprise: what happened, why, the fix, and the rule that prevents it next time.

## 2026-12-13: lost the D: drive
- **What happened:** the D: drive died and took the local Quiet Type checkout and its build files with it.
- **Why:** the only local copy lived on one disk.
- **Fix:** the code was on GitHub, so nothing was lost.
- **Rule:** push at the end of every working session. Never keep the only copy on one disk.

## 2026-12-13: Cargo still pointed at the dead drive
- **What happened:** the first `cargo test` failed with "Cannot create a file when that file already exists".
- **Why:** `~/.cargo/registry` and `~/.cargo/git` were junctions (folder shortcuts) to `D:\cargo-cache`, which died with the D: drive.
- **Fix:** removed the two junctions. Cargo recreated them as normal folders on C:.
- **Rule:** after losing a drive, search for links and settings that point at it (`Get-ChildItem -Force | Where LinkType`) before blaming the code.
