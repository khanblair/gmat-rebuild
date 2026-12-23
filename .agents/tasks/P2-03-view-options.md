# P2-03: the 3D view follows the script's view settings

Worker: Haiku.

## Goal

The engine host stores the view settings of `OrbitView` and `OpenFramesInterface` but sends none of them, so
the orbit view ignores the script. `engine-host/README.md` lists which are "stored but draw nothing".

1. `PlotOpenFrame` gets an optional `view` block, sent for orbit views only, absent for other kinds and
   accepted when missing: the switches `Axes`, `XYPlane`, `EclipticPlane`, `Grid`, `SunLine`, and the camera
   settings `ViewPointReference`, `ViewPointVector`, `ViewDirection`, `ViewScaleFactor`, `ViewUpAxis`,
   `UseInitialView`, resolved by the host to an eye position, a target and an up vector in the plot's
   coordinate frame where the value is a vector or a celestial body. A reference the host cannot resolve to a
   fixed point is left out.
2. `viz` draws the axes, the XY plane, the ecliptic plane and the Sun line when on, and the grid only when on
   (GMAT's default is off). Lines differ by more than colour (`docs/ui-rules.md`); colours come from the theme.
3. With `UseInitialView` on and a camera given, the view starts from it; "reset view" returns to it. Without
   one, today's automatic fit stays.

Stars and constellations are out of scope.

## Files you may edit

- `engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`, `engine-host/README.md`
- `crates/engine-protocol/`, `crates/engine-client/` where a literal needs the field
- `crates/viz/`, `crates/app-core/src/run_plots.rs` and its tests
- `crates/app-desktop/src/plots/*.rs`, `view_snapshot.rs`, `view_window_tests.rs`, `scripts/engine_host_tests/`

Do not edit `script_*.rs`, `workspace_*.rs`, `resource_*.rs` or `crates/ui`: other workers may be there.
Read `third_party/gmat` for behaviour; never change it.

## Done when

- A protocol test round-trips the block and reads a frame without it.
- `viz` tests show each switch adds or removes its lines, and that a given camera sets the start and reset view.
- `scripts/engine_host_tests` has a case that checks the block for a sample with `ViewPointVector` (the lead
  builds the host and runs it; do not touch `build/engine`).
- Source files under 500 lines, functions under 60.

## Commands you may run

`rustfmt --edition 2024 --check <file>`, no pipes, chains, sed, python, cargo or git,
`rg`, `ls`, `cat`, `wc -l`.
