# UI-11b: nothing above the script text

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Work area", "Status bar"), `docs/ui-rules.md` and
`docs/code-standards.md`. Then `.agents/tasks/UI-11a-editor-commands.md`: that
task is done (every command is in the Edit menu and the right-click menu) but
not yet committed, so keep its changes.

## What to build

- Remove the editor's row of command buttons and its large sync state header.
  The open find and go-to-line bars, completions and problems stay.
- The script pane shows nothing above the editor when nothing is pending: no
  "Show changes" button, no empty message line.
- One line appears above the editor only when a choice is needed. File changed on
  disk: the message, "Keep editor text", "Use file text", "Show changes". While
  the changes are shown: a way to hide them. Keep the element ids the buttons have.
- "Show Changes" is also an Edit menu item. It does nothing when there is
  nothing to compare, or while a dialog is open.
- The sync state (the words the header shows today, for example "In sync") goes
  to the left of the status bar, only while a script is shown.
- A save or load error stays visible in the pane.
- Escape still leaves the script text (Tab indents, so this is the only keyboard
  way out). It moves focus to something outside the text from which Tab goes on
  to the rest of the window. Test it.

## Files you may edit

- `crates/ui/src/components/script_editor.rs`, `script_editor_rows.rs`,
  `script_editor_ops.rs`, `script_editor_menu.rs`, `mod.rs` (only the editor's lines)
- `crates/ui/tests/script_editor*.rs`, `crates/ui/tests/common/script_editor.rs`
- `crates/app-desktop/src/script_pane.rs`, `script_pane/*.rs`,
  `panels/status_bar.rs`, `app_menu.rs`, `app_menu_tests.rs`, `actions.rs`,
  `shell_editor_actions.rs`, `script_pane_tests.rs`, `script_gate_tests.rs`,
  `script_safety_tests.rs`, `script_tabs_tests.rs`

If another file must change (for example `shell.rs`, which another worker owns),
say so in your report instead. A test that pressed a removed button reaches the
same command another way and keeps what it checks.

## Tests

With nothing pending the editor's top is the pane's top; the one-line bar shows
when the file changed on disk and its buttons work; Escape leaves the text; the
status bar shows the sync state.

## Rules: several workers are writing at once

- The only shell commands are `rg` and `ls`. An earlier worker also used `cat`,
  `sed`, `cp`, `mkdir` and `rm`; that breaks this brief. Read files with the Read
  tool and change them with Edit or Write.

- Edit only the files listed. Other workers are editing other files in this
  folder right now. In `crates/ui/src/components/mod.rs` and the app's `mod`
  declarations, add or change only your own lines, with a small Edit.
- Run no `cargo` command, no `rustfmt` and no build. The lead compiles, formats
  and tests your work afterwards, one build at a time. Allowed shell commands:
  `rg` and `ls`, one at a time, no pipes. Read and edit with your Read, Edit and
  Write tools. Do not kill any process. Do not call the advisor tool.
- You cannot compile, so write with care: check every outside API you call
  against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`,
  `gpui-kit-1.1.0`, `gpui-base-1.1.0`; search them with `rg`) and follow how this
  repository already uses it. Keep imports and types exact.
- Still write the tests first, as code. The lead runs them.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Text from
  the engine, files and the model stays escaped for control and direction
  characters. No test is deleted or loosened because a control moved. An element
  keeps its id when its label becomes an icon. Every layout change has a bounds
  assertion (`window.find(id).bounds()`).

End with the report in `AGENTS.md`, plus the outside APIs you used with the file
and line that shows each signature.
