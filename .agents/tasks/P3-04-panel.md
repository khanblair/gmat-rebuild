# P3-04 (panel): the help panel (F13)

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `docs/ui-rules.md`, `docs/ui-tokens.md` and `docs/ui-registry.md`, and F13 in `docs/product-scope.md`.

## Goal

"Every panel opens its help page." A help view in the app shows a GMAT help page as text and searches the help. A second worker writes the `app-core` side at the same time: use exactly the API in `.agents/tasks/P3-04-core.md` (read it; do not edit `app-core`).

## Do

1. `crates/ui`: a `HelpPanel` view (title, back button, search field, result list, page blocks: heading, paragraph, code in the mono font, list item), with empty, not installed and unknown page states. Long pages scroll. Reuse existing components, theme tokens and text helpers (`safe_text`). Every control works by keyboard and shows focus. No colour or size outside the tokens.
2. `crates/app-desktop`: open it from a toolbar help button, from a keyboard shortcut (F1) and from a help button on the resource panel and the command panel that opens the page of the selected type or command (`help_page_for`). Other panels open the page that fits best. Read pages and search off the interface thread, and drop a late answer when the user has moved on.
3. Window tests in a new file, following the existing window tests, with a small help folder made by the test.

## Files you may edit

`crates/ui/src/components/help_panel.rs` (new), `crates/ui/src/components/help_model.rs` (new), `crates/ui/src/components/mod.rs`, `crates/ui/src/components/panel_header.rs`, `crates/ui/src/components/resource_panel.rs`, `crates/ui/src/components/command_panel.rs`, `crates/ui/src/lib.rs`, `crates/app-desktop/src/help_wiring.rs` (new), `crates/app-desktop/src/help_window_tests.rs` (new), `crates/app-desktop/src/main.rs`, `crates/app-desktop/src/actions.rs`, `crates/app-desktop/src/shell.rs`, `crates/app-desktop/src/shell_body.rs`, `crates/app-desktop/src/panels/**`, `crates/app-desktop/src/resource_events.rs`, `crates/app-desktop/src/mission_events.rs`.

## Limits and commands

500 lines per file (`shell.rs` is 420: put new code in `help_wiring.rs`), 60 lines per function, at most 5 arguments. No new dependency. Allowed: `ls`, `cat`, `grep`, `rg`, `wc`. Do not run cargo or any script: a long run is using the machine and the lead builds afterwards, so copy GPUI usage from existing code and re-read yours carefully. Never open `.env`, start no subagents, leave git alone.

## Done when

The toolbar, F1, a resource panel and a command panel each open a help page; search lists hits and opens one; without an engine the panel says help is not installed. Report anything you could not wire.
