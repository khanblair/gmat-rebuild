# P1-05 and P2-03: the editor checks and the orbit line styles

Worker: Claude Haiku.

## Goal

Read the lines for P1-05 and P2-03 (feature F2 and F5 checks) in `docs/build-plan.md` and
`docs/product-scope.md`.

1. "Completion never offers a field the engine rejects": find where completion gets field names, and add
   a test (live tests are marked `#[ignore]` and read `GMAT_HOST` and `GMAT_ENGINE`, see
   `crates/app-core/tests/engine_catalog_live.rs`) that every offered field of every offered type is one
   the engine accepts.
2. "Typing stays inside the frame limit on 10,000 lines":
   `crates/ui/src/components/script_editor_perf_tests.rs` has an ignored budget test. Make sure it uses a
   10,000 line script, and say in your report what it does and does not measure.
3. "Plot lines differ by more than colour": check what `crates/viz` draws for several satellites. If
   they differ only by colour, add a second mark (dash pattern or point marker, as `docs/ui-rules.md`
   and the legend allow) with a test. If they already differ, add the test only.

## Files you may edit

`crates/app-core/tests/completion_fields_live.rs` (new),
`crates/ui/src/components/script_editor_perf_tests.rs`, `crates/viz/`, and the plot legend files under
`crates/app-desktop/src/plots/`.

## Done when

Each of the three has a test, or your report says why it cannot.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
