# P3-01f: offer GMAT's choices for enumerated fields

Worker: Codex gpt-5.6-luna.

## Goal

Stock GMAT shows a dropdown for an enumerated field (for example `Spacecraft.DateFormat`,
`Propagator.Type`, `ReportFile.Delimiter` where GMAT lists choices). Our panel shows a text box:
`engine-host/describe.cpp` sends no choices and `crates/app-desktop/src/resource_catalog.rs` sets
`allowed: Vec::new()`. Send the engine's own list and show it with the form's existing choice control.
Find how GMAT gives the list (`GetPropertyEnumStrings` and what the GUI panels use, under
`third_party/gmat`, read only). Where the engine gives no list, the field stays text.

## Rules

- The key is optional in the protocol: an older host still works.
- Bound it (at most 256 choices of 256 bytes); a cut list is dropped, not shown partial.
- A script value that is not in the list stays shown and is not rewritten unless the user picks one.
- On and off fields keep their current control.

## Files you may edit

- `engine-host/describe.cpp`, `engine-host/PROTOCOL.md`, `scripts/engine_host_tests/describe.py`
- `crates/engine-protocol/src/` and its tests, `crates/engine-client` tests if they build the struct,
  `crates/app-core/src/engine_catalog.rs` and its tests
- `crates/app-desktop/src/resource_catalog.rs`, `resource_catalog_tests.rs`
- `crates/ui/src/components/resource_form_model.rs`, `resource_panel/`, and their tests

## Done when

The host test shows choices for `Spacecraft.DateFormat`, and a panel test picks one and gets one write.

## Write only

Another worker is writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures. If you need a new module file under app-desktop, give
the `mod` line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split a file rather than deleting blank lines), functions under 60 lines, at most 5 function
arguments.
