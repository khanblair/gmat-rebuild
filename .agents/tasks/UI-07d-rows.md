# UI-07d: sidebar rows show name, then type or time at the right; engine logs fold

## Goal

Make sidebar rows read as a list: icon, name, and the type or time at the right
in the muted color, 24 px high. Put engine log files under one folded row.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Sidebar"),
`docs/ui-rules.md` and `docs/code-standards.md`.

## What to build

- Resource rows: the name at the left (cut with an ellipsis when long), the type
  at the right in the muted color, not "name (type)". The type may also be cut,
  but the name keeps at least half of the row. The Error tag stays, after the
  type. The accessibility label does not change.
- Mission rows: the same layout with the command type at the right. A command
  with no name of its own shows its type at the left and nothing at the right.
  The accessibility label does not change.
- Run rows: one 24 px line with the chevron, mission name, outcome (icon and
  word, as today, never color alone) and the start time at the right, muted.
  A run with a reason keeps a second line for it (40 px in all). The file count
  is no longer drawn.
- The start time: the stored value looks like `2026-12-23T16:12:05.123Z` and is
  UTC. Show it as `12-23 16:12 UTC`. A value of another shape is shown as it is.
  The stored value, the sort order and the accessibility label do not change.
  Do not add a library and do not convert to local time.
- Logs: add a `Log` kind to `RunOutputFileKind` for engine log files (extension
  `log`, or a file name that starts with `GmatLog`, any case). Reports, plots and
  other files are listed under their run as today. Log files sit under one row
  "Logs (n)" below them, folded at first. A click, Return or Space toggles it,
  and Right and Left unfold and fold it, the same as run rows. A sidebar search
  that matches a log file shows it unfolded. A run with no log file has no such
  row.

## Files you may edit

- `crates/ui/src/components/`: `resource_tree_rows.rs`, `mission_tree_rows.rs`,
  `output_rows.rs`, `output_model.rs`, `output_tree.rs`, `mod.rs`, `tokens.rs`
  is not to be changed; add a new file if a file nears 500 lines
- `crates/app-desktop/src/`: `output_load.rs`, `output_wiring.rs`,
  `output_tests.rs`, and other `*_tests.rs` the change needs
- Tests under `crates/ui/tests/`

## Tests

Write each new test first and see it fail.

- The time text for a normal value, and a value of another shape.
- `GmatLog.txt` and `engine.log` are logs; `report.txt` is a report.
- The flattened rows hold one folded Logs row; toggling it shows the log files;
  a search that matches a log file shows it.
- A run row without a reason is 24 px high.
- Existing tests keep passing. Delete or loosen no test; if a test asserts the
  old row text or height, update it to the new value and say so in your report.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p ui --lib -- <filter>`
- `cargo test --offline -p ui --test <name> ...` for the targets you touched
- `cargo test --offline -p app-desktop -- <name filters for the tests you touched>`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.
Save command output under `.agents/logs/UI-07d-lead/` if you need to read it.

## Done when

- Rows look as described, logs fold, and the listed tests pass.
- Clippy is clean for the two crates, and file and function length limits (500
  and 60 lines) hold.
