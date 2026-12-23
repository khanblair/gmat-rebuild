# F2: diff view in the Script tab

Worker: Claude Haiku.

## Goal

F2 in `docs/product-scope.md` lists a diff view. `DiffView` (`crates/ui/src/components/diff_view.rs`) is
used only in agent tool-call rows. Add a "Show changes" toggle to the Script tab that shows the editor
text against the saved file, using `DiffView`. When there is no difference, say so. In the unsynchronized
state, say which two texts are compared. Read `docs/ui-rules.md`, `docs/ui-tokens.md`. A 10,000 line
script must not freeze the window: cap or compute off the interface thread.

## Files you may edit

`crates/ui/src/components/`: `script_editor*.rs`, `diff_view.rs` (keep its public signature, another
worker's file uses it), `line_diff.rs`, `line_diff_tests.rs`; `crates/app-desktop/src/`: `script_pane.rs`,
`script_pane/`, `script_wiring.rs`, `script_pane_tests.rs`; `crates/ui/tests/script_editor*.rs`.

## Done when

Tests cover the toggle with and without changes.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.

Another worker owns `crates/app-desktop/src/main.rs`: if you need a new `mod` line there, put the new module behind a `#[path]` mod in a file you own, or give the line in your report.
