# F1: unsaved `.py` text survives a system quit

Worker: Haiku.

## Goal

A mission with unsaved text is kept over a system quit through a recovery file. A shown `.py` file has
`recovery_file: None` (`show_python_file` in `crates/app-desktop/src/script_wiring.rs`), so its unsaved text is
lost. Give it a recovery file the same way the mission gets one (`recovery_path` is keyed by the file path),
and check that the recovery is offered again when that `.py` file is opened.

## Files you may edit

- `crates/app-desktop/src/script_wiring.rs`, `script_pane.rs`, `script_pane/*.rs`
- `crates/app-desktop/src/workspace_files_tests.rs`, or a new test file next to it (name the `mod` line in your
  report if `main.rs` needs one)

## Done when

- A window test: unsaved `.py` text is written to its recovery file the way mission text is, and opening that
  `.py` again offers it.
- The mission's own recovery is unchanged.
- Functions under 60 lines, files under 500 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
