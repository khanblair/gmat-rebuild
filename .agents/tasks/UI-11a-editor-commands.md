# UI-11a: every script editor command in the Edit menu and the editor's right-click menu

## Goal

The editor draws every command as a button above the text. The next task
removes those buttons, so first each command must be reachable without them.
This task only adds. Do not remove or change the buttons or the headers.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`,
`docs/ui-rules.md` and `docs/code-standards.md`.

## Facts

- The commands are `ScriptCommand` in
  `crates/ui/src/components/script_editor_ops.rs` (label, shortcut, id).
  `command_for_key` maps keys to them, and `script_editor.rs` also captures the
  text widget's own Find, Replace, Indent and Outdent actions.
- The menu bar is `crates/app-desktop/src/app_menu.rs`; actions and key bindings
  are in `actions.rs`; window handlers are in `shell_actions.rs`.
- Save is already in the File menu and Run in the Mission menu.
- Another tree has a right-click menu you can copy the pattern from:
  `crates/ui/src/components/mission_tree_menu.rs` (`.context_menu`).

## What to build

- The Edit menu lists, after a separator: Find..., Go to Line..., Comment or
  Uncomment, Indent, Outdent, Complete, Next Problem, Save and Sync. Each acts
  on the script editor that is shown. With no editor shown, or while a dialog is
  open (`dialog_open`), it does nothing.
- Right-click in the editor shows the same commands, plus Cut, Copy, Paste and
  Select All. An edit command is disabled while the editor is read only. If the
  text widget already draws its own context menu, add to it or replace it, so
  there is one menu.
- A menu item shows its shortcut where GPUI can show it. One key press still
  runs a command exactly once, and typing and the existing shortcuts behave as
  today.

## Files you may edit

- `crates/ui/src/components/script_editor.rs`, `script_editor_ops.rs`, a new
  `script_editor_menu.rs`, `mod.rs`
- `crates/ui/tests/script_editor*.rs`, `crates/ui/tests/common/script_editor.rs`
- `crates/app-desktop/src/actions.rs`, `app_menu.rs`, `app_menu_tests.rs`,
  `shell_actions.rs`, a new `shell_editor_actions.rs` if `shell_actions.rs` gets
  long, `main.rs` or `lib.rs` only to declare it

## Tests

Write each new test first and see it fail.

- The Edit menu names every command above.
- A menu action changes the shown editor (for example Comment adds `%` to the
  line), and does nothing while a dialog is open.
- Right-click in the editor offers the commands, and picking one runs it.
- Pressing a shortcut runs the command once (Indent indents by one step).

## Commands you may run

- `rg <pattern> <path>` to search (one command, no pipes)
- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p ui --test <name> ...` for the targets you touched
- `cargo test --offline -p app-desktop -- app_menu script`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

Run no other shell command: no `cat`, `sed`, `grep`, `python`, heredoc or pipe.
Read and edit files with your Read, Edit and Write tools.

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- Every command is in the Edit menu and the right-click menu, the listed tests
  pass, clippy is clean for the two crates, and file and function length limits
  (500 and 60 lines) hold.
