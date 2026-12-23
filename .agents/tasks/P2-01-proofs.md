# P2-01 and P4-04: plotted and summary values equal the engine's report values

Worker: Claude Haiku. Tests only. If a test would fail because the app is wrong, keep the test and say
so in your report; do not change app or host code.

## Goal

Read the lines for P2-01, P2-03 (F5 "plotted points match report values") and P4-04 in
`docs/build-plan.md`. `scripts/engine_host_tests/ground_values.py` already does this for ground track
points: follow it.

1. XY plot: run a script with an `XYPlot` and a `ReportFile` of the same parameters, and assert that
   every plot point the host sends equals the report row, within the digits the report prints.
2. Orbit view: the same for `OrbitView` points against the reported state.
3. Command summary: assert that the state values in the summary the host sends for a `Propagate` equal
   the values a `Report` writes right after it (`scripts/engine_host_tests/summary.py` shows how a
   summary is read).

Never loosen a tolerance to make a test pass; report the difference.

## Files you may edit

New files under `scripts/engine_host_tests/` and `scripts/engine_host_tests/main.py`.

## Done when

The three checks are part of `scripts/test-engine-host`. You may not run it; the lead does.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
