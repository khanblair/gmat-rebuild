# UI-04: remove the "Open help" buttons

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`.

## Goal

No "Open help" button is left in the app. F1 and the Help menu open the page that the removed button of the focused part opened.

Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Settings and help".

## Files you may edit

- `crates/app-desktop/src/panels/`: `help_button.rs` (delete), `mod.rs`, `work_area.rs`, `messages_panel.rs`, `left_panel.rs`, `toolbar.rs`
- `crates/app-desktop/src/`: `mission_book.rs`, `resource_book.rs`, `shell.rs`, `shell_actions.rs`, `shell_agent_panel.rs`, `resource_events.rs`, `mission_events.rs`, `help_wiring.rs`, `main.rs`
- `crates/ui/src/components/`: `agent_panel.rs`, `agent_panel_rows.rs`, `resource_panel.rs`, `command_panel.rs`, `mod.rs`
- Tests: `crates/app-desktop/src/help_window_tests.rs`, `app_menu_tests.rs`, `app_menu_focus_tests.rs`, and files under `crates/ui/tests/`

## Do

1. Remove the buttons: toolbar, Resources, Mission and Output headers, work area tab row, both headers of the wide split, Messages, agent panel, resource form and command panel. Remove what only served them (events, handlers, callbacks, the `help_button` module).
2. `focused_help_page` in `shell_actions.rs` must give, with focus anywhere in a part, the page that part's button opened:
   - Resources section, including its search field and filters: "ResourceTree"
   - Mission section, including its search field and filters: "MissionTree"
   - Output section: "Output"
   - the Plot pane of the wide split, also when another tab is the main one: "XYPlot"
   - resource form: the page of the form's type (`help_page_for`)
   - command panel, script editor, report: as today
   - agent panel, Messages, anything else: the index
3. If a part needs a focus handle on its root to be recognized, do not make it a Tab stop (no `.tab_stop(true)`): a root draws no focus ring.
4. F1 moves the keyboard to the help search, as it does today. Keep it that way.

## Tests

- In `help_window_tests.rs`, every test that clicked a removed button now reaches help with F1 (focus in that part) or the Help menu action, and expects the same page or view. Delete no test.
- New: F1 from the Resources search field opens "ResourceTree"; from the Mission search field "MissionTree"; from the Plot pane of the wide split "XYPlot"; from the resource form the type's page.
- New: none of the removed element ids is found in the main window.
- Write the new F1 tests first and say for each whether you saw it fail.

## Done when

- No button labelled "Open help" is drawn anywhere.
- F1 and the Help menu reach every page the buttons reached.
- No file is over 500 lines, and the checks pass.

## Commands you may run

`ls`, `cat`, `grep`, `rg`, and these, one at a time (never two at once):

```bash
cargo fmt -p ui -p app-desktop
cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings
cargo test --offline -p ui
cargo test --offline -p app-desktop
sh scripts/check-file-length
```

No pipes, no `cd`, no chaining, no `sed`, `find` or `head`. Do not open `.env`. Leave git, `third_party/` and `build/engine/` alone. Do not call the advisor tool: it runs on a model this project does not use. When stuck, put the question in your report.
