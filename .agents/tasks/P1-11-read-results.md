# P1-11: an MCP client reads run results

Worker: Claude Code subagent (Haiku).

## Goal

P1-11 is done when "an MCP client runs a mission and reads results in `ask` mode". The run half is
tested (`crates/app-desktop/src/mcp_run_window_tests.rs`). No test has the client read the results
of the run afterwards. Add it.

- Through the same path an outside client uses (the window serves the socket, the run is approved
  on the card), call the run-status and results tools after the run ends: the run list, the
  outcome, and the content of a report the run wrote.
- The assertions check real values from the run's files, not only that the call succeeded.
- If a tool cannot return what the run wrote, that is a product bug: fix it only if the fix is in
  a listed file, otherwise report it.

## Files you may edit

- `crates/app-desktop/src/mcp_run_window_tests.rs` (split into a new test file if it would pass
  500 lines)
- `crates/app-desktop/src/run_test_support.rs`
- `crates/app-desktop/src/main.rs` (only a `mod` line for a new test file)

Name in your report any other file that must change.

## Read

`docs/code-standards.md`.

## Done when

- The new test passes and reads a report's content through the client tools.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
cargo test -p app-desktop
cargo clippy -p app-desktop --all-targets -- -D warnings
cargo fmt -p app-desktop
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
