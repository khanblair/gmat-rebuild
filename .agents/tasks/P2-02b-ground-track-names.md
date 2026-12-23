# P2-02b: name the satellites on the ground track

Worker: Codex gpt-5.6-luna.

## Goal

The ground track shows each satellite by its spacecraft name instead of "Satellite 1".

The host sends no names today because it could not confirm that GMAT's satellite order matches the
plot's `Add` list (see "No satellite names are sent" in `engine-host/PROTOCOL.md`; GMAT sets the
order through `SetRefObject` calls, `GroundTrack.cpp` near line 1404). Read the GMAT source in
`third_party/gmat` (read only) and find an order the host can rely on. If there is one, send the
names in the `objects` field of the ground-track `plot-open` frame, in `object_index` order, and
keep `satellites` as it is. `PlotOpenFrame` already has `objects`. If there is no reliable order,
change nothing and report why.

## Rules

- A name must never be attached to the wrong satellite. When the number of names and the satellite
  count differ, the host sends no names and the app numbers the satellites as it does now.
- Ground stations and other non-spacecraft entries in the `Add` list are not satellites.
- Cap the names at the 256 satellite cap and 256 bytes each.
- Follow the names through to the app: the open, the appended samples and any path that rebuilds an
  open frame from a stored plot summary (`crates/app-desktop/src/plots/mod.rs`, `open_frame`). If the
  summary does not keep the names, say which file would have to change.
- Names are script text: escape them for display the way the plot name is escaped.

## Files you may edit

- `engine-host/plot_ground.cpp`, `engine-host/plot_receiver.cpp`, `engine-host/plot_receiver.hpp`,
  `engine-host/plot_limits.hpp`, `engine-host/PROTOCOL.md`
- `scripts/engine_host_tests/ground_display.py`
- `crates/app-desktop/src/plots/ground.rs`, `crates/app-desktop/src/plots/mod.rs`, and their test files
  in `crates/app-desktop/src/plots/`

Another worker is editing `crates/app-desktop/src/run_stop_wait*.rs` and `script_pane/session.rs`.
Leave those alone.

## First pass: write only

Another build is running on this machine. In this pass run **no** build or test command (no cargo,
cmake, `scripts/build-engine-host` or `scripts/test-engine-host`). Write the code and the tests, then
report. A later message asks you to build and test.

## Done when

- A ground track run with two spacecraft, added in an order different from their creation order,
  labels each track with the right name (a test in `ground_display.py` that would fail if the two were
  swapped).
- A count mismatch falls back to numbers, with a test.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`. Source files stay under 500 lines, functions under 60.
