# UI-12: the messages panel

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Messages", "Exact values"), `docs/ui-rules.md` and
`docs/code-standards.md`.

## What to build

- Header: "Messages", the run number, error and warning counts, and a segmented
  filter. No "Open help" button, no time zone header, no word column for the kind.
- Rows: time, severity icon, text; a one-line row is 20 px high. The severity
  stays readable by screen readers as a word. Longer messages keep their line
  breaks. The solver progress line stays above the rows, as today.
- The time stays in UTC as today (no new crate).

## Files you may edit

- `crates/ui/src/components/message_list.rs`, `message_rows.rs`, `message_model.rs`
- `crates/app-desktop/src/panels/messages_panel.rs`, `crates/app-desktop/src/messages_tests.rs`
- `crates/ui/tests/message_list.rs` (new or existing)

If another file must change, say so in your report instead.

## Tests

The filter shows only the picked kind, the counts match the rows, and a one-line
row is 20 px high.

## Rules: several workers are writing at once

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
