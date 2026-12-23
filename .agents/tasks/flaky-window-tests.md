# Flaky window tests

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

## Goal

`provider_settings_tests::escape_closes_settings_before_compact_agent_overlay_and_restores_focus` failed once in a full `cargo test --workspace`: "Detected activity on thread Some(\"provider-settings\") ... Your test is not deterministic" (log in `.agents/logs/full/test.log`). A test whose code starts its own threads needs `cx.executor().allow_parking()` before it does, as other window tests in this crate already do, or the thread must be finished deterministically.

Find every window test in `crates/app-desktop/src` that can start a thread of its own (provider settings, agent sessions, run controller, help, view) and lacks the protection, and fix them all the same way. Do not weaken or skip any assertion.

## Files you may edit

`crates/app-desktop/src/*_tests.rs`, `crates/app-desktop/src/*_support.rs`.

## Limits and commands

500 lines per source file, 60 lines per function. Allowed: `cargo test -p app-desktop`, `cargo clippy -p app-desktop --all-targets -- -D warnings`, `cargo fmt -p app-desktop`, `sh scripts/check-file-length`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command at a time. Edit with the Edit tool only. Never open `.env`, start no subagents, leave git alone.

## Done when

`cargo test -p app-desktop` passes three times in a row, one after another.
