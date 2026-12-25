# Task redesign-a-fix: close the gaps in the work area

Fix round for your own redesign-a delivery, from the lead's review and screenshots. All rules of
`.agents/tasks/redesign-a.md` still hold. The prototype is the design target: when a doc or an
existing layout rule disagrees with it, the prototype wins, and you say so in your report so the
lead can update the doc.

## Extra files you may edit

Everything listed in redesign-a.md, plus: `crates/app-core/src/run_log.rs` (and its tests),
`crates/app-desktop/src/view_arrange.rs` (and its tests), `crates/app-desktop/src/run_config.rs`,
`crates/app-desktop/src/resource_events.rs` and files under `resource_events/`,
`crates/app-desktop/src/run_controller*.rs`, and new files next to these. Do not edit
`engine-host`, `engine-protocol`, `engine-client`, `docs/` or any `Cargo.toml`. If a finding needs
one of those, say what and why in your report.

## A. Wrong behaviour (do these first)

A1. Apply must not write a value GMAT rejects (prototype shot `03-form-invalid.png`: red border,
the engine's message under the field, "Not applied" stays, the script is unchanged). Today
`GMAT Sat.DryMass = 850x;` reaches the script. Do not hand-write range rules: a negative SMA is
legal for a hyperbolic orbit. Get the verdict from the engine before the file is replaced
(`engine_client::pre_run_check` returns `LoadError { message, lines }`; find out whether a load
check of the candidate text is safe and cheap enough, how includes resolve, and use it if so).
Rejecting a non-number locally for a numeric field is fine as a first, cheap check. Never leave a
temporary file behind, never follow a symlink out of the workspace. Show me in the report that
`850x` is refused and `SMA = -1` with `ECC = 0.001` gets the engine's own message.

A2. An unset boolean shows as off (Report1 "Write report" is off, yet the report was written).
Show the engine's default for an unset field, or a clearly different "engine default" state.
Do not special-case one field. Check the default in `third_party/gmat` source (read only).

A3. False statuses: a stopped run that never used DC says "Solver DC: did not converge"; a paused
run shows "Running" in the footer and "Receiving messages" in Messages.

## B. Differences from the prototype

B1. Unsaved-changes question: replace the native prompt with an in-app dialog that matches
`21-unsaved-dialog.png` (scrim, rounded card, title, body, Cancel and Save and run; Escape
cancels, Return does not run by accident unless the prototype focuses that button).
B2. Load error: the header must not print the engine log under it (today a red paragraph of the
whole log, with full paths, pushes all panels down). Match `22-load-error.png`: header shows
outcome, run, time, Open record; the script bar shows "Load error on line N" when a line is known;
Messages lists the error line(s) as error rows with "Line N" links, and the engine's preamble lines
as info rows, not one huge error row. No message text may be lost.
B3. Running header: spinner, the solver name and iteration when solver progress exists
("Target DC, iteration 3"), elapsed time. Add "of N" only if N is read from the mission or the
engine. No percent and no progress bar: the app has no real total, and we invent none.
B4. Not converged header: add the miss text from the goals ("DC missed by ECC 0.0019"), as in
`24-not-converged.png`.
B5. Messages: time column (HH:MM:SS, UTC) on each row. Stamp the receipt time in
`app-core/src/run_log.rs` when the message is pushed.
B6. Compact window (`63-compact.png`, `64-compact-agent.png`): the outline stays docked down to
the minimum width and the agent panel opens over the work area. Today one side panel shows at a
time below 1100 px.
B7. Tabs: the mission script tab closes too, with the "No open tabs" state of `19-no-tabs.png`.
Closing it must never lose unsaved text (ask first), and it must reopen from the outline or the
file menu.
B8. Resources order as in the prototype: Spacecraft, Hardware, Propagators, Burns, Solvers,
Output; keep the other GMAT groups in their relative order.
B9. Mission sequence: show the `EndTarget` row (and `End...` rows of other blocks) as the
prototype does, not selectable for editing, counted in the caption. The collapse chevron of a
block shows on hover or keyboard focus only.
B10. The command panel under the outline takes half of the sidebar and pushes the selected row out
of view. Cap it (about 40 percent of the outline height, its own scroll), give it a close button,
and keep the selected row visible. No field or action of that panel may go away.
B11. Form: hide fields that are both read only and empty (the "Element1 units (empty)" rows).
Show the unit after a numeric field when the app already knows it.
B12. Run record: label burn variables by burn and element with "km/s" (an ImpulsiveBurn element
is km/s), and give goals the unit the summary view already uses (RMAG in km). Add only units you
can source from the code; guess none.
B13. Report view: columns use the full width, no header dividers, and "written by <ReportFile
name>" when a ReportFile's Filename matches. Keep the numbers as GMAT wrote them.
B14. Script error line: line number in the danger colour, if the editor allows it.

## Done when

- Each item A1 to B14 is fixed, or your report says exactly what stops it.
- `cargo fmt`, `cargo clippy -p ui -p app-desktop -p app-core --all-targets -j 4 -- -D warnings`
  and the tests for what you changed pass, including `plots`, `run_config` and
  `run_controller::stop_wait`, which did not run last time.
- New behaviour has a test (A1, A3, B1, B7 at least).
- Screenshots of A1, B1, B2, B3, B6, B7, B10 in the scratchpad `shots/app/` folder with prefix
  `d-`. Switch light and dark with the app's own control in the sidebar: the driver's
  `appearance` command bypasses the app theme and gives a mixed picture.

The test mission in the scratchpad `ws/` fails to load (tank too small). Use `ws2/`.
