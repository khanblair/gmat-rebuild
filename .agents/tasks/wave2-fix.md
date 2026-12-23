# wave2-fix: build the ask tool and the new plot kinds

Worker: Haiku. You have the build slot: you are the only one building or testing.

Two write-only deliveries (`.agents/tasks/P1-14.md`, `.agents/tasks/P2-02c.md`) have never been compiled. The first lint log is `.agents/logs/wave2.clippy.log`.

## Do

1. Fix every compile error and clippy warning in the workspace. Fix the cause: do not remove or weaken a test, do not add `allow` attributes.
2. Get the tests of the changed crates to pass. A failing test may be a real bug: fix the code, not the expectation, unless the test is wrong, and say which in your report.
3. Review finding on the ask tool: the model writes the question and the labels, so options such as "Allow" and "Deny" can pass for a permission request. Give the question card a fixed caption that the model cannot change, for example "Question from the agent. Answering does not allow any action.", shown open and answered. Test it.
4. Ground track and data display labels and values come from a mission file. Confirm that control and text direction characters are made visible or removed before they are drawn, as other engine text is (`safe_text`, `escape_visible_text`). If they are not, fix it and test it.
5. Add ignored live tests in `crates/app-core/tests/live_run.rs`, following the ones there, that run `tests/fixtures/plot-ground-track.script` and `tests/fixtures/plot-data-display.script` and assert that points of the new kind reach the run. Then run them (command below).

## Files you may edit

`crates/**` except `Cargo.toml` files. `tests/fixtures/plot-*.script`. Not `engine-host/`: if the fault is there, report it with the line.

## Allowed commands, one at a time, always with `-j 4`

- `cargo fmt --all`
- `cargo clippy -j 4 --keep-going --workspace --all-targets --offline -- -D warnings`
- `cargo test -j 4 -p engine-protocol -p engine-client -p app-core -p agent -p mcp -p ui -p viz -p app-desktop --offline --no-fail-fast -- --test-threads=4`
- `GMAT_HOST=$PWD/build/engine-host/engine-host GMAT_ENGINE=$PWD/build/engine/gmat GMAT_MISSION=$PWD/tests/fixtures/simple.script cargo test -j 4 -p app-core --offline --test live_run -- --ignored --test-threads=1`
- `sh scripts/check-file-length`
- `sh scripts/lint-text`

The host in `build/engine-host/` already sends the new kinds. Do not rebuild it.

## Done when

- All the commands above pass.
- Files are at most 500 lines and functions at most 60.
