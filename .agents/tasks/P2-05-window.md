# P2-05 (window side): answer the agent's view requests

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `docs/ui-rules.md`.

## Goal

"Agent opens a plot and describes only read values" (`docs/build-plan.md`, P2-05). The agent tools `view_open`, `view_arrange` and `view_snapshot` exist in the `agent` crate (`crates/agent/src/view.rs`, `ViewDesk`, `with_views`; brief `.agents/tasks/P2-05-agent.md`). The desktop application does not answer them yet, so it does not call `with_views`. Wire it: give the action tools a `ViewDesk`, take its requests the way question requests are taken (`crates/app-desktop/src/agent_wiring/question.rs`), and answer every request, with an error when it cannot be done.

- `view_open`: show the script, a plot, a report, the messages, the resource tree, the mission tree, the output tree or help (`name` = help page), for the given run or the current one. An unknown run, plot or report name is an error that lists what exists.
- `view_arrange`: show or hide the left panel, messages and agent panel, only for panels that can be hidden; say what cannot. Never hide the panel that shows an approval or a question.
- `view_snapshot`: JSON of what the window holds now: the open view, the run id and its outcome (a failed or not converged solver must be visible), for each plot its title and per series the name, point count, first, last, minimum and maximum of each coordinate, and for the open report its name, column names, row count and last row. Values come from the same data the window draws. Mark anything dropped or cut. Keep it under 32 KiB.

An agent request must not steal keyboard focus from a text field or an approval.

## Also

`crates/app-core/tests/script_facts.rs` fails now and then with `canonical temp dir: NotFound`: two parallel tests get the same folder name because the clock has microsecond steps, and one removes it under the other. Make the name unique (for example add an atomic counter). Check the other test helpers listed by `grep -rn as_nanos crates/app-core/tests` and fix any with the same fault.

## Files you may edit

`crates/app-core/tests/*.rs` (only the temp folder helpers), 
`crates/app-desktop/src/view_wiring.rs` (new), `crates/app-desktop/src/view_snapshot.rs` (new), `crates/app-desktop/src/view_window_tests.rs` (new), `crates/app-desktop/src/main.rs`, `crates/app-desktop/src/shell*.rs`, `crates/app-desktop/src/agent_wiring.rs`, `crates/app-desktop/src/agent_wiring/**`, `crates/app-desktop/src/agent_spawn.rs`, `crates/app-desktop/src/agent_chat.rs`, `crates/app-desktop/src/panels/**`, `crates/app-desktop/src/plots/**`, `crates/app-desktop/src/output_wiring.rs`, `crates/ui/src/components/output_tree.rs`, `crates/ui/src/components/report_viewer.rs`.

## Limits and commands

500 lines per source file (`shell.rs` is near 440: put new code in new files), 60 lines per function, at most 5 arguments. No new dependency, no weakened test. Allowed: `cargo test -p app-desktop`, `cargo test -p ui`, `cargo clippy -p app-desktop -p ui --all-targets -- -D warnings`, `cargo fmt`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command at a time. Use the Edit and Write tools for edits. Never open `.env`, start no subagents, leave git alone.

## Done when

A window test runs an agent turn that opens a plot and takes a snapshot, and the answer holds the plot's real values. Every request gets an answer. Tests, clippy and format pass.
