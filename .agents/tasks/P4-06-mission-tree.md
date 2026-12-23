# P4-06 and P4-07: GMAT category groups, add a function call

Worker: Haiku.

## Goal

1. The mission tree filter's command categories follow GMAT's own groups. Find how GMAT R2026a groups or filters
   commands in its mission tree (`third_party/gmat/src/gui/mission/`, read only, never edit) and use the same
   names and members. Report the source file and lines. If GMAT has no such grouping, say so and stop part 1.
2. The add menu can add a GMAT function call `[out1, out2] = Name(in1, in2);` for each `GmatFunction` resource of
   the mission. Read the function file (its `FunctionPath`, relative paths from the mission folder) and take the
   inputs and outputs from the first `function [outs] = name(ins)` line; prefill them in editable fields. Read at
   most 64 KiB, only a regular file, and only inside the workspace; otherwise start with empty fields and say why.

## Files you may edit

- `crates/ui/src/components/mission_tree_model.rs`, `mission_tree_rows.rs`, `mission_tree_model_tests.rs`,
  `command_form_model.rs`, `command_panel.rs`
- `crates/app-desktop/src/mission_ops.rs`, `mission_ops_tests.rs`, `mission_book.rs`, `mission_events.rs`,
  `command_templates.rs`, `mission_window_tests.rs`, `mission_template_live_tests.rs`
- `crates/app-core/src/action_sequence.rs`, `action_sequence_types.rs`, `script_sequence.rs`,
  `script_sequence_edit.rs`, `script_sequence_tests.rs`, a new `function_signature.rs`

## Done when

- Tests: the groups; signature parsing (no outputs, one, several, comments, missing line, outside the workspace);
  the added line parses back into the sequence.

## Rules for this run

Write code and tests only. Do not run cargo, cmake, or any build or test: the lead builds and runs them.
Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or chained commands. Edit only the files listed.
The files already hold working code: read before you change. Files stay under 500 lines, functions under 60
lines and at most 5 arguments. Simple English in code and comments, no em-dashes or emoji.
If you add a module to `app-desktop` or `app-core`, do not edit `main.rs` or `lib.rs` unless listed: report the
`mod` line the lead must add. End with the report format in AGENTS.md, and list what you could not be sure compiles.
