# Task P1-02b1 fix: run registry findings

Worker: fix run on a first delivery. Fix the cause of each finding in the existing code.

## Files you may edit

`crates/app-core/src/run_registry.rs`, `run_registry_tests.rs`, `run_store.rs`, and new files named `crates/app-core/src/run_*.rs`. Every file 500 lines or fewer (`run_registry.rs` is at 482, so split it). No new dependencies. Read `.agents/tasks/P1-02b1.md` for the design.

## Findings (all confirmed)

1. `Drop` relies on `Arc::strong_count`. The follow thread upgrades a `Weak` for a moment, and two clones can drop at once, so live runs are sometimes never stopped. Fix: an owner guard that only `RunRegistry` values hold; its `Drop` stops every live run and joins the threads. Follow threads never hold the guard.
2. Finished thread handles are never removed. Join and drop finished ones when a run starts.
3. With engine paths missing, a run folder and record are still made. Check the paths before anything is created.
4. `status` returns the stored record for live runs, and a run ending between the two reads looks unfinished and not live. Check the live map first and return the tracker's record for a live run; otherwise load from the store (the follower saves before it removes the live entry).
5. `stop` saves the record and can be overwritten by an older snapshot from the follower. Remove that save; the follower saves state changes.
6. A panic in the follow thread leaks the slot and the live entry. Release them from a drop guard.
7. `read_bounded` in `run_store.rs` opens any file type, so a FIFO swapped for an include blocks the follower and `Drop` forever. Refuse anything that is not a regular file before opening it.
8. `start_reserved` accepts a slot from another registry and corrupts both counts. Refuse it with a typed error.
9. The host is given `validated.resolved` while the hash is of the canonical `mission_file`. Give the host the canonical path.
10. `RunInspection` has public fields, so a caller can drop `include_hashes`. Make the fields private and add read accessors.
11. The slot tests pass at any count below 4. After a release, assert that exactly 4 reserves succeed and the fifth fails.

## Done when

A test for each finding that would fail without the fix (for 1, drop one clone while another is alive, then the last one, and see the stop). No test can block forever. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p app-core -- --check`, `cargo clippy -p app-core --all-targets --offline -- -D warnings`, `cargo test -p app-core --offline`. Allowed commands: `cargo`, `ls`, `cat`, `grep`, `rg`. Do not run ignored tests. Never open `.env`.
