# P4-02: templates for the remaining commands

Worker: Claude Code subagent (Haiku).

## Goal

The mission tree adds new commands from templates (`crates/app-desktop/src/command_templates.rs`).
These commands of `docs/scope/gmat-parity.md` have none:

- Plot display: `MarkPoint`, `PenUp`, `PenDown`, `UpdateDynamicData`
- Events: `FindEvents`
- Estimation: `RunSimulator`, `RunEstimator`, `RunSmoother`
- Function calls: `CallGmatFunction`, `CallPythonFunction`
- `Vary`, `Achieve`, `Minimize`, `NonlinearConstraint` added on their own inside an existing
  `Target` or `Optimize` block (today they come only with a new block)

For each:

- Offer it only when the mission holds the resources it needs (as the existing templates do), with
  the first suitable resource filled in.
- The text must load in the real engine: add each to the load check in
  `crates/app-desktop/src/mission_template_live_tests.rs`, with the fixture resources it needs.
- For the solver commands, offer them only where the selected place is inside the matching block.
  If the add menu has no way to know the place, report that instead of offering them anywhere.
- `CallMatlabFunction` stays out (MATLAB is licensed and absent). `Set` and `Breakpoint` stay out
  too. Say in your report if any listed command cannot load, with the engine's message.

## Files you may edit

- `crates/app-desktop/src/command_templates.rs` (split into a second file if it would pass 500 lines)
- `crates/app-desktop/src/mission_template_live_tests.rs`
- the `mission_*.rs` files of `crates/app-desktop/src/` that build the add menu, and their tests
- `crates/app-desktop/src/main.rs` (only `mod` lines)
- `tests/fixtures/` new small files a template check needs

Name in your report any other file that must change.

## Read

`docs/code-standards.md`. GMAT syntax: the sample scripts in `build/engine/gmat/samples/` and the
help pages under `build/engine/gmat/docs/help/` (read only).

## Done when

- Every command listed above is offered when its resources exist, and its template passes the load
  check on the real engine; or your report names it with the engine's message.
- A test: a command whose resource is missing is not offered.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
cargo test -p app-desktop
GMAT_HOST="$PWD/build/engine-host/engine-host" GMAT_ENGINE="$PWD/build/engine/gmat" cargo test -p app-desktop mission_template_live_tests -- --ignored --test-threads=1
cargo clippy -p app-desktop --all-targets -- -D warnings
cargo fmt -p app-desktop
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
