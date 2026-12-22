# Task: RunToolbar and RunOutcomeBadge

Worker: Gemini Helium.

## Goal

The toolbar shows where the current run is, and an ended run shows its outcome with an icon and a word. Interface only: no engine, no `app-core`. Real runs are wired in a later task.

## Files you may edit

`crates/ui/src/**`, `crates/app-desktop/src/**`, `assets/**`. Every file 500 lines or fewer (`shell.rs` is at 473). No new dependencies. Other workers are editing `crates/app-core` and `engine-host`; if a build fails there, report it and leave it.

## Read

`docs/ui-rules.md` (run status, keyboard, empty and loading states), `docs/ui-tokens.md`, `docs/ui-registry.md` (`RunToolbar`, `RunOutcomeBadge`), `docs/code-standards.md`, `crates/app-desktop/src/panels/toolbar.rs`, and `crates/app-core/src/runs.rs` for the meaning of states and outcomes (copy the meaning into plain types in `ui`; do not depend on `app-core`).

## Work

- Plain run state in `ui`: idle, queued, loading, running, paused, stopping, ended with an outcome (completed, unverified, not converged, load error, run error, stopped), with an optional detail line and duration.
- The toolbar enables only what the state allows (run when idle or ended; pause and resume while running or paused; stop while queued, loading, running or paused) and says the state in words. A disabled button says why.
- `RunOutcomeBadge`: icon and word per outcome, never colour alone. Only `completed` looks successful. `unverified` and `not converged` must not.
- Until wired, pressing Run keeps the current "not available yet" notice. A test-only setter drives the other states.

## Done when

Tests cover, for every state, which buttons are enabled and the words shown, and for every outcome its word and icon; disabled buttons cannot be triggered by keyboard; long detail text wraps at the minimum window width. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Never open `.env`.
