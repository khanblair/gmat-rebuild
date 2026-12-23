# P3-01b: never write back a cut resource value

Worker: Codex gpt-6-sol (fix run).

## Finding

`resource.get` cuts a resource at 512 fields and each value at 1,024 characters and sets `truncated`
(`crates/app-core/src/action_resource.rs` around line 249, limits in `action_resource_types.rs`).
`fetch_detail` in `crates/app-desktop/src/resource_ops.rs` drops the flag, so the panel shows a cut value
as if it were whole and an edit writes the short text back over the long one. Long array or list
values lose data this way.

## Goal

A cut value can never be written back through the window. Mark which values were cut, show them as
read only with a short note that the script editor holds the whole value, and say when fields are
missing because of the field limit. Keep the action's reply bounded. If the MCP or agent tools can
write a value they read cut, say so in your report (their edit tool is outside this task unless the
fix is in your files).

## Files you may edit

- `crates/app-core/src/action_resource.rs`, `action_resource_types.rs`, and app-core resource tests
- `crates/app-desktop/src/resource_ops.rs`, `resource_catalog.rs`, `resource_events.rs`,
  `resource_book.rs`, `resource_tests.rs`, `resource_catalog_tests.rs`
- `crates/ui/src/components/resource_form_model.rs`, `resource_panel.rs`, `resource_panel/`, and their tests

## Done when

A test with a value longer than the limit shows the field read only and no write for it, and fails
without the fix.

## Write only

Other workers are writing in this folder at the same time, on other files. Run **no** build or test
command. Edit only your listed files. The lead builds and tests everything after all workers finish and
sends you any failures. If a test needs a new test file, put the file in your folder and give the `mod`
line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (move code into a new file rather than deleting blank lines), functions under 60 lines, at most
5 function arguments.
