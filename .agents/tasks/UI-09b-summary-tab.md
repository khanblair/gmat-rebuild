# UI-09b: the command summary opens as a document tab

## Goal

The command summary is drawn in a small split under the sidebar, where it cannot
be read. Show it as a document tab in the work area instead.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Sidebar" and
"Work area") and `docs/code-standards.md`. The tab model is `documents.rs`
(`DocKind::Command` is reserved for this) and the window side is
`shell_documents.rs` and `panels/work_area.rs`.

## What to build

- "Show summary" (the command panel button, the tree menu item and any menu bar
  item that exist today) opens one summary tab and focuses it. Its title is
  "Summary: " and the command's name, or its type when it has no name.
- There is at most one summary tab. Selecting another command while it is open
  shows that command in it and renames it. With no command selected it shows
  the empty state it shows today.
- "Show summary" again for the same command while the tab is focused closes it,
  as the toggle does today.
- Closing the tab (button or key) stops any read in progress, as closing the
  panel does today.
- A mission change, a rename or removal of the command, and a new run keep the
  behaviour they have today.
- From 1600 px the tab sits in the right group, with the plots.
- The split under the sidebar keeps the command panel only.
- Command names come from the script: show them as plain text.
- `shell.rs` is near the line limit: put new window methods in
  `shell_documents.rs` or `summary_wiring.rs`.

## Files you may edit

- `crates/app-desktop/src/`: `summary_wiring.rs`, `summary_book.rs`,
  `mission_events.rs`, `documents.rs`, `shell_documents.rs`, `shell_actions.rs`,
  `panels/{work_area,doc_tabs,left_panel}.rs`, `mission_book.rs`, and the
  `*_tests.rs` the change needs

## Tests

Write each new test first and see it fail.

- "Show summary" opens a focused tab with the command's name, and the sidebar
  split holds no summary.
- Selecting another command renames the tab; closing the tab closes the
  summary.
- Existing summary tests keep passing; a test that looked for the panel under
  the sidebar now looks for the tab. Delete or loosen no test.

## Commands you may run

- `cargo fmt -p app-desktop`
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo clippy --offline -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

Run no other shell command: no `cat`, `sed`, `grep`, `python`, heredoc or pipe.
Read and edit files with your Read, Edit and Write tools, and search with your
Grep and Glob tools.

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter, nothing workspace-wide, no `cargo clean`, no
release build. One cargo command at a time. Do not kill any process; if a test
hangs, stop and report it. Do not call the advisor tool.

## Done when

- The summary is a tab, the sidebar split holds the command panel only, the
  listed tests pass, clippy is clean for the crate, and file and function length
  limits (500 and 60 lines) hold.
