# P3-05 part 2: hover names and the gate before the mission changes

Worker: Haiku. Read `.agents/tasks/P3-05-resource-panel.md` first. Part 1 added the "field script names"
setting (Always or On hover) and a prompt for unapplied values when picking another resource.

## Goal

- With "On hover", a field shows its script name only while the pointer is over the field or it has keyboard
  focus. With "Always" nothing changes.
- The same Apply, Discard, Cancel prompt before anything else drops typed values: tree add, clone, rename and
  delete; opening, closing or reloading the mission; reload after a script save.
- An Apply that fails keeps the typed values on screen and shows the error.

## Files you may edit

- `crates/ui/src/components/field_row.rs`
- `crates/app-desktop/src/panels/resource_panel.rs`, `resource_events.rs`, `resource_events/unsaved.rs`,
  `resource_events/unsaved_tests.rs`, `resource_book.rs`, `resource_ops.rs`, `script_gate.rs`, `ui_settings.rs`

## Done when

- Window tests: each path above asks, and Cancel leaves the typed values. A failed Apply keeps them.
- A test for the hover setting on the field row.
- Limits: 500 lines a file, 60 lines and 5 arguments a function.

## Rules for this run

Do not run cargo or any build: the lead does. Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or
chained commands. Edit only the files listed. Read `docs/ui-rules.md` and `docs/ui-tokens.md` first. End with
the report format in AGENTS.md.
