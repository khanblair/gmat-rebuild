# UI-06: sidebar actions without buttons

## Goal

Every action that a button offers in the resource and mission trees is also
reachable the Mac way: a context menu on the row, the Edit menu, and keys. The
button rows stay for now; the next task removes them.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` (section
"Sidebar"), `docs/ui-rules.md` and `docs/code-standards.md`.

## What to build

- **GPUI actions** for the tree operations, declared in the `ui` crate and
  exported: resources (add, clone, rename, delete) and mission commands
  (append, insert before, insert after, rename, delete, move up, move down,
  show summary). Each tree handles its own actions and emits exactly the event
  that its button emits today, with the same enabled rules and the same delete
  confirmation. A disabled button means the action does nothing.
- **Context menus:** a right click on a row selects that row and opens a menu
  with the actions that apply to it, disabled items shown disabled. Output tree
  rows get "Open", which does what a click does. gpui-component has a context
  menu; see `~/.cargo/registry/src/*/gpui-component-1.1.0/src/menu/`.
- **Edit menu:** the same actions, after a separator, in
  `crates/app-desktop/src/app_menu.rs`. A menu item reaches the focused tree.
- **Keys:** Return renames the selected item or command row (today it activates
  the row). Space still activates. Return on a resource group row still folds
  or unfolds it. F2, Delete, Backspace and the letter keys stay as they are.
- **Keys do nothing to the tree** while the search field or the rename field has
  the keyboard. Return or Delete typed there must never rename or delete a
  resource or command.

## Files you may edit

- `crates/ui/src/components/`: `resource_tree.rs`, `resource_tree_actions.rs`,
  `resource_tree_keys.rs`, `resource_tree_rows.rs`,
  `resource_tree_controls.rs`, `mission_tree.rs`, `mission_tree_actions.rs`,
  `mission_tree_controls.rs`, `mission_tree_keys.rs`, `mission_tree_rows.rs`,
  `output_tree.rs`, `mod.rs`, and new files `resource_tree_menu.rs` and
  `mission_tree_menu.rs` (several files are near the 500-line limit)
- `crates/app-desktop/src/app_menu.rs`, `actions.rs`, `app_menu_tests.rs`
- Tests: `crates/ui/tests/resource_tree.rs`, `crates/ui/tests/mission_tree.rs`,
  and any `crates/app-desktop/src/*_tests.rs` that relied on Return activating
  a tree row

## Tests

Write each new test first and see it fail.

- Each new action, dispatched with the tree focused, emits the same event as its
  button.
- Return on a selected resource or command starts a rename.
- Return and Delete typed in the search field or the rename field emit no
  rename or delete event.
- The Edit menu lists the new items.
- Existing tests that used Return to open a row move to Space. Delete or loosen
  no test.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p ui --test resource_tree --test mission_tree`
- `cargo test --offline -p ui --lib -- resource_tree mission_tree`
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- Every tree button's action works from the row menu, the Edit menu and its key.
- Keys typed in the search or rename field change nothing in the tree.
- The listed tests pass, clippy is clean for the two crates, and file and
  function length limits (500 and 60 lines) hold.
