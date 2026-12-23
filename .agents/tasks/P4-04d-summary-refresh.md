# P4-04d: keep the command summary panel current

Worker: Codex gpt-6-sol (fix run).

## Findings

A review of the command summary panel (`crates/app-desktop/src/summary_*.rs`) found two defects. Both
are confirmed in the code.

1. The panel does not follow runs. `summary_load` runs only when a command or a coordinate system is
   chosen. With the panel showing run A, a second run leaves A's summary on screen during run B and
   after it finishes, until the user clicks something.
2. A mission switch keeps the old text. `summary_mission_changed` clears the cached answer and the
   read task, and leaves the panel open with the previous mission's text and selected path.

## Goal

- While the panel is open: when a run starts it says the run is still running, and when that run ends
  (completed, failed or stopped) it reads and shows the new run's summary for the selected command. A
  run started by the agent or an MCP client that the window follows counts too.
- A mission switch or open never leaves another mission's summary on screen.
- A read that started for an older run or mission never replaces newer content.
- A closed panel reads nothing.

Keep the change small. Find where the window learns that a run started and ended
(`run_controller_poll.rs` and `mission_events.rs` are the likely places).

## Files you may edit

- `crates/app-desktop/src/summary_*.rs`
- `crates/app-desktop/src/run_controller_poll.rs`, `run_controller_ops.rs`, `run_controller.rs`,
  `mission_events.rs`
- `crates/app-desktop/src/run_test_support.rs` (keep it under 500 lines)

## Done when

- A window test shows the panel moving from run A's summary to run B's with no click, and a window
  test shows a mission switch leaving none of the old text. Both fail without the fix.
- `cargo test -p app-desktop` passes. Your sandbox cannot bind sockets, so name any test that fails
  only for that reason.

## Allowed commands

`cargo test -p app-desktop --offline`, `cargo clippy -p app-desktop --all-targets --offline -- -D warnings`,
`rustfmt --edition 2024 --check <files>`, `rg`, `cat`, `ls`, `wc -l`, `sh scripts/check-file-length`.
Source files stay under 500 lines, functions under 60, at most 5 function arguments.
