# P2-03: fix the Sun line, ecliptic plane and script camera

Fix run. Worker: Codex (`gpt-6-sol`).

## Goal

A read-only review found these in the 3D view (`.agents/logs/seam-review.codex.md`):

1. The Sun line and ecliptic plane almost never appear. `viz/src/orbit_reference.rs` needs streamed rows for an
   object named `Sun`, but the engine host streams spacecraft only.
2. The ecliptic plane is guessed from two Sun positions. GMAT computes it from the ecliptic frame's rotation at
   each epoch.
3. The script camera's distance is thrown away (`viz/src/orbit_start.rs`): eyes at 30,000 km and 300,000 km
   give the same zoom.
4. With a camera target away from the origin, the body disc is sized at the target's depth, so it no longer
   matches the grid and occlusion (`viz/src/orbit_camera.rs`).

For 1 and 2 the engine host sends the Sun direction and the ecliptic orientation in the view's frame, computed
with GMAT's own classes (read `third_party/gmat` for how its view draws both; never change it). Say in your
report at which epoch or epochs you send them and why that matches what GMAT shows. Keep the added data small
and bounded, and optional in the protocol.

For 3, keep the resolved distance and fall back to the automatic fit when there is none. Zoom limits still hold.

## Files you may edit

- `engine-host/*.cpp`, `*.hpp`, `PROTOCOL.md`, `README.md`
- `crates/engine-protocol/`, `crates/engine-client/` where a literal needs a field
- `crates/viz/`, `crates/app-core/src/run_plots.rs` and its tests
- `crates/app-desktop/src/plots/*.rs`, `view_snapshot.rs`, `view_window_tests.rs`

## Done when

- A test for each finding that fails without the fix.
- Existing protocol frames without the new fields still decode.
- Files under 500 lines, functions under 60.

## Commands you may run

`cargo test -p viz -p engine-protocol`, `cargo clippy -p viz -p engine-protocol --all-targets --offline -- -D warnings`,
`cargo fmt -p viz -p engine-protocol`,
`cargo check -p engine-client -p app-core -p app-desktop --tests --offline` (a new protocol field breaks
struct literals there), `rg`, `ls`, `cat`, `wc -l`. The lead builds the engine host: leave `build/` alone.
