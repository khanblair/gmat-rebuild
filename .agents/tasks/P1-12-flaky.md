# Task: flaky command line tests

`crates/app-cli/tests/live_cli.rs` names temporary workspaces by the system time in nanoseconds. macOS gives microsecond steps, so two tests can share one folder and both fail on `records.len() == 1`.

## Files you may edit

`crates/app-cli/tests/**`. No new dependencies.

## Done when

Each test gets its own folder whatever the clock does (for example the process id plus a counter). No assertion changes. Check for the same pattern in the other test files of this crate.

## Checks

`cargo fmt -p app-cli -- --check`, `cargo clippy -p app-cli --all-targets --offline -- -D warnings`, `cargo test -p app-cli --offline`. Allowed shell commands, one per call: `cargo`, `ls`, `cat`, `grep`, `rg`, and no others. Never open `.env`.
