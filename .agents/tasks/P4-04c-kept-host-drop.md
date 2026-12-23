# P4-04c: the kept run host must survive a release of the script pane's session copy

Worker: Codex gpt-6-sol (fix run on the unfinished P4-04b work).

## Finding

`cargo test -p app-desktop summary_window_tests` fails: after a finished run the summary panel
reads "The engine host for the last run is closed".

Cause, confirmed with a backtrace: `drop_session_detached` (`crates/app-desktop/src/run_stop_wait.rs`)
closes the session's kept run host before it drops the `Arc`. `SessionHold::drop`
(`script_pane/session.rs`) calls it, and the script pane and the plot readers (`plots/`) release
their copies often while the run controller still holds the same session. So the kept host closes
while the mission is still open.

## Goal

Releasing a copy of the session (`SessionHold`) drops it on the detached thread and leaves the kept
host open. The kept host still closes when the run controller gives up its session: a mission switch
or open (`set_session`), the controller's own drop, and the stale outcomes in
`run_controller_ops.rs`. Keep the change as small as you can.

## Files you may edit

- `crates/app-desktop/src/run_stop_wait.rs`
- `crates/app-desktop/src/script_pane/session.rs`
- `crates/app-desktop/src/run_stop_wait_tests.rs`
- `crates/app-desktop/src/summary_window_tests.rs` (only if it needs a wait it lacks; do not weaken it)

The other `summary_*` files and the other modified files in the folder are unfinished P4-04b work:
leave them as they are. If the summary test still fails after your fix, find out why and report it.

## Done when

- A test shows that releasing a `SessionHold` while another copy of the session lives leaves the
  kept host open.
- The existing test that a dropped controller session closes its kept host still passes.
- `cargo test -p app-desktop` passes. Your sandbox cannot bind sockets, so name any test that fails
  only for that reason.

## Allowed commands

`cargo test -p app-desktop --offline`, `cargo clippy -p app-desktop --all-targets --offline -- -D warnings`,
`rustfmt --edition 2024 --check <files>`, `rg`, `cat`, `wc -l`, `sh scripts/check-file-length`.
Source files stay under 500 lines, functions under 60.
