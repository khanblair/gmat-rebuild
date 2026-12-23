# P4-07 part 2: add a function call from the mission tree

Worker: Haiku. Read `.agents/tasks/P4-06-mission-tree.md`. Part 1 added
`crates/app-core/src/function_signature.rs` (parse a function file's signature, build the call line).

## Goal

The add menu lists one "Call <name>" entry per GmatFunction resource of the mission. The call line is filled
from the function file's `function` line (`FunctionPath` field of the resource), and the user can edit the
inputs and outputs before it is added. A file that is missing, outside the mission folder or without a
signature gives a plain message and an empty template. Check in `third_party/gmat/src` how the interpreter
reads a call with no outputs, and fix `call_line` if `[] = Name();` is not accepted.

## Files you may edit

- `crates/app-core/src/function_signature.rs`
- `crates/app-desktop/src/command_templates.rs`, `mission_events.rs`, `mission_ops.rs`, `mission_book.rs`,
  `panels/command_panel.rs`, `mission_window_tests.rs`, `mission_ops_tests.rs`
- Not `resource_ops.rs`: another task owns it. Call its functions, and report if one is missing.

## Done when

- A window test adds a call to a function resource with two inputs and one output and finds it in the sequence.
- Tests for the missing file and no-signature messages.
- Limits: 500 lines a file, 60 lines and 5 arguments a function.

## Rules for this run

Do not run cargo or any build: the lead does. Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or
chained commands. Edit only the files listed. Never change `third_party/`. End with the report format in
AGENTS.md.
