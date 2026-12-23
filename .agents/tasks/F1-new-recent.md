# F1: new mission and recent missions

Worker: Claude Haiku.

## Goal

F1 in `docs/product-scope.md` reads "open a folder, create, open, save and reopen recent missions". The
window only opens a mission (`run_controller_ops.rs`, `panels/toolbar.rs`). Add:

1. New mission: asks where to save (system save panel), writes a small script that stock GMAT loads and
   runs (one spacecraft, one force model, one propagator, one report or orbit view, one `Propagate`), and
   opens it. It never overwrites a file without the system panel's own confirmation, and unsaved editor
   text is handled by the same gate as Open.
2. Recent missions: the last 10 opened missions, newest first, kept in the app support folder the app
   already uses for settings, offered from the toolbar. A file that no longer exists is dropped when the
   list is shown. A broken list file gives an empty list, not an error. Store paths only.

Read `docs/security.md` (files), `docs/ui-rules.md`, `docs/ui-tokens.md`. If the app exposes actions for
opening missions to the agent or MCP, do not add new agent actions.

## Files you may edit

`crates/app-desktop/src/`: `run_controller_ops.rs`, `panels/toolbar.rs`, `shell.rs`, `main.rs` (mod
lines), `run_config.rs`, new files `recent_missions.rs`, `new_mission.rs` and their tests, and
`tests/fixtures/` for the template script. `crates/ui/src/components/run_toolbar.rs` only if needed.

## Done when

Tests cover: the list order, cap, dropped missing files and a broken list file; new mission writes the
template and opens it; unsaved text asks first.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
