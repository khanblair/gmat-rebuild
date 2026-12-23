# P3-02: a designed panel for `FileInterface`

Worker: Haiku.

## Goal

`docs/product-scope.md` F9: "The `FileInterface` resource gets its panel in P3." Eight resource types have
designed sections; `FileInterface` shows the generic field list. Give it designed sections like the others,
using only the fields the engine reports for it, with GMAT's own field names kept visible. Find the fields in
the GMAT help page for `FileInterface` (under `third_party/gmat`, read only) and in the field list tests.

## Files you may edit

The files that define the designed resource sections and their tests (find them; start in
`crates/app-desktop/src/resource_*.rs` and `crates/ui/src/components`). Do not edit `script_*.rs`,
`workspace_*.rs` or anything in app-core: another worker is in the script pane. If you need a change there,
say so in your report.

## Read first

`docs/ui-rules.md`, `docs/ui-registry.md`.

## Done when

- A test shows the `FileInterface` panel groups its fields into the sections, and a field the engine does not
  report is not shown.
- No field the engine reports is hidden.
- Functions under 60 lines, files under 500 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
