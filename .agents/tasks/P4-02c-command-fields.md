# P4-02c: designed fields for the commands that edit as one statement

Worker: Codex gpt-5.6-luna.

## Goal

P4-02 reads "Command panels for all 38 commands. Each sets its fields and saves." Only 16 types have
field parsing (`crates/ui/src/components/command_form_model.rs`); the rest show one box with the whole
statement. Give fields to the commands whose GMAT panel has them: `Write`, `Stop` (none),
`BeginFileThrust`, `EndFileThrust`, `ClearPlot`, `MarkPoint`, `PenUp`, `PenDown`,
`UpdateDynamicData`, `CommandEcho`, `Global`, `FindEvents`, `RunSimulator`, `RunEstimator`,
`RunSmoother`, `Set`, `CallGmatFunction`, `CallMatlabFunction`, `CallPythonFunction`. Check each
command's script syntax in `third_party/gmat` (read only) and its samples. Where a statement does not
match the form you parse (options, comments, unusual layout), fall back to the whole statement box, as
the parser does today, so nothing is lost on save.

## Rules

- Parsing then writing an unchanged field set gives back the same statement.
- The command label, its name in quotes and any trailing comment or brace options survive a save.

## Files you may edit

- `crates/ui/src/components/command_form_model.rs`, `command_form_model/`, `command_panel.rs`, and
  their tests under `crates/ui`

## Done when

A test per command round-trips a sample statement and edits one field.

## Write only

Another worker is writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures. If you need a new module file under app-desktop, give
the `mod` line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split a file rather than deleting blank lines), functions under 60 lines, at most 5 function
arguments.
