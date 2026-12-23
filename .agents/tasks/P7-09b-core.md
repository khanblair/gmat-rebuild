# P7-09b, part 1: pass the GMAT install to every engine launch (core and CLI)

Worker: Haiku.

## Goal

The released app ships no GMAT data, samples or help. Nothing passes the user's install to the engine, so every run fails
with "GMAT engine initialization failed". `engine-client` already supports it (`LaunchConfig::with_data_dir`, where the
value is the install's `data` folder). Make `app-core` and `app-cli` use it.

## Interface to produce (part 2 depends on these names)

- `ActionSession::with_gmat_install(self, install: impl Into<PathBuf>) -> Self` in `app-core`. `install` is the GMAT install
  folder (the one that holds `data`, `samples` and `docs`). A builder like `with_engine_paths`, with the same effect on the
  run registry and the describe catalog. Order of the two calls must not matter.
- When an install is set, every engine host launch made by the session passes `with_data_dir(install.join("data"))`:
  run start, the pre-run check, and the describe catalog. Search `LaunchConfig::new` in `crates/app-core/src` and cover
  each one. Without an install, behaviour is unchanged (`data_dir` stays `None`).
- `ActionSession::help_library()` uses `<install>/docs/help/html` when that folder exists, else the engine folder as now.
- `app-cli run` takes `--gmat <folder>` (the install folder), else the `GMAT_DATA` environment value, else none.
  Add it to the usage text.

## Done when

- A test with a fake launcher shows a started run receives `data_dir == <install>/data` with an install, and `None` without.
- The same for the pre-run check (fake checker), and for the describe catalog if it can be faked without a real engine
  (say so if it cannot).
- A test covers the help folder choice.
- A test covers the CLI option parsing.

## Files you may edit

`crates/app-core/src/**`, `crates/app-core/tests/**`, `crates/app-cli/src/**`, `crates/app-cli/tests/**`.

## Read

`AGENTS.md` (Workers section), `docs/code-standards.md`. Limits: 5 function arguments, 60 lines per function,
500 lines per source file.

## Allowed commands

`ls`, `cat`, `rg`, and:

- `cargo fmt -p app-core -p app-cli`
- `cargo clippy --offline -p app-core -p app-cli --all-targets -- -D warnings`
- `cargo test --offline -p app-core --no-fail-fast`
- `cargo test --offline -p app-cli --no-fail-fast`

Run one cargo command at a time. No workspace-wide commands, no `cargo clean`, no git commands.
