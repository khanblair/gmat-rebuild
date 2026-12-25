# Task redesign-b3-fix: delete and engine switch gaps

Fix your review findings 1 to 4 in the main folder (`feat/redesign-interface`). You may edit
`crates/app-core/src` and its tests, `crates/app-cli/src`, and in `crates/app-desktop/src`:
`gmat_window.rs`, `run_setup.rs`, `resource_events.rs`, `panels/settings_engine.rs`,
`panels/settings_delete.rs` and their tests. Another agent is reading, not editing, the agent files.

1. Delete must not remove a run that another process is writing. A runner holds a lock on its run
   folder for as long as the run lives (`std::fs::File` locks; no new dependency), and delete
   refuses, with the existing "a run is live" result, when any run folder is locked. A crashed
   process must not leave a run locked for ever. The link checks of delete stay as they are.
2. A run whose pre-run check used another engine setup must not launch. Carry a setup number in
   the checked start and refuse at launch when it changed, so there is no race with the window.
   The check itself reads engine, plugins and install together.
3. After a plugin or GMAT folder switch the window's catalog is read again.
4. A switch is refused while a form edit is being applied, with its reason under the control like
   the other reasons.

Leave finding 5 as it is.

## Done when

Each item has a test that fails without the fix, format and clippy with `-D warnings` pass for
`app-core`, `app-cli` and `app-desktop`, and their tests pass. Run every cargo command through the
shared lock. Do not commit; do not edit `docs/`.
