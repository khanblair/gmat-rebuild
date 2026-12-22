# Task P1-07 fix: review findings on permissions, audit log and undo

Worker: agy (fix run). Two reviews found these. The design choices are made; fix the cause of each.

## Files you may edit

`crates/app-core/src/**` and `crates/app-core/tests/**`. New files there are fine. Every file stays at 500 lines or fewer: `audit.rs` is near the limit, so move rotation and the atomic write into their own files.

## Permissions

1. `ActionApproval` is `Clone`, so a copy of an unused approval works a second time. Remove `Clone`.
2. An approval does not record the risk class, so one made for `edit` also allows `external`. Store the risk class and require an exact match.

## Audit log

3. A crash mid-write leaves a part line. The next record joins it and `read_all` then fails for the whole log. Start a new line when the file does not end in one. `read_all` and `export` skip bad lines and return how many they skipped.
4. A rotation that stopped half way leaves a gap, and the next one deletes a file it should keep. Shift only the files below the first free number. Delete the oldest only when no number is free. Test with `.1` and `.3` present and `.2` missing.
5. After the maximum is lowered, higher numbered files stay and are read out of order. Remove them at rotation.
6. `clear` replaces the active file first, so a failure leaves old rotated files in front. Delete rotated files oldest first, then replace the active file last. Test a failed removal and check that the active entries survive.
7. `AuditLog` is `Clone` with no lock, so two users of it lose entries at rotation or clear. Remove `Clone` and guard record, rotate, clear, read and export with one mutex inside. Callers share it through `Arc`. A second process writing the log is out of scope.
8. The audit log is created as 0600 on every path, `clear` included.

## Undo

9. Undoing a step whose file was never created (absent before and after) fails with `NotFound` and blocks every later undo.
10. After a `Conflict` or any other error the step stays on top for good. Add an explicit way to drop the top step.
11. When a recorded path has become a symlink to another file in the workspace, `commit_change` and `undo_last` act on that other file. The resolved path must equal the recorded one, else report a conflict.
12. The temporary file holds the content with default permissions until they are changed. When replacing a file, create the temporary file as 0600, then set the old permissions before the rename. A new file keeps the normal default.
13. `apply_write` overwrites a change made between reading the old content and the rename. Check the digest again just before the rename and return `Conflict`. Put the check in a small helper that a test can call without a race.

Out of scope: a parent folder swapped for a symlink between the check and the write. It needs directory handles. Name it in your report as not fixed.

## Done when

A test for each of 1 to 13 (for 1 and 2, the type itself may be the proof for 1), and the earlier tests still pass.

## Check

`cargo test -p app-core --offline`, `cargo fmt -p app-core --check`, `cargo clippy -p app-core --all-targets --offline -- -D warnings`.

## Rules for this run

- Read `AGENTS.md` (Workers section), `docs/code-standards.md` and `docs/security.md`.
- Allowed commands: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head`, `find`, pipes or chained commands.
- Other workers are editing other crates now. `cargo` may wait for the build lock: let it wait. A failure outside your files is theirs: report it and leave it.
- `Cargo.toml` files and `Cargo.lock` belong to the lead.
