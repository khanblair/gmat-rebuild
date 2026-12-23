# UI-07b: no button rows in the trees; add from the header

## Goal

The resource and mission trees draw rows of Add, Clone, Rename, Delete, Append,
Insert and Summary buttons. Row menus, the Edit menu and keys now do all of
these, so the rows go and adding moves to a "+" on each section header.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` (section
"Sidebar"), `docs/ui-rules.md` and `docs/code-standards.md`.

## What to build

- Remove the button row from the resource tree and from the mission tree. The
  rename line, the delete confirmation and the status lines stay.
- The Resources and Mission sequence headers each get a small "+" icon button
  with a tooltip and an accessibility label. It opens a menu grouped by type:
  one submenu (or titled group) per resource group, or per command category.
  Choosing an item emits the same event the old add list emits (add a resource
  of that type; append that command). The `ui` crate can offer the button, so
  the app only places it in the header. Folded sections keep their "+".
- The add list that keys (N, A, I, O), the Edit menu and the row menu open
  stays, but it is a scrollable list grouped under type headings, one row per
  type, not a wrap of chips. Keyboard use of it keeps working.
- `panels/outline.rs` counts the height a tree needs above its rows
  (`TREE_CHROME`). Correct it, now that the button row is gone.

## Files you may edit

- `crates/ui/src/components/`: `resource_tree.rs`, `resource_tree_controls.rs`,
  `resource_tree_menu.rs`, `resource_tree_actions.rs`, `mission_tree.rs`,
  `mission_tree_controls.rs`, `mission_tree_menu.rs`,
  `mission_tree_actions.rs`, `mod.rs`, and a new file for the header add menus
  if you need one (several files are near the 500-line limit)
- `crates/app-desktop/src/panels/outline.rs`, `outline_tests.rs`
- Tests: `crates/ui/tests/resource_tree.rs`, `resource_tree_menu.rs`,
  `mission_tree.rs`, `keyboard_focus.rs`, `key_activation.rs`, and any
  `crates/app-desktop/src/*_tests.rs` that used a removed button

## Tests

Write each new test first and see it fail.

- Neither tree draws its button row.
- Each "+" opens a menu, and choosing an item emits the add or append event.
- The add list opened by a key is grouped and a type can be chosen with the
  keyboard.
- A test that used a removed button moves to the key, menu or "+". Delete or
  loosen no test.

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

- No button row in either tree, and every action the rows had still works from a
  menu or a key.
- The listed tests pass, clippy is clean for the two crates, and file and
  function length limits (500 and 60 lines) hold.
