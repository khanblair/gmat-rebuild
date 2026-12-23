# UI-03: menu bar, new actions, context help

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`.

## Goal

The app has a macOS menu bar that reaches every toolbar action. Cmd+N, Cmd+S and Cmd+comma work. F1 opens the help page of the part that has focus. No button is removed in this task.

Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Toolbar and menu bar" and "Settings and help".

## Files you may edit

- New `crates/app-desktop/src/app_menu.rs` and `crates/app-desktop/src/shell_actions.rs`
- `crates/app-desktop/src/actions.rs`, `main.rs`, `shell.rs`, `help_wiring.rs`, `view_actions.rs`, and the crate root that declares modules
- Tests: `crates/app-desktop/src/help_window_tests.rs`, new `app_menu_tests.rs`

`shell.rs` has 498 lines and the limit is 500: move its `on_action` chain into `shell_actions.rs` first.

## Do

1. Add actions `NewMission`, `SaveScript`, `OpenSettings`, `PauseRun` and any the Window menu needs. Keys: cmd-n, cmd-s, cmd-comma. Each calls the same method its toolbar button calls today (`SaveScript` calls `save_from_toolbar`). One press saves once, although the script editor also handles cmd-s.
2. `NewMission` and `OpenSettings` do nothing while another dialog is open.
3. In `app_menu.rs`, `pub fn menus(recent: &[String]) -> Vec<Menu>`, set with `cx.set_menus(..)` at start and again when the recent list changes:
   - app menu: Settings, Quit
   - File: New Mission, Open, Open Recent (submenu), Save
   - Edit: Undo, Redo, Cut, Copy, Paste, Select All, using the actions in `gpui_kit::component::input` with `MenuItem::os_action`, so text fields keep their keys
   - View: show or hide left panel, agent panel, messages; next and previous tab
   - Mission: Run, Pause, Stop
   - Agent: show or hide agent panel, provider settings
   - Window: minimize, zoom
   - Help: help (F1)
4. F1 opens the page of the focused part: script editor "ScriptEditor", plot "XYPlot", report "Output", resource tree "ResourceTree", mission tree "MissionTree", output list "Output", a resource form or command form its type name, anything else "index". `fn focused_help_page(&self, window, cx) -> Option<String>`. Opening help keeps focus where it was, and stays refused while an approval or question waits.

## Tests to write first

- Every `MenuItem` that names an app action has a handler that does what the toolbar button does: at least New, Open, Save, Run, Stop, Settings.
- F1 with focus in the resource tree, mission tree, output list and script editor opens the pages above.
- cmd-s with focus in the left panel saves the open script; the existing cmd-s tests pass unchanged.
- cmd-n with Settings open does nothing.

## Done when

- The menu bar is set and every toolbar action is in it.
- F1 is context sensitive.
- No button, id or label is removed.
- The checks pass.

## Commands you may run

`ls`, `cat`, `grep`, `rg`, and these checks, one at a time (never two at once):

```bash
cargo fmt -p app-desktop -- --check
cargo clippy --offline -p app-desktop --all-targets -- -D warnings
cargo test --offline -p app-desktop
sh scripts/check-file-length
```

No pipes, no `cd`, no `sed`, `find` or `head`. Do not open `.env`. Leave git, `third_party/` and `build/engine/` alone.
