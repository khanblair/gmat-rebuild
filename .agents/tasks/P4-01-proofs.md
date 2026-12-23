# P4-01 and P4-03, P1-01: tests that prove the done-when lines

Worker: Claude Haiku. Tests only. If a test would fail because the app is wrong, keep the test and say
so in your report; do not change app code.

## Goal

Read the lines for P1-01, P4-01 and P4-03 in `docs/build-plan.md`.

1. P4-01, nested sequences: a test that edits a command nested at least two levels deep (for example a
   `Maneuver` inside an `If` inside a `Target`), saves, and checks the script text: the edit is there,
   and every other line, name and comment is unchanged.
2. P4-03, script sync states: a table test over every sync state and every action that can replace or
   drop the script text, asserting that unsaved text is never lost without a prompt. Take the states and
   actions from the code (`script_gate.rs`, `script_pane/`), not from this brief.
3. P1-01: a test marked `#[ignore]` like the others in `run_real_engine_tests.rs` that kills the real
   host during a run with the window open, and checks the run ends as run-error and the window stays.

## Files you may edit

New files under `crates/app-desktop/src/` (`mission_nested_tests.rs`, `script_state_table_tests.rs`,
`run_kill_live_tests.rs`), the `mod` lines for them in `crates/app-desktop/src/main.rs`, and
`tests/fixtures/` for new `.script` files.

## Done when

The three tests exist and follow how the neighbouring tests are written.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
