# Task redesign-b2: Settings, with the functions behind it

Second part of worker B. Same rules, scratchpad, driver use and report format as `redesign-b1.md`.

## Read first

Prototype markup lines 403 to 502 and logic lines 1462 to 1489; screenshots `50-*` to `58b-*`,
`62-light-settings.png`, `65-density-compact.png`. `docs/security.md`, `docs/architecture.md`.

## The dialog

A 900 by 620 rounded dialog over a scrim (not a full-window screen), section list 210 wide,
section title and close button on top. Sections in this order: Appearance, Editor, Agent,
Providers, Permissions, GMAT engine, Shortcuts, Data, Updates, About. Shortcuts is not in the
prototype: keep it.

Every control must work and be saved. Show only true values: real versions, paths, limits and
counts from the code, never the prototype's sample numbers. Never show any part of a saved key
beyond what the app shows today.

## Functions to add

1. **Saved settings** (`ui_settings.rs`): density, script font size (12, 13, 14), line numbers,
   field script names, thinking rows, mode and effort for new chats, check for updates at start,
   turned-off plugins. Old settings files still load. Apply them at start and at once on change
   (`ui::kit::DisplayPrefs` already holds density, font size, line numbers and thinking rows).
   For the default mode follow `docs/security.md` and `app-core/src/mode_store.rs`: do not make a
   mode persist that the app refuses to persist today.
2. **Delete all sessions and runs**, with the prototype's confirmation. In `app-core`
   (`run_store.rs` or a new file): delete only run folders with a valid run id under the
   workspace's reserved folder, refuse a symlink anywhere on the way, do nothing while a run is
   active, keep the audit log. Clear the runs, messages, record and report tabs and the chat in the
   window. Test only on temporary workspaces, including the symlink refusal.
3. **Plugins**: list the `PLUGIN` lines of the engine's startup file and let the user turn each off.
   The host takes the names to leave out from an environment variable (`GMAT_PLUGINS_OFF`,
   comma separated, only names that appear in the startup file). With the variable unset or empty
   the startup file written is byte for byte what it is today. This applies to run, pre-run check,
   describe and sequence hosts (`engine-host/host.cpp`, `openframes_save.cpp`). Rebuild the host
   with `sh scripts/build-engine-host build/engine`; it replaces `build/engine-host` only. Never
   change `build/engine` or `third_party`.
4. **Updates**: the lead has added the `updater` crate as a dependency of `app-desktop`. Wire
   "Check at start" (default on) and "Check now" to `updater::check::check`, off the UI thread. A
   build without a signing key answers `NotConfigured`: say that on the page and disable the
   button, with no network call. A newer version shows its number and opens the releases page;
   the app installs nothing. Tests use a fake transport; no test reaches the network.

## Files you may edit

The Settings files (`panels/settings_*.rs`, `shell_provider_settings.rs`, `provider_settings*`,
`ui_settings.rs`, `gmat_w*`, `view_*`), other `app-desktop/src` files the wiring needs,
`ui/src` (settings, permission and provider components, editor font and line numbers, `kit.rs`),
`app-core/src` for function 2, `engine-client/src` for passing the variable, `engine-host/*.cpp`
for function 3, and their tests. Not `Cargo.toml`, `Cargo.lock`, `docs/`, `scripts/`.

## Allowed commands and checks

As in b1, plus cargo test and clippy for `app-core` and `engine-client`, and
`sh scripts/build-engine-host build/engine`.

## Done when

- Each of the ten sections compared with its screenshot; differences named with the reason.
- Functions 1 to 4 work in the running app and have tests.
- Checks of b1 pass for every crate you changed.
