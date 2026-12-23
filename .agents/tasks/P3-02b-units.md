# P3-02b: units beside resource fields

Worker: Claude Haiku.

## Goal

`docs/ui-rules.md` asks for the unit beside every value that has one. Resource fields show none:
`crates/app-desktop/src/resource_catalog.rs` sets `unit: None`, though `FieldSpec` and `FieldRow` already
draw a unit. Carry the engine's unit through: `engine-host/describe.cpp` (see
`GmatBase::GetParameterUnit` and which classes override it, `third_party/gmat` is read only), the
`unit` field in `crates/engine-protocol/src/describe.rs` (optional on the wire, like `choices`),
`crates/app-core/src/engine_catalog.rs`, then `resource_catalog.rs`.

## Rules

- Show only what the engine reports. Never guess or hard-code a unit per field name.
- Cap the length of the text, drop control characters, and leave the unit out when empty, too long or a
  placeholder (find what GMAT returns when it has none).
- A call that throws must not fail the describe of the type.
- If the engine reports units for almost no field, say so in your report with the list of types that do.

## Files you may edit

`engine-host/describe.cpp`, `crates/engine-protocol/src/describe.rs`,
`crates/app-core/src/engine_catalog.rs`, `crates/app-desktop/src/resource_catalog.rs`,
`crates/app-desktop/src/resource_catalog_tests.rs`, `crates/app-core/tests/engine_catalog.rs`,
`crates/app-core/tests/engine_catalog_live.rs`, `scripts/engine_host_tests/describe.py`.

## Done when

A wire test and a catalog test cover the unit, and the host test asserts at least one real unit.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
