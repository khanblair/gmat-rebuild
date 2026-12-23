# F9: report a missing Python setup before a run

Worker: Claude Haiku.

## Goal

F9 in `docs/product-scope.md`: "setup problems are reported before a run". Today the Python message is
added only after a failure (`crates/app-core/src/python_hint.rs`). The pre-run check
(`crates/app-core/src/run_check.rs`) already finds Python calls. When a mission has a Python call and the
engine install has no Python plugin or no usable Python, the check says so with the same words, before
the run. Read how the build adds the plugin (`scripts/build-engine`, `engine-host/README.md`) to decide
what "installed" means, from files only: the check never runs Python or any other program.

## Files you may edit

`crates/app-core/src/run_check.rs`, `python_hint.rs`, new files beside them with the `mod` line in
`crates/app-core/src/lib.rs`, and `crates/app-core/tests/`: `run_check.rs`, `run_check_paths.rs`,
`python_hint.rs`.

## Done when

Tests cover: Python call with the plugin present, with it absent, and a mission with no Python call.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.

Another worker owns `crates/app-desktop/src/main.rs`: if you need a new `mod` line there, put the new module behind a `#[path]` mod in a file you own, or give the line in your report.
