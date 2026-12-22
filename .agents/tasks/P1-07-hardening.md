# Task P1-07 hardening: keep file work inside the workspace

Closes the tracker security row from the P1-03 review, due before P1-11.

## Files you may edit

`crates/app-core/src/**`, `crates/app-core/tests/**`. Every file 500 lines or fewer (move code out before adding to a nearly full file). `rustix` (feature `fs`) and `libc` are already dependencies; no others. `app-core` forbids unsafe code; keep it so. Other workers are editing `engine-host`, `crates/ui` and `crates/app-desktop`.

## Read

`docs/security.md` (workspace boundary, sandboxing), `docs/code-standards.md`, `crates/app-core/src/{safe_file,atomic_write,undo,run_store,action_search,audit,workspace_guard}.rs`.

## Work

1. Undo, run records and search: open each folder level relative to an open handle on the workspace, without following links, and do the read, write, rename or remove through that handle. A folder that changes to a link during the operation gives an error and nothing outside the workspace is touched. Share one helper.
2. `RunStore::save` accepts only a record that belongs to that store: a well formed run id whose folder is in the store.
3. Two different oversized argument values get two different audit digests.
4. `safe_file::relative_parts` refuses a `.` component anywhere except a leading one if the existing tests need it; say what you chose.

## Done when

Tests cover: each of the three operations with a folder level replaced by a link before the file step (nothing outside changes); a foreign record refused by `save`; the two digests differ; the `.` case. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p app-core -- --check`, `cargo clippy -p app-core -p app-cli --all-targets --offline -- -D warnings`, `cargo test -p app-core -p app-cli --offline`. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. Do not run ignored tests. Never open `.env`.
