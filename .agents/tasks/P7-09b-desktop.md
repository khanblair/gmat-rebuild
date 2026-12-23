# P7-09b, part 2: find the user's GMAT install in the app, or ask for its folder

Worker: Haiku. Start after part 1 (`P7-09b-core.md`) is in place.

## Goal

The released app ships no GMAT data, samples or help. `crates/app-desktop/src/gmat_install.rs` can find the user's install
but nothing calls it (`#[allow(dead_code)]` in `main.rs`), so the installed app cannot run any mission. Wire it in.

## Required behaviour

1. **An install needs files.** `check_install` accepts a folder only when there is at least one file (search a few levels
   down) under `data/planetary_ephem` and under `data/gravity`. Empty folders are `Invalid`. A real skeleton with no files
   passed this check on a user's machine.
2. **Lookup.** `RunAppConfig` gets `gmat_lookup: Option<GmatLookup>` (`env`, `choice_file`, `folders`). `from_env` fills it
   from `GMAT_DATA`, `saved_choice_path()` and `search_folders(HOME)`. `None` means no lookup and today's behaviour; tests
   that build `RunAppConfig` by hand pass `None`, so no test reads this machine's folders. Run the lookup with the other
   startup work, off the interface thread, and keep the result in the run controller.
3. **Engine launches.** When an install is found, the session is built with `.with_gmat_install(path)` (from part 1).
4. **No data anywhere.** When the engine folder has no data of its own (same file check on `<engine>/data`) and no install
   was found, the engine counts as not ready, and the reason shown where Run is blocked is the install message followed by
   ` Choose its folder in Settings, GMAT engine.` A development engine that has its own data keeps working with no install.
5. **Samples, help and textures** come from the install when one is found: samples in `sample_missions.rs` and
   `help_wiring.rs` (`<install>/samples`), the ground track textures in `plots/wiring.rs` (`<install>/data/graphics/texture`).
   Copying a sample still refuses a destination inside the engine folder or the install.
6. **Settings, GMAT engine page.** A new row shows the install: its path, or the message why there is none. A button
   "Choose GMAT folder..." opens a folder picker. A valid folder is saved with `save_choice`, and the engine configuration
   and session are rebuilt with the open mission kept, so Run works without a restart. An invalid folder shows its reason
   and changes nothing. The button does nothing while a run is active, like other run actions.

## Done when

- Tests show: a found install reaches the launcher as `data_dir == <install>/data`; no install with an engine folder
  without data blocks Run with the message; applying a chosen valid folder saves it and unblocks Run; applying an empty
  skeleton folder is refused; an empty skeleton is `Invalid`.
- `#[allow(dead_code)]` on `mod gmat_install` is gone and clippy is clean.

The folder picker itself cannot be tested: keep it thin and test the function that applies the chosen path.

## Files you may edit

`crates/app-desktop/src/**`. Put new logic in a new module (for example `gmat_wiring.rs` with its tests), because
`run_controller.rs` and `shell.rs` are close to the 500 line limit. `crates/ui/src/**` only if the Settings page needs a
component there.

## Read

`AGENTS.md` (Workers section), `docs/code-standards.md`, `docs/ui-rules.md` and `docs/ui-registry.md` for the Settings row
and button. Limits: 5 function arguments, 60 lines per function, 500 lines per source file.

## Allowed commands

`ls`, `cat`, `rg`, `sh scripts/check-file-length`, and:

- `cargo fmt -p ui -p app-desktop`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `cargo test --offline -p app-desktop --no-fail-fast`
- `cargo test --offline -p ui --no-fail-fast`

Run one cargo command at a time. No workspace-wide commands, no `cargo clean`, no git commands.
