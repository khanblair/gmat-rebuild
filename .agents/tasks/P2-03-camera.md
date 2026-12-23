# P2-03: the 3D view starts from the script's camera

Worker: Haiku.

## Goal

The plot's `view` block now carries an optional camera (eye, target, up; see
`crates/engine-protocol/src/plot_view.rs`), and `viz` stores it but does not use it.

- `OrbitCamera` (`crates/viz/src/orbit_camera.rs`) is a turntable around the origin with Z up. Give it what it
  needs to start from eye, target and up: a target offset and an up vector, keeping today's drag, scroll and
  key behaviour and the zoom and pitch limits.
- With a camera given, the view starts from it, and "reset view" returns to it. Without one, today's
  automatic fit stays. A camera that is degenerate (eye equals target, up parallel to the view direction,
  values not finite) falls back to the fit.
- `orbit_view.rs` is at 500 lines: move code to a new module instead of growing it.

## Files you may edit

- `crates/viz/src/orbit_*.rs` and `lib.rs`, plus new files next to them

Another worker is editing the script tab in `app-desktop` and `ui`: leave those alone.

## Done when

- Tests: a camera looking down +Z from [0 0 a] with up +Y puts a point on +Y above the centre; reset returns to
  the given camera; a degenerate camera falls back; existing camera tests pass unchanged.
- Files under 500 lines, functions under 60, at most 5 arguments.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
