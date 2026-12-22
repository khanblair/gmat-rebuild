# Task P1-02b2 fix: gaps against the spec

Worker: fix run. The first delivery is in `crates/app-core`.

## Files you may edit

`crates/app-core/src/actions.rs`, `action_run*.rs`, `action_dispatch.rs`, `crates/app-core/tests/run_actions.rs`, and a new `crates/app-core/tests/run_audit.rs`. Every file 500 lines or fewer. No new dependencies. Other workers are editing `crates/ui` and `crates/app-desktop`.

## Fix

1. In `run_as_user`, a `run.start` that fails its checks (no engine paths, or the mission cannot be inspected) writes no audit line, though the doc comment says run start is audited. Write a `Failed` line, as the ask path does.
2. `with_engine_paths` and `with_run_launcher` build a new registry, so a handle made before the call keeps the old one. Make every handle of a session always see the same registry, whatever the call order.

## Add the missing tests

Audit lines for a failed start, a failed stop and a mode change that cancels a pending run; a failed audit write at the moment of reserving a start launches nothing and frees the slot; no run folder exists at ask time; engine paths passed as arguments are refused; `auto` mode stops a run without asking (this is intended); status carries a follow error.

## Done when

Each item above has a test, earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p app-core -- --check`, `cargo clippy -p app-core -p app-cli --all-targets --offline -- -D warnings`, `cargo test -p app-core --offline`. Allowed commands: `cargo`, `ls`, `cat`, `grep`, `rg`, and no others. Do not run ignored tests. Never open `.env`.
