# P1-10: hostile fixtures for external force model and Python commands

Worker: Claude Haiku. Tests and fixtures only. If the check classes a hostile fixture wrongly, keep the
test and say so in your report; do not change app or host code.

## Goal

P1-10 reads "Hostile fixtures are classed `external`" (`docs/build-plan.md`, `docs/security.md`). Two
cases never ran on the real host because the plugins were not built then: the external force model and
Python commands. They are built now (see `engine-host/README.md`, P5-03). Look at
`crates/app-core/tests/run_check_live.rs`, `tests/fixtures/check-python.script` and
`check-external-force.script`. Make the live test cover both on the real host, including that the
pre-run check never runs the Python code (a fixture whose Python call would create a marker file in the
test folder, asserted absent).

## Files you may edit

`crates/app-core/tests/run_check_live.rs`, `tests/fixtures/check-*.script`, new files under
`tests/fixtures/`.

## Done when

The live test has both cases and follows how the file is written.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
