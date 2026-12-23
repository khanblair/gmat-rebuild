# F1: several scripts open at once

Worker: Codex (`gpt-5.6-luna`), fixes by `gpt-6-sol`.

## Goal

`docs/product-scope.md` F1 asks for "several scripts at once". The Script tab holds one file: the open mission's
script or a `.py` file. Add a row of open files above the editor, so the owner can keep several open and switch
between them without losing unsaved text.

Design (keep it this small):

- The Script tab keeps a list of open files of the current mission's workspace: the mission's own script always
  first, then files the owner opened from the Files list (`.py`, and other `.script` or `.gmf` files opened "for
  editing"). At most 8.
- Each open file keeps its own editor buffer and unsaved state while another is shown. Switching never prompts
  and never drops text. Closing a file with unsaved text asks Save, Discard or Cancel, as today.
- Choosing a mission file in the Files list still opens it as the mission (today's behaviour). A new "Edit"
  control on that row opens it in the Script tab without changing the mission.
- Every existing safety rule holds for every open buffer: disk change detection before save, the recovery file
  over a system quit, the question before the mission or app closes, no save into another mission's workspace.
- Opening another mission closes the list, after asking about each unsaved buffer.
- Run still saves and runs the mission only.

The simplest safe shape is one `ScriptPane` entity per open file with a small owner that shows one of them, so
each keeps today's tested behaviour. Prefer that over putting several buffers inside one pane.

## Files you may edit

- `crates/app-desktop/src/script_*.rs`, `script_pane/*.rs`, `workspace_*.rs`,
  `panels/workspace_files_panel.rs`, `shell.rs`, `main.rs`, and new files next to them
- `crates/ui/src/components/` only for a new small tab row component, with its `mod` line
- `crates/app-desktop/src/panels/work_area.rs`, `shell_body.rs`, `run_controller_poll.rs` (quit recovery),
  `run_controller_ops.rs`, `mission_events.rs`, `resource_events.rs`: these read the Script pane

Another worker is editing `crates/viz`: leave it, `plots/` and engine files alone.

## Read first

`docs/ui-rules.md`, `docs/ui-registry.md`, `docs/security.md` (file handling).

## Done when

- Window tests: two files open keep their own unsaved text while switching; closing an unsaved one asks; the
  quit question and recovery cover a buffer that is not shown; opening another mission asks first.
- Existing script pane tests pass unchanged.
- Functions under 60 lines, at most 5 arguments, files under 500 lines.

## Commands you may run

`cargo test -p app-desktop`, `cargo test -p ui`, `cargo clippy -p app-desktop -p ui --all-targets --offline -- -D warnings`,
`cargo fmt -p app-desktop -p ui`, `rg`, `ls`, `cat`, `wc -l`. Your sandbox cannot open sockets, so socket tests
in app-desktop fail inside it: report them, do not change them. No git.

## Already done (continue it, do not start over)

An earlier worker was cut off by a network error. Its unfinished, never compiled work is in the folder:
new `script_tabs.rs` and `script_tabs_tests.rs`, and edits to the files listed above. Its last note was that a
comparison in `remove_script_file` compares a `PathBuf` with a `&Path`. Check every part of it against this
brief, compile it, fix it and finish what is missing.
