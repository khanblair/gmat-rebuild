# P4-02b: save field edits on block commands

Worker: Codex gpt-6-sol (fix run).

## Finding

The command panel shows fields for block commands (`Target`, `Optimize`, `If`, `For`, `While`,
`BeginScript`), but saving any of them is refused: `edit_write` in
`crates/app-desktop/src/mission_ops.rs` returns `BLOCK_EDIT_REFUSAL` for every block. So P4-02 ("each
command sets its fields and saves") fails for them.

## Goal

A field edit on a block command rewrites only that block's opening statement and leaves its body, its
closing keyword, comments and layout byte for byte. Use the audited `sequence.*` actions; if they
cannot replace an opening statement alone, extend them in app-core with the same guards the other
writes have (digest check, shared line, included file, size limits). An edit that would change the
block's command type, or add a second statement, is refused. Rename of a block keeps working or keeps
its refusal, and do not loosen any other refusal. Deleting and moving blocks stay as they are.

## Files you may edit

- `crates/app-core/src/script_sequence*.rs`, `action_sequence*.rs`, and their tests under
  `crates/app-core`
- `crates/app-desktop/src/mission_ops.rs`, `mission_ops_tests.rs`, `mission_events.rs`,
  `mission_window_tests.rs`
- `crates/ui/src/components/command_form_model.rs`, `command_form_model/`, `command_panel.rs`, and their
  tests

## Done when

- A test edits a field of each block type in a nested mission and the rest of the script is unchanged.
- A test shows a header edit that would break the block (another command type, two statements, a
  closing keyword) is refused.

## Write only

Other workers are writing in this folder at the same time, on other files. Run **no** build or test
command. Edit only your listed files. The lead builds and tests everything after all workers finish and
sends you any failures. If a test needs a new test file, put the file in your folder and give the `mod`
line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (move code into a new file rather than deleting blank lines), functions under 60 lines, at most
5 function arguments.
