# F1 and F10: review fixes

Fix run. Worker: Haiku.

## Goal

Fix five review findings in the new folder list and the "Undo edit" button.

1. A listed file that is a link must not move the workspace outside the opened folder.
   In `resolve_open_target` (`workspace_files.rs`): when a folder is opened, a `target.path` that lies under it
   by name (`starts_with`) but resolves outside it is an error, not a fallback. A file outside the folder by
   name still opens as before. In `open_listed_file` (`workspace_actions.rs`): refuse a path that
   `fs::symlink_metadata` reports as a link, and say so in the window's notice. No file work on the interface
   thread beyond that one metadata call; if that call can be moved to the background path cleanly, do so.
2. The folder walk must not read a folder that became a link after it was queued: check it with
   `fs::symlink_metadata` before `read_dir`, and skip it if it is not a real folder.
3. Two quick "Open folder" picks must not finish out of order: give folder checks their own generation
   number in `WorkspaceBook` and drop an older result.
4. `agent_undo_edit` (`agent_undo.rs`) does nothing while `run_actions_blocked()` is true.
5. `edit_offer_from` parses only content that starts with `{"action":"script_edit"`. Keep its tests passing,
   and check that this is the field order `ActionOutput` serializes to.

## Files you may edit

- `crates/app-desktop/src/workspace_files.rs`
- `crates/app-desktop/src/workspace_actions.rs`
- `crates/app-desktop/src/workspace_files_tests.rs`
- `crates/app-desktop/src/agent_undo.rs`

## Done when

- A test opens a folder that holds a link to a `.script` file outside it, and `resolve_open_target` refuses it.
- A test shows a file outside the opened folder still opens with its own folder.
- A test shows an older folder check does not replace a newer one.
- Each file stays under 500 lines and each function under 60 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no cargo, no git.

## Also: move the "Open folder" button

The toolbar "Folder" button clips the panel toggles at the minimum window width
(`run_toolbar_tests::long_detail_text_wraps_at_minimum_window_width` fails). Remove
`build_open_folder_button` and its use from `panels/toolbar.rs` (leave the Pause and Resume wiring there).
Put an "Open folder" button in the Files section header in `panels/workspace_files_panel.rs`, as the trailing
element of `panel_header` (see how `panels/left_panel.rs` passes a help button to the Resources header). Keep
its tooltip, accessibility label and disabled state.

You may also edit `crates/app-desktop/src/panels/toolbar.rs` and
`crates/app-desktop/src/panels/workspace_files_panel.rs`.
