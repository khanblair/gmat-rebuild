# P2-02c: prove the ground track values match GMAT

Worker: Codex gpt-5.6-luna.

## Goal

The P2-02 done-when line in `docs/build-plan.md` reads "Matches stock GMAT on 3 samples". The host
streams longitude and latitude per satellite (`engine-host/plot_ground.cpp`, `engine-host/PROTOCOL.md`),
and nothing checks those numbers. Add host tests that do.

For three samples under `third_party/gmat/application/samples` that create a GroundTrack (read only;
pick ones this build loads, with different orbits, and at least one with two spacecraft or a non-Earth
body if one exists), run a temporary copy of the script that also reports each spacecraft's planetodetic
latitude and longitude for the same central body from GMAT itself (a `ReportFile` with the matching
`Sat.<Body>.Latitude` and `Sat.<Body>.Longitude` parameters), and compare the streamed points with the
report values at the same epochs. GMAT's own parameters are the reference: take the tolerance from what
the printed precision and GMAT's two code paths justify, state the reason in the test, and do not
widen it to make a failing case pass. A real mismatch is a finding: report it.

## Files you may edit

- `scripts/engine_host_tests/ground_values.py` (new)
- `scripts/engine_host_tests/main.py` (only to run the new cases)
- `scripts/engine_host_tests/ground_display.py`

## First pass: write only

Run **no** build or test command (no cargo, cmake, `scripts/build-engine-host` or
`scripts/test-engine-host`). A later message asks you to run the suite.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`. Files stay under 500 lines.
