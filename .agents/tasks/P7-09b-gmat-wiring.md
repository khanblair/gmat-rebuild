# P7-09 part 2: use the user's GMAT data everywhere

Worker: Haiku. Part 1 wrote `crates/app-desktop/src/gmat_install.rs` and `LaunchConfig::with_data_dir`
(read `.agents/tasks/P7-09-gmat-data.md`). Nothing calls them yet. The app ships no GMAT data, samples or help.

## Goal

- Move `gmat_install.rs` and its tests to `crates/engine-client/src/` so the app, the command line tool and the
  action layer share it.
- Every launch of the engine host passes the data folder of the located install (`with_data_dir`): the action
  run, the run registry, the action catalog and the command line tool.
- Help, sample missions and textures come from the located install, with the engine folder as the fallback
  when no install is found (a developer build has them there).
- At start the app looks for the install on the background executor. When none is found, or the version is
  wrong, the window shows the message and a "Choose GMAT folder" button; the choice is saved. Runs stay
  possible from the engine folder's own data when that folder has it.
- Tests never read the user's real settings folder or `/Applications`.

## Files you may edit

- `crates/engine-client/src/lib.rs`, `gmat_install.rs`, `gmat_install_tests.rs`
- `crates/app-core/src/actions.rs`, `action_run.rs`, `run_registry.rs`, `action_catalog.rs`, `action_help.rs`,
  `actions/handle.rs`
- `crates/app-cli/src/main.rs`
- `crates/app-desktop/src/gmat_install.rs`, `gmat_install_tests.rs` (delete after the move), `main.rs`,
  `run_config.rs`, `run_controller.rs`, `shell.rs`, `help_wiring.rs`, `plots/wiring.rs`, `plots/textures.rs`,
  `sample_missions.rs`, `workspace_actions.rs`, and one new file for the window message if needed

## Done when

- A test shows each launch site passes the data folder when an install is set, and none when it is not.
- Window tests for the "not found" message and the saved choice.
- Limits: 500 lines a file (several are near it: move code out, do not squeeze it), 60 lines and 5 arguments a
  function.

## Rules for this run

Do not run cargo or any build: the lead does. Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or
chained commands. Edit only the files listed. End with the report format in AGENTS.md.
