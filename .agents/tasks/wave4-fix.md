# wave4-fix: build the sequence actions and the resource tree wiring

Worker: Haiku. You have the build slot: you are the only one building or testing.

Two write-only deliveries (`.agents/tasks/P4-01c.md`, `.agents/tasks/P3-03c.md`) have never been compiled.

## Do

1. Fix every compile error and clippy warning, and get the tests passing. Fix causes: no removed or weakened test, no new `allow` attribute.
2. Run the ignored sample script tests for resources and for the mission sequence. Every sample that is refused must have a reason that is true of that script; where the reader is wrong, fix it. Put the counts and the refused samples with their reasons in your report.
3. The resource panel shows only the fields the script sets, all as text. Build plan P3-01 wants every field the engine lists. `app-core` has `engine_catalog::EngineCatalog`; give the window a way to get it for the session's engine (an accessor on `ActionSession` built from its launch settings, cached, loaded off the UI thread), and build the panel from the engine's fields with their types, showing the script's value where set and the engine's default otherwise, as `ui`'s `resource_form_model` expects. With no engine configured, keep the script-only view and say so. The list of types offered by "add" comes from the catalog too. Test with a fake describe source.
4. Every file stays at or under 500 lines; `shell.rs` is at 500 now.

## Files you may edit

`crates/**` except `Cargo.toml` files.

## Allowed commands, one at a time, always with `-j 4`

- `cargo fmt --all`
- `cargo clippy -j 4 --keep-going --workspace --all-targets --offline -- -D warnings`
- `cargo test -j 4 -p app-core -p agent -p mcp -p ui -p app-desktop --offline --no-fail-fast -- --test-threads=4`
- `cargo test -j 4 -p app-core --offline <test name> -- --ignored`
- `sh scripts/check-file-length`
- `sh scripts/lint-text`

## Done when

- All the commands above pass.
- Files are at most 500 lines and functions at most 60.
