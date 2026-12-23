# UI-07c: one search box for the sidebar, filter in the header

## Goal

The sidebar draws a search box in each tree and a row of category filter buttons
in the mission tree. Replace them with one search box at the top of the outline
and a filter menu on the Mission sequence header.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Sidebar"),
`docs/ui-rules.md` and `docs/code-standards.md`.

## What to build

- One search box at the top of the sidebar, above the Resources header. Typing
  filters all four sections by name (resources also by type, commands also by
  script text, as their `set_query` does today): Resources, Mission sequence,
  Output (run and file names) and Files (paths). A section with no match stays,
  with its own short "No matches" line. Escape in the box clears it.
- The trees' own search boxes are not drawn in the sidebar. A tree used alone
  may keep drawing its box, so an opt-out on the tree is fine.
- The mission category filter buttons are not drawn in the sidebar. The Mission
  sequence header gets a small filter icon button (tooltip and accessibility
  label) whose menu lists All and each category, with the current one checked.
  While a filter is set the button looks active, and the existing status line
  that says a filter is on stays.
- Keyboard: Tab goes from the search box into the sections. Arrow Down from the
  box moves into the first section with a match. F1 in the search box opens the
  same help page as before for the sidebar.
- `panels/outline.rs` counts the height above each tree's rows (RESOURCE_CHROME,
  MISSION_CHROME). Correct these.

## Files you may edit

- `crates/app-desktop/src/panels/outline.rs`, a new `panels/outline_search.rs` if
  it helps (register it in `panels/mod.rs`), `panels/left_panel.rs`,
  `panels/workspace_files_panel.rs`, `resource_book.rs`, `mission_book.rs`,
  `output_wiring.rs`, `shell.rs` (near the line limit: keep new state in
  `OutlineState`), `outline_tests.rs`, and other `*_tests.rs` the change needs
- `crates/ui/src/components/`: `resource_tree.rs`, `mission_tree.rs`,
  `mission_tree_controls.rs`, `mission_tree_menu.rs`, `output_tree.rs`,
  `output_model.rs`, `mod.rs`, a new file if a file nears 500 lines
- Tests under `crates/ui/tests/`

## Tests

Write each new test first and see it fail.

- Typing in the sidebar box filters resources, mission commands, outputs and
  files; Escape clears it.
- No tree search box and no filter button row is drawn in the sidebar.
- The header filter menu sets and clears the category filter.
- Existing tests keep passing; a test of a removed control moves to the new one.
  Delete or loosen no test.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p ui --test <name> ...` for the targets you touched
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- The sidebar has one search box that filters all sections, and the category
  filter sits in the Mission header.
- The listed tests pass, clippy is clean for the two crates, and file and
  function length limits (500 and 60 lines) hold.
