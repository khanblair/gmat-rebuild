# P4-02: command panels and templates for every command

Worker: Haiku.

## Goal

`docs/build-plan.md` P4-02: "Command panels for all 38 commands. Each sets its fields and saves." Today the
panels give fields for 34 command types and there is no add template for `Set`, `Breakpoint` and the GMAT and
MATLAB function calls.

1. Find the list of 38 commands in `docs/scope/gmat-parity.md`. Report which have no panel fields and which
   have no add template.
2. Add the missing panel fields, and add templates for `Set` and `Breakpoint` only when stock GMAT loads them
   (find an example in `third_party/gmat` sample scripts or the help pages; read only). Function calls stay
   script editor only (owner question A9).
3. Add a test per added command that the panel's edit writes the expected script text.

## Files you may edit

- `crates/app-desktop/src/command_templates.rs` and its test file
- `crates/ui/src/components/command_form_model.rs`, `command_form_model/*.rs`, `command_panel.rs`
- `crates/app-core/src/script_sequence.rs` and its tests

Other workers are editing `crates/app-core/src/action_*.rs`, `actions.rs` and the script pane: do not edit them.

## Done when

- Your report lists each of the 38 commands with: panel fields yes or no, template yes or no, and why for each no.
- Each added panel or template has a test.
- Functions under 60 lines, files under 500 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
