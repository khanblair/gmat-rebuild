# Task P1-03 fix: review findings on run outcomes

Worker: fix run (Codex `gpt-6-sol`). The first delivery is in `crates/app-core`. The findings below are confirmed: fix their cause.

## Files you may edit

`crates/app-core/src/**` and `crates/app-core/tests/**`. No manifest changes, no `unsafe`, every file 500 lines or fewer. `crates/app-cli` is being written against `RunStore`, `RunTracker`, `follow` and `RunRecord` right now: keep their public signatures and fields. Other workers are editing `engine-host`, `crates/ui` and `crates/app-desktop`.

## Findings

1. High, `script_facts.rs` `lex`: a newline becomes a space and only `;` ends a statement. GMAT ends a statement at a newline unless the line ends with `...`, and `While`, `If` and `Target` blocks are often written without `;`. So `Create GmatFunction`, `Target`, `Optimize`, loops and `ShowProgress = false` can be swallowed by the line before, and a run is recorded `completed` when it must be `unverified`. A newline ends a statement; `...` still joins lines.
2. High, `run_store.rs`: the hash and facts come from one read at `create()`, but the host loads the original script and includes later. If any of them changed by the end of the run, the outcome must not be `completed`: record `unverified` with a reason. Keep `RunTracker` free of I/O.
3. Medium, `action_search.rs`: the size caps use the metadata length, then `fs::read` reads without a bound. Read at most the cap plus one byte and count the bytes really read.
4. Low, `workspace_guard.rs`: with `HOME` unset the home folder check is skipped. Refuse the workspace when the home folder is unknown.
5. Low, `runs.rs`: an `Ended` with status completed but an engine status other than 1 must give run-error.

## Done when

A test for each finding that fails without the fix (for 1: scripts with no semicolons for a function, a solver inside `While`, and `ShowProgress`). Earlier tests pass and none is removed or weakened.

## Checks (only these)

`cargo fmt -p app-core -- --check`, `cargo test -p app-core --offline`, `cargo clippy -p app-core --all-targets --offline -- -D warnings`. Never open `.env`.
