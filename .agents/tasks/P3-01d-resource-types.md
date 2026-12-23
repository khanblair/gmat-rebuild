# P3-01d: offer only real resource types, and give Propagator its engine fields

Worker: Codex gpt-6-sol (fix run).

## Findings (confirmed on the real engine)

The describe catalog lists every object the engine's factories can make: resources, but also
parameters and math elements (`Abs`, `Sin`, `SMA`, `UTCGregorian` and hundreds more).

1. `addable_types_for` (`crates/app-desktop/src/resource_catalog.rs`) offers every catalog entry in the
   resource tree's add menu, and `group_for_type` puts the unknown ones under Variables.
2. A script's `Create Propagator P;` finds no catalog entry, because the engine names that type
   `PropSetup`, so the panel shows only the script's own fields.
3. `CelestialBody`, `FieldOfView` and `SolarSystem` from the parity list are not creatable types in the
   catalog (abstract bases, and a single built-in object).
4. The new `scripts/engine_host_tests/describe.py` requires `skipped_types == 0` while it also lists
   accepted omissions, so it can never pass. The host reports 6 skipped factory items and does not
   name them.

## Goal

- The add menu offers the resource types of `docs/scope/gmat-parity.md` that this engine can create
  with `Create <Type> name;`, and nothing else, each in a sensible tree group. `Propagator` is offered
  under that name.
- A `Propagator` resource gets the engine's `PropSetup` fields in its panel, including the integrator
  settings and the force model.
- The host test passes when every parity resource type is described (with `Propagator` as `PropSetup`),
  nothing the parity list names was skipped, cut or lost a field, and each accepted omission is named
  with its reason. It fails if a new parity type goes missing. It asserts `PropSetup` has `Type`, `FM`,
  `InitialStepSize` and `Accuracy` (report it if the engine does not list one of them).

## Files you may edit

- `crates/app-desktop/src/resource_catalog.rs`, `resource_catalog_tests.rs`, `resource_ops.rs`
- `scripts/engine_host_tests/describe.py`

Another worker is editing `crates/app-desktop/src/script_pane/recovery*.rs` and `run_controller_poll.rs`.

## Write only

Run **no** build or test command. The lead builds and tests afterwards and sends you any failures.

## Done when

- A test with a catalog holding math and parameter entries offers none of them.
- A test shows a `Propagator` resource with `PropSetup` fields.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines, functions under 60 lines, at most 5 function arguments.
