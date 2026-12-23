# P3-01: field default values from the engine

Worker: Claude Code subagent (Haiku); Codex is out until 10:05.

## Goal

The resource panel shows nothing for a field the script does not set, because the engine's
describe answer carries no values. Send each field's default value and show it.

- A default is the value a newly created object of that type holds, written the way GMAT writes it
  in a script (numbers at GMAT's own precision, strings without added quotes, lists as GMAT writes
  lists).
- A value the engine will not give is absent. Never guess one and never send an empty string for
  "unknown".
- The panel shows a default as a default (placeholder text or a muted value, per
  `docs/ui-rules.md`), and showing it never writes it to the script.
- The describe answer stays bounded: cap the length of one value and keep every frame under the
  frame limit.

## Files you may edit

- `engine-host/describe.cpp` (add a new `engine-host/*.cpp` file and header if it grows past the
  limits; then also `scripts/build-engine-host` for the new object)
- `crates/engine-protocol/src/describe.rs` and its tests
- `crates/app-core/src/engine_catalog*.rs`
- `crates/app-desktop/src/resource_catalog.rs`, `resource_events.rs` and their tests
- `crates/ui/src/components/` files of the property panel, and their tests
- `scripts/engine_host_tests/` for a host check

## Read

`docs/code-standards.md`, `docs/architecture.md` (engine seam), `docs/ui-rules.md`,
`engine-host/README.md`.

## Done when

- A host test on the real engine: `Spacecraft.DryMass` has default `850` and `Spacecraft.DateFormat`
  has default `TAIModJulian`; every resource type still describes (same type count as before).
- Protocol round-trip test with and without a default.
- A window or model test: an unset field shows its default and the script text is unchanged.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
sh scripts/build-engine-host
sh scripts/test-engine-host
cargo test -p engine-protocol -p app-core -p app-desktop -p ui
cargo clippy -p engine-protocol -p app-core -p app-desktop -p ui --all-targets -- -D warnings
cargo fmt
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
