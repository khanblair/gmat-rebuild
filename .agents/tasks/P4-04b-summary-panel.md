# P4-04b: command summary in the window

Worker: Claude Code subagent (Haiku). Runs beside P3-01, so write new files first (see the dispatch prompt).

## Goal

The action `results.command_summary` (`crates/app-core/src/action_summary.rs`) reads GMAT's summary
(spacecraft state after each mission command) from the last run. The window does not show it.

- From the mission tree or the command panel, the user opens the summary of the selected command.
  It shows that command's summary text, monospaced, scrollable, with a coordinate system choice
  (default `EarthMJ2000Eq`, plus the coordinate systems in the mission).
- Call it through the action session, off the UI thread, as other actions are called. Only the
  answer for the current selection and coordinate system is shown.
- Match tree rows to summary entries by the entry's index and type. If they cannot be matched
  safely (the script changed since the run), say the summary is from the last run and show the
  list by command instead of guessing.
- Say plainly: no run yet, the run is still going, the engine host is closed (run again), and a
  truncated text.

## Files you may edit

- `crates/app-desktop/src/mission_*.rs`, new `crates/app-desktop/src/summary_*.rs`,
  `crates/app-desktop/src/panels/`
- `crates/app-desktop/src/shell*.rs` and `main.rs` (only the lines needed to wire it)
- `crates/ui/src/components/` (a new summary view and the command panel files) and their tests

Name in your report any other file that must change.

## Read

`docs/code-standards.md`, `docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md`.

## Done when

- Window tests: after a run with a fake host, the summary of a selected command shows its text;
  each of the plain messages above appears in its case.
- The control is reachable by keyboard.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
cargo test -p app-desktop -p ui
cargo clippy -p app-desktop -p ui --all-targets -- -D warnings
cargo fmt -p app-desktop -p ui
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
