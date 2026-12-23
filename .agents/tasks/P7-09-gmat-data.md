# P7-09: use the user's GMAT data

Worker: Haiku.

## Goal

The app ships no GMAT data, samples or help (owner). It finds the user's own GMAT R2026a install, or asks for its
folder.

- The engine host takes an optional data root. When given, `write_startup_file` in `engine-host/host.cpp` (and
  the same in `openframes_save.cpp`) points `DATA_PATH` and `FILE_UPDATE_PATH` at `<gmat>/data/`; everything else
  stays in our engine folder. Without it, behaviour is unchanged (development).
- A locator: check `/Applications` and `~/Applications` for folders named like `GMAT*R2026a*`, then a saved
  choice; a folder is valid only if it has `data/planetary_ephem` and `data/gravity`. Another version is refused
  with a message naming it. When nothing is found, the window says so and offers "Choose GMAT folder"; the choice
  is saved in the app's settings folder. Add `GMAT_DATA` as an environment override.
- Textures, the ground track map, sample missions and help come from the found install.
- The run host sandbox must allow reading (never writing) the chosen data folder.

## Files you may edit

- `engine-host/host.cpp`, `host.hpp`, `main.cpp`, `openframes_save.cpp`, `README.md`, `PROTOCOL.md`
- `crates/engine-client/src/`
- `crates/app-desktop/src/run_config.rs`, `run_config_tests.rs`, `main.rs`, `plots/textures.rs`,
  `sample_missions.rs`, `sample_missions_tests.rs`, `help_wiring.rs`, `workspace_actions.rs`, a new
  `gmat_install.rs`
- `crates/app-cli/src/main.rs`, `crates/app-core/src/help_library.rs`

## Done when

- Tests: found, saved choice, missing, wrong version, invalid folder; the sandbox profile allows read and not write.
- Say exactly how `samples` and help are located in a stock Mac install (look in `third_party/gmat/application`
  for the layout).

## Rules for this run

Write code and tests only. Do not run cargo, cmake, or any build or test: the lead builds and runs them.
Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or chained commands. Edit only the files listed.
The files already hold working code: read before you change. Files stay under 500 lines, functions under 60
lines and at most 5 arguments. Simple English in code and comments, no em-dashes or emoji.
If you add a module to `app-desktop` or `app-core`, do not edit `main.rs` or `lib.rs` unless listed: report the
`mod` line the lead must add. End with the report format in AGENTS.md, and list what you could not be sure compiles.
