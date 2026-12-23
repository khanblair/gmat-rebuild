# P4-02: new commands for every command type, and every spacecraft of a Propagate

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then the "Commands (38)" table in `docs/scope/gmat-parity.md`.

## Goal

The mission tree can add only 7 command types (`command_template` and `addable_command_types` in `crates/app-desktop/src/mission_ops.rs`). Open P4 item: "templates for the other types; a Propagate with several spacecraft shows only the first".

## Do

1. Move the templates into `crates/app-desktop/src/command_templates.rs` and add one for every command of the parity table that a user can write in a script (not `Breakpoint`, `BeginMissionSequence`, or MATLAB). Each uses resources already in the mission and is offered only when they exist. Block commands (Target, Optimize, If, BeginScript) insert a balanced block that loads as it is. `Vary`, `Achieve`, `Minimize` and `NonlinearConstraint` are offered only where GMAT accepts them (inside a solver block); read how the add menu and `sequence.insert` place a command and keep it simple.
2. Prove the templates against GMAT: an ignored test (env `GMAT_HOST` and `GMAT_ENGINE`, like the other live tests) that writes, for each template, a small mission with the resources it needs plus the command, and runs the engine's pre-run load check (see `crates/engine-client/src/check.rs` and how `app-core` calls it). Every template must load. Run it: `GMAT_HOST=$PWD/build/engine-host/engine-host GMAT_ENGINE=$PWD/build/engine/gmat cargo test -p app-desktop <name> -- --ignored`. If a command cannot load with our engine build, leave it out and report the engine's message.
3. The command panel shows every spacecraft of a `Propagate`, not only the first, and an edit keeps the others (`crates/ui/src/components/command_form_model.rs`).

## Files you may edit

`crates/app-desktop/src/command_templates.rs` (new), `crates/app-desktop/src/mission_ops.rs`, `crates/app-desktop/src/mission_ops_tests.rs`, `crates/app-desktop/src/mission_*.rs`, `crates/app-desktop/src/main.rs`, `crates/ui/src/components/command_*.rs`, `crates/ui/src/components/command_form_model/**`, `crates/app-core/src/script_sequence*.rs` only if a template cannot be inserted without it.

## Limits and commands

500 lines per source file, 60 lines per function, at most 5 arguments. No new dependency, no weakened test. Allowed: `cargo test -p app-desktop`, `cargo test -p ui`, `cargo test -p app-core`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt`, `sh scripts/check-file-length`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command at a time. Use the Edit and Write tools for edits, never a script or a heredoc. Never open `.env`, leave `third_party` and `build/engine` unchanged, start no subagents, leave git alone.

## Done when

The live template test passes, the unit and window tests pass, clippy, format and file length pass.
