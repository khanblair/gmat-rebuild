# UI-10: resource form as label and value columns, with a pop-up for long choices

## Goal

The resource form draws every choice as a button, so one date format field shows
ten buttons. Apply and Revert are always on screen. Make it read as a native
Mac settings form.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Work area"),
`docs/ui-rules.md`, `docs/ui-tokens.md` and `docs/code-standards.md`.

## What to build

- Fields keep their section groups. Each field is one row with a label column of
  fixed width and a value column. A unit is written after the value, in the
  muted color.
- A choice field with more than three allowed values is one pop-up button: it
  shows the current value and opens a menu of the values with the current one
  checked. Three or fewer stay as buttons. The note for a value that is not in
  the list stays. The button's accessibility label names the field and the value.
- Apply and Revert are drawn only while the form has a change (or a write of it
  is pending, if the form has such a state). With no change there is no footer.
- "Show script" moves into a menu behind a small "more" button (icon, tooltip
  and accessibility label) at the right of the header. That button keeps the
  focus handle `script_focus`, so F1 and Tab behaviour stay.
- The header keeps the resource name and type. It shows "Modified", "Invalid" or
  "Loading" when true, and nothing when there is no change.
- A field error stays visible under its field, in words as today.
- Rows in the virtual list get the right height for the new layout: nothing is
  cut off and there are no large gaps.

## Files you may edit

- `crates/ui/src/components/`: `resource_panel.rs`, `resource_panel/*.rs`,
  `resource_sections.rs`, `resource_form_model.rs`, `mod.rs`; add a new file if a
  file nears 500 lines (`resource_panel.rs` is at 477)
- `crates/ui/tests/resource_panel*.rs`, `resource_form.rs`
- `crates/app-desktop/src/*_tests.rs` if a test there looks for a moved control

## Tests

Write each new test first and see it fail.

- A choice field with more than three values is one pop-up button, and picking a
  value from its menu sets the field (by click or keys).
- A choice field with two values still shows two buttons.
- A clean form draws no Apply or Revert; after a change both show.
- "Show script" is reached through the header menu and sends the same event.
- Existing tests keep passing. Where a test looks for a control that moved or
  became a menu item, change how it reaches the control and keep what it checks.
  Delete or loosen no test.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p ui --test <name> ...` for the targets you touched
- `cargo test --offline -p ui --lib -- <filter>`
- `cargo test --offline -p app-desktop -- resource app_menu documents`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

Run no other shell command: no `cat`, `sed`, `grep`, `python`, heredoc or pipe.
Read and edit files with your Read, Edit and Write tools, and search with your
Grep and Glob tools.

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- The form looks and works as described, the listed tests pass, clippy is clean
  for the two crates, and file and function length limits (500 and 60 lines)
  hold.
