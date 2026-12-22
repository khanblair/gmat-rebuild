# Task P1-04 wiring, fix run 2

Same files and rules as `.agents/tasks/P1-04-wire-runs.md`: `crates/app-desktop/src/**`, `crates/ui/src/**`. Every file 500 lines or fewer (`shell.rs` is at 495: move logic out). No manifest edits.

## Findings

Fix the cause of each, with a test for each. Say which you could not confirm.

1. Cmd+Q (`shell.rs`, `Quit` to `cx.quit()`) skips the stop. Quitting must stop a live run first, on the same path as closing. Cover a quit that does not come through the action too, if GPUI gives a hook for it.
2. While `run.start` has not returned, `is_run_live()` is false: close and quit exit at once, and opening another mission drops the start result without stopping the run. A run that starts must be stopped in all three cases. Stop (Cmd+.) pressed while starting must also stop it.
3. Closing while `open_mission` is still stopping the old run finds no session and closes early, and a second `open_mission` cancels the first stop wait. Close, quit and switch must always wait for a stop in progress.
4. The close path waits for the session drop with no limit. It must finish within a bounded time, also when stop returns an error. Never drop a session on the interface thread.
5. `apply_stop_outcome` and `fail_poll` check the mission epoch but not the run id, so a late result of one run can overwrite the next.
6. When polling ends with `live` false and the state not `Ended`, the window stays in an active phase with Run disabled. Show a run error with the follow error.
7. Nothing has focus at startup, so the window's shortcuts do nothing until the user clicks. Focus the window at startup, and test a shortcut on a window where the test focused nothing.
8. If the mission resolves but the session cannot be made, the status still says it opened.
9. Open, Run and Stop must do nothing while the window is closing or the provider settings overlay is open.
10. A record with no outcome maps to a run error, but its reason message is shown as info.

## Real engine tests

Add `run_real_engine_tests.rs`: `#[ignore]` tests that reuse `run_test_support` with `launcher: None`, `GMAT_HOST` and `GMAT_ENGINE` from the environment, a temporary workspace (copy the fixtures from `tests/fixtures`) and a temporary audit path. Cases: `simple.script` ends Completed; `target-not-converged.script` ends not converged and never shows Completed; closing while `long-propagate.script` runs stops the run and then removes the window. The engine runs in real time: step the test clock and sleep in a loop with an overall time limit. Do not run them; they must compile.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. One command per call, no pipes or chaining.
