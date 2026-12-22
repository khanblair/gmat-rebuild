# P1-04 engine log lines in Messages, and a real-engine output test

## Goal

1. The Messages panel shows the engine log lines of a run, together with what it shows for that run today.
2. A real-engine test proves that the output tree and report viewer work with files the engine wrote.

## What exists

- `ActionSession::run_messages(run_id, after_seq)` in `crates/app-core` returns the kept log lines after a sequence number, and how many older lines were dropped. See `crates/app-core/src/run_log.rs`.
- The window polls a live run in `crates/app-desktop/src/run_controller_poll.rs` and fills the list with `refresh_messages`.
- The output tree wiring is in `output_wiring.rs` and `output_load.rs`.
- Real-engine tests are in `crates/app-desktop/src/run_real_engine_tests.rs`, marked ignored.

## You may edit

- `crates/app-desktop/src/**`
- `crates/ui/src/components/message*.rs`

## Read first

`docs/code-standards.md`, `docs/ui-rules.md`, `docs/ui-registry.md`.

## Done when

- Log lines of a live run appear while it runs, and all of them are there after it ends, including lines sent just before the end.
- Each poll asks only for lines after the last sequence number seen. No line shows twice.
- The read happens off the interface thread. A result for an old mission or run is dropped.
- When older lines were dropped, the panel says how many.
- The panel stays bounded in memory, and a run with 2000 lines does not rebuild work per frame beyond the visible rows.
- Errors and warnings the panel already showed still show.
- Window tests with a fake launcher cover: lines appear, no duplicates across polls, the dropped notice, and a late result after a mission switch.
- A new ignored real-engine test opens a mission that writes a report, runs it, then checks that the output tree lists the report, that opening it shows its column headers and at least one row, and that Messages holds engine log lines. Use a fixture that is already in `tests/fixtures`, or write the script into the test's temp folder.

## Rules

- Follow the Workers section of `AGENTS.md`. Keep every file at 500 lines or fewer. `shell.rs` is at 500 already.
- No edits to any `Cargo.toml`, `Cargo.lock`, `docs/` or `.github/`. Do not edit other crates.
- Shell: only `cargo`, `ls`, `cat`, `grep`, `rg`, one command per call, no pipes, no chaining, no redirects or heredocs. Write files only with the Write and Edit tools.
- Never read a terminal or the screen. Never open `.env`. Do not weaken or delete tests.
- Another worker is changing `engine-host` and `engine-client`. If a build fails there, wait and try again, then report it.
- Do not run the ignored real-engine tests. The lead runs them.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`.
