# Wave 6: build and fix the help panel, help search and view tools

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

## Goal

Three workers wrote code without building it (briefs `.agents/tasks/P3-04-core.md`, `P3-04-panel.md`, `P2-05-agent.md`). Make it compile, pass its tests, pass clippy and format, and check that it really does what the briefs say. You are the only one building on this machine: run one cargo command at a time.

## Also check

- Tests elsewhere that list the action or tool names must include `help_search` (agent, mcp, app-cli, app-core).
- `crates/app-core/src/help_topics.rs` was written by hand. With the real folder `build/engine/gmat/docs/help/html` (read only, `ls`), find GMAT resource types (the engine catalog lists 59, see `crates/app-desktop/src/resource_catalog.rs` and tests) and command names that have a page but map to `index`, and add them.
- `help_html.rs` turns a real page into readable text: add a test that reads two or three real pages when the folder exists and returns early when it does not.
- The help page in the app: the search field takes focus when the panel opens, Escape closes it, and a late answer after Close does not reopen it.
- A `ViewDesk` that nobody listens to must not make a turn hang in the application: the desktop app does not answer view requests yet, so it must not call `with_views` until it can.

## Files you may edit

Every file changed by those three briefs, plus tests in `crates/agent/tests`, `crates/mcp`, `crates/app-cli`, `crates/app-core/tests` that list tool names, and `crates/app-desktop/src/*_tests.rs`.

## Limits and commands

500 lines per source file, 60 lines per function, at most 5 arguments. No new dependency, no weakened test. Use the Edit and Write tools for edits, never a script. Allowed commands: `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt`, `ls`, `cat`, `grep`, `rg`, `wc`, `sh scripts/check-file-length`, `sh scripts/lint-text`. Never `pgrep -fl`. Run `cargo test -p` for app-core, agent, ui, app-desktop, mcp and app-cli, and `cargo clippy --workspace --all-targets -- -D warnings`. Never open `.env`, leave `third_party` and `build/engine` unchanged, start no subagents, leave git alone.

## Done when

The tests, clippy and `cargo fmt --all -- --check` pass. The report says which "done when" lines of the three briefs are met.
