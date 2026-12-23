# UI-09a: one row of document tabs

## Goal

The work area has a row of view kinds (Script, Resource, Plot, Report), then a
second row of file tabs. Replace both with one row of document tabs, each with a
close button, as in a code editor.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Work area"),
`docs/ui-rules.md`, `docs/code-standards.md`,
`crates/app-desktop/src/panels/work_area.rs`, `script_tabs.rs` and
`documents.rs`.

## What to build

- `documents.rs` is written but was never compiled. Declare it in `main.rs`, fix
  what does not build, and run its tests. Use it as the one list of open tabs.
- One `TabBar` draws the tabs. No second row and no panel header above a tab's
  content.
- Script tabs: one per open script pane, the mission's script first. The
  mission's script has no close button. Closing another file keeps today's
  behaviour: `close_script_file` asks first when there is unsaved text. A dirty
  tab keeps its mark.
- Resource tabs: selecting a resource in the tree shows its form in a tab. That
  tab is a preview: the next selection replaces it, so arrow keys do not leave a
  trail of tabs. Editing a value in the form, or a double click on the tab,
  keeps it. Add this to the model (`open_preview`, `keep`) with tests. Clicking
  a resource tab selects its resource in the tree, so there stays one
  `ResourcePanel`. Unapplied values keep today's question
  (`hold_unapplied_select`). A renamed resource keeps its tab under the new
  name; a deleted one loses it.
- Plot and Report: one tab each, opened by whatever shows them today (a run's
  results, the Output tree, the agent's view actions, `set_active_tab`), and
  closable.
- Opening another mission drops the resource, plot and report tabs.
- `set_active_tab` and `active_tab` keep working for the agent's view actions and
  the tests; `active_tab` follows the focused tab. The next and previous tab
  shortcuts go through the open tabs.
- From 1600 px wide: two groups side by side, scripts and resource forms on the
  left, plot and report on the right, each with its own tab row. Below that, one
  group. Resizing keeps every tab and the focused one.
- Text in tab titles stays escaped for control and direction characters, the same
  way as today's labels.
- The command summary stays where it is. A later task makes it a tab.

`shell.rs` is at the line limit: move part of it into a new module first.

## Files you may edit

`crates/app-desktop/src/`: `documents.rs`, `main.rs`, `shell.rs`, one new module
split from it, `shell_actions.rs`, `view_actions.rs`, `resource_events.rs`,
`output_wiring.rs`, `script_tabs.rs`, `panels/work_area.rs`, a new
`panels/doc_tabs.rs` if it helps (register it in `panels/mod.rs`), the
`*_tests.rs` files the new layout changes, and a new `documents_window_tests.rs`.

## Tests

Write each new test first and see it fail. Use bounds assertions
(`window.find(id).bounds()`) for layout.

- At 960 x 640 there is one tab row with the mission script's tab in it.
- One click on a resource shows its tab and form; selecting another replaces the
  preview; a kept tab stays.
- Closing a dirty file tab asks first.
- At 1600 px wide the two groups show side by side.
- Existing tests keep passing. A test of a removed control moves to the new one.
  Delete or loosen no test.

## Commands you may run

- `cargo fmt -p app-desktop`
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo clippy --offline -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter, nothing workspace-wide, no `cargo clean`, no
release build. One cargo command at a time. Do not kill any process; if a test
hangs, stop and report it. Do not call the advisor tool.

## Done when

- The work area has one row of document tabs (two from 1600 px), and each listed
  behaviour works.
- The listed tests pass, clippy is clean for `app-desktop`, and file and function
  length limits (500 and 60 lines) hold.
