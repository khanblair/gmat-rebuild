# P2-03: the engine reports each view's central body

Worker: Haiku.

## Goal

The app textures the orbit view's centre body, but the plot data names no central body, so
`crates/app-desktop/src/plots/textures.rs` assumes Earth. A Moon or Sun centred mission would show the wrong
globe.

- The engine host sends, with each orbit view (OrbitView and OpenFramesInterface) and ground track plot, the
  name of the body at the origin of the coordinate system the plotted points are in (ground track: the plot's
  central body). Find how the subscriber holds it in `third_party/gmat` (read only) and how the host builds the
  plot-open frame in `engine-host`.
- `PlotOpenFrame` gets `central_body: Option<String>`, absent for other plot kinds and accepted when missing.
  If the origin is not a celestial body (a barycentre or a spacecraft), send nothing.
- The orbit view gets `set_body_name` only when a body is reported. With none, set no body name, so the plain
  disc stays.
- The ground track view loads the Earth map only when the central body is Earth.

## Files you may edit

- `engine-host/*.cpp`, `engine-host/*.hpp` or `*.h`, `engine-host/README.md` (not `third_party`)
- `crates/engine-protocol/src/types.rs` and its tests
- `crates/engine-client` only where a `PlotOpenFrame` literal needs the new field
- `crates/app-desktop/src/plots/*.rs`, and other places in `crates/` that build a `PlotOpenFrame` literal,
  except `workspace_*.rs`, `script_*.rs` and `crates/app-core/src/action_*.rs` and `actions.rs`, which another
  worker is editing

## Done when

- A protocol test round-trips the field and reads a frame without it.
- A test shows the app sets the body name only when one is reported.
- The C++ change compiles by reading (the lead builds it). Say what you could not check.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no cmake, no git.
