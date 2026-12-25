# Task redesign-b3: orbit view and XY plot

Third part of worker B. Same rules, scratchpad, driver use and report format as `redesign-b1.md`.

## Read first

Prototype markup lines 180 to 262 and the plot logic around them; screenshots `05-orbit-empty.png`,
`09-orbit.png`, `10-orbit-table.png`, `11-xy.png`, `12-xy-hover.png`, `13-xy-table.png`,
`61-light-orbit.png`.

## What to build

- Each plot opens as its own tab named after it (`OrbitView1`, `XYPlot1`), with the prototype's
  icon. Today one "Plot" tab holds a grid of views: showing views side by side must stay possible.
- Orbit view: one slim bar (Replay, Reset view, Data table), the view filling the rest, legend and
  drag hint over it, burn labels at the maneuver points when the app has their positions, the data
  table, and the empty state with "Run the mission".
- XY plot: the large figures (final and peak value of the plotted quantity), the chart, the hover
  line and tooltip, the data table, the empty state.
- Ground track view: the same bar and card style.
- The runs list in the outline shows, under each run, a row for each of its plots (`OrbitView1`,
  `XYPlot1`), as in the prototype (logic about line 1184), after the record and report rows. It
  opens that run's plot.

All controls that exist today (play, stop, step back and forward, slower, faster, maximise, close,
reset, table) stay reachable, by mouse and keyboard. They may move into a playback row that shows
while replaying or a menu. Figures come from the run's plot data; invent none.

## Files you may edit

`crates/viz/src/**`, `crates/app-desktop/src/plots/**`, `panels/{doc_tabs,work_area}.rs`,
`view_*`, `output_*`, the outline and runs-list files (`panels/outline*.rs`), `ui/src` chrome components and `kit.rs`, `icons.rs`, `assets/icons/`, and
their tests.

## Checks

As in b1, plus `cargo test -p viz` and clippy for `viz`.

## Done when

Each screenshot above is compared with the running app in dark and light, differences are named
with the reason, and the checks pass.
