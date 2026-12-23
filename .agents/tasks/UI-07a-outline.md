# UI-07a: the sidebar as one outline

## Goal

Today the sidebar is four resizable panels whose fixed parts are taller than
their slots: the mission tree gets 0 px and resources show two rows. Make it one
outline with four foldable sections, like the explorer of a code editor.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` (section
"Sidebar"), `docs/ui-rules.md`, `docs/ui-tokens.md` and
`docs/code-standards.md`.

## What to build

- Four sections, top to bottom: Resources, Mission sequence, Output, Files. Each
  has a header with a disclosure chevron and its name. A click on the header, or
  Return or Space with the header focused, folds and unfolds it. Files starts
  folded; the others start open.
- A section is as tall as its content needs, and no taller. When the open
  sections do not all fit, they share the height and each scrolls on its own. No
  open section is ever shorter than its controls plus three rows. A folded
  section is only its header. Empty space, if any, is at the bottom.
- No resize handles between the sections. Keep the long lists virtual: a tree
  with thousands of rows must not build them all (existing tests check this).
- Each tree keeps its search field, filters and buttons for now. Later tasks
  remove them.
- The command panel and the command summary leave the Mission section. They show
  in a resizable pane under the outline, only while a command is selected or the
  summary is open. A later task moves them to document tabs.
- Keep every element id that tests use, the focus handles used for F1 help
  (`section_focus`, `part_focus.output`), and the left panel as one Tab stop
  followed by its parts.

## Files you may edit

- `crates/app-desktop/src/panels/left_panel.rs`,
  `panels/workspace_files_panel.rs`, `resource_book.rs`, `mission_book.rs`,
  `summary_book.rs`, `shell.rs` (near the 500-line limit: add a new module
  rather than grow it), `shell_actions.rs`
- A new file `crates/app-desktop/src/panels/outline.rs` (register it in
  `panels/mod.rs`)
- `crates/ui/src/components/`: `resource_tree.rs`, `resource_tree_controls.rs`,
  `mission_tree.rs`, `mission_tree_controls.rs`, `output_tree.rs`,
  `panel_header.rs`, `mod.rs` (only as far as a section needs to know the height
  a tree wants)
- Tests under `crates/app-desktop/src/*_tests.rs` and `crates/ui/tests/` that the
  new layout changes, and a new `crates/app-desktop/src/outline_tests.rs`
  (register it where the other test modules are)

## Tests

Write each new test first and see it fail. Use bounds assertions
(`window.find(id).bounds()`).

- At 960 x 640 with a mission open, every open section and at least one mission
  command row have a height above zero.
- Files starts folded; a click on its header opens it.
- The command panel does not show until a command is selected.
- Existing tests keep passing. Delete or loosen no test.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo test --offline -p ui --test <name> ...` for the targets you touched
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- The sidebar is one outline with the four foldable sections, and no open
  section has zero height at 960 x 640.
- The listed tests pass, clippy is clean for the two crates, and file and
  function length limits (500 and 60 lines) hold.
