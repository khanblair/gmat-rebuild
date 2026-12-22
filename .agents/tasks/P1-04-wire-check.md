# Task P1-04 wiring check (read-only)

Worker: read-only. Change nothing. Report findings only.

## Read

`.agents/tasks/P1-04-wire-runs.md` (Work, Done when), `crates/app-desktop/src/{run_controller,run_controller_ops,run_controller_poll,run_config,shell,main,actions}.rs`, `crates/app-desktop/src/panels/toolbar.rs`.

## Check the code against these lines

1. Closing the window, quitting the app, or opening another mission stops a live run first. This includes a run whose start call has not returned yet.
2. A result from an earlier mission or run never updates the window after a switch.
3. No `app-core` call and no file access runs on the interface thread.
4. The window can always be closed, also when stop or status returns an error.
5. A run that did not converge, or has no outcome, is never shown as completed.
6. Run, Stop and Open work from the keyboard, and the message list is bounded.

## Report

For each line: met or not met, with `file:line` and a short reason. Then any other defect you saw in these files.

Shell commands: `cat`, `rg`, `grep`, `ls`, one per call, no pipes or chaining. Do not read the terminal or the screen. Never open `.env`.
