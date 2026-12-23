# P2-03: load body textures and the Earth map in the app

Worker: Haiku.

## Goal

`crates/viz` can draw textured bodies and GMAT's world map, but the app never calls
`OrbitPlotView::set_texture_folder`, `set_body_name` or `GroundTrackView::set_texture_folder`, so every view
shows a plain disc or a bare grid. Wire them up.

- The textures are GMAT's own files in the engine folder: `<GMAT_ENGINE>/data/graphics/texture`. Read the
  engine folder from the launch configuration the app already has (`run_config.rs`). Do not add a new setting
  and do not copy the files into the repository.
- The orbit view gets the body the plot is centred on, from what the engine reports for the view. If the plot
  data names no central body, say so in your report, and use the name the data does give.
- A missing folder or file keeps today's fallback, with no error box.
- Loading stays off the interface thread (the viz setters already do this; do not read files yourself).

## Files you may edit

- `crates/app-desktop/src/plots/*.rs`
- `crates/app-desktop/src/run_config.rs` (only if an accessor is needed)

If another file must change, say so in your report. Other workers are editing `workspace_*.rs`, `script_*.rs`
and app-core: do not touch them.

## Done when

- A window test with a temporary texture folder shows that opening an orbit view and a ground track view asks
  for the right image path (or loads it), and that a missing folder leaves the views working.
- Functions under 60 lines, files under 500 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
