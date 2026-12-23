# F13: help on every panel and sample missions

Worker: Claude Haiku.

## Goal

F13 in `docs/product-scope.md`: "context help per panel, searchable reference, sample missions and
tutorials"; check "every panel opens its help page".

1. The Mission panel header has no Help button (`mission_book.rs`, `panel_header("Mission", None, cx)`),
   and the Resources header has only Close (`resource_book.rs`, `panels/left_panel.rs`). Add the same
   help button the other panels have, opening that panel's page. Label it as they do ("Open help").
2. Sample missions: list the `.script` files in the engine's own samples folder (the engine install the
   app already knows; read the files in place, never copy them into the repository), with the tutorials
   (`Tut_*`) first, searchable by name, from the help panel. Opening one asks where to save a copy (system
   save panel) and opens the copy through the same request as Open, so unsaved editor text is protected.
   Never write into the engine folder. Read `docs/security.md` (files).

## Files you may edit

`crates/app-desktop/src/`: `mission_book.rs`, `resource_book.rs`, `panels/left_panel.rs`,
`help_wiring.rs`, `help_window_tests.rs`, new `sample_missions.rs` and its tests;
`crates/ui/src/components/`: `help_model.rs`, `help_panel.rs`, `panel_header.rs`;
`crates/app-core/src/help_library.rs` and `crates/app-core/tests/help.rs`.

## Done when

Tests cover: both help buttons open a page, the sample list order and search, and that opening a sample
writes only the chosen copy.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.

Another worker owns `crates/app-desktop/src/main.rs`: if you need a new `mod` line there, put the new module behind a `#[path]` mod in a file you own, or give the line in your report.
