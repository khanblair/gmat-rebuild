# Interface redesign: implementation plan

> **For agentic workers:** each task is built from its brief in `.agents/tasks/`. Follow the Workers section of `AGENTS.md`. The lead reviews and commits. Steps use checkboxes.

**Goal:** turn the interface into the native Mac tool the design describes, one working task at a time.

**Architecture:** the views stay in `crates/ui`, the window wiring stays in `crates/app-desktop`. No engine, protocol or agent permission changes. A new way to reach an action is added before the old one is removed.

**Tech stack:** Rust 2024, `gpui-kit` 1.1.0 (`gpui_kit::component`), gpui headless window tests.

**Spec:** `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`

## Global constraints

- No new crate. `Cargo.toml` and `Cargo.lock` do not change.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. A file near the limit gets a new module first: `shell.rs`, `agent_wiring.rs`, `agent_chat.rs`, `provider_settings.rs`, `agent_panel.rs`, `agent_panel_rows.rs`, `resource_panel.rs`, `script_pane.rs`.
- An element keeps its id when its label becomes an icon.
- Text from the engine, files and the model stays escaped for control and direction characters.
- No test is deleted or loosened because a control moved. It moves with the control.
- Every layout task has a bounds assertion (`window.find(id).bounds()`) that fails before the change.
- Corners 6, 10 and 14. Toolbar 44, panel header 36, tabs 32, controls 28, rows 24, status 24.
- One build or test at a time.

## Review focus

1. A mission or file name with direction characters stays escaped in the toolbar, tabs and sidebar (tasks 5, 9).
2. Closing a script tab with unsaved edits asks first (task 9).
3. A long unbroken token in chat stays inside a 320 px panel (task 2).
4. Delete or Return typed in the search or rename field never deletes or renames a resource (task 6).
5. A menu action or shortcut while a dialog or approval is open behaves like its button does today (task 3).

## Tasks

Order matters. Each task leaves the app working.

### 1. Fonts and design values

- [ ] Brief `.agents/tasks/UI-01-fonts-and-values.md`
- [ ] Gate: fmt, clippy, tests of `ui`, `viz` and `app-desktop`, `scripts/test-notices`; a test that the text system lists "IBM Plex Sans" and "IBM Plex Mono"

### 2. Line breaks, chat wrap, editor height

**Produces:** `ui::components::safe_text::{escape_layout_text(&str) -> EscapedText, layout_rows(&str, usize) -> Vec<String>}`

- [ ] Brief `.agents/tasks/UI-02-text-and-editor.md`
- [ ] Gate: fmt, clippy, tests of `ui` and `app-desktop`

### 3. Menu bar, new actions, context help

**Files:** new `app-desktop/src/app_menu.rs` and `shell_actions.rs`; `actions.rs`, `main.rs`, `shell.rs`, `help_wiring.rs`, `view_actions.rs`
**Produces:** actions `NewMission`, `SaveScript`, `OpenSettings` on cmd-n, cmd-s, cmd-comma; `PauseRun`; `fn focused_help_page(&self, window, cx) -> Option<String>`

- [ ] Menus app, File, Edit, View, Mission, Agent, Window, Help; every toolbar action has an item; Edit uses the toolkit's input actions
- [ ] F1 opens the focused part's page: Script "ScriptEditor", Plot "XYPlot", Report "Output", resource tree "ResourceTree", mission tree "MissionTree", output "Output", resource or command form its type, else "index"
- [ ] Tests: each menu action reaches the same handler as its button; F1 per part; cmd-s with focus in the sidebar saves the open script

### 4. Remove the "Open help" buttons

**Files:** `panels/{help_button,work_area,messages_panel,left_panel,toolbar}.rs`, `mission_book.rs`, `shell_agent_panel.rs`, `resource_events.rs`, `mission_events.rs`, `ui/src/components/{agent_panel,agent_panel_rows,resource_panel,command_panel}.rs`

- [ ] `help_window_tests.rs` moves to F1 and the Help menu, with the same expected pages
- [ ] Test: no element labelled "Open help" in the main window

### 5. Toolbar and status bar

**Files:** `panels/{toolbar,status_bar}.rs`, `ui/src/components/run_toolbar.rs`, `mcp_wiring.rs`

The MCP start failure says its real cause. Today it blames another copy of the app even when the socket path is too long.

- [ ] Icon buttons New, Open (recent in its menu), Save; Run filled with its word; Pause, Stop icons; name centered; run result at the right; panel toggles last
- [ ] Status: sync state, real notices, "GMAT R2026a", processor type; "Mode: Bypass" in warning color only; no "Model:" and no tier word
- [ ] Tests: ids `tb-run`, `tb-stop` kept; toolbar height 44; name stays escaped

### 6. Sidebar actions without buttons

**Files:** `ui/src/components/{resource_tree,resource_tree_actions,resource_tree_keys,mission_tree,mission_tree_controls,output_tree}.rs`, `app_menu.rs`

- [ ] Row context menus and Edit menu items for add, clone, rename, delete, append, insert, summary; Return renames and Delete deletes, scoped to tree focus
- [ ] Tests: each menu item does what its button does; keys do nothing while the search or rename field has focus

### 7. One sidebar outline

**Files:** `panels/{left_panel,workspace_files_panel}.rs`, `resource_book.rs`, `mission_book.rs`, the tree view files of task 6

- [ ] One scroll with sections Resources, Mission sequence, Output, Files (Files folded); one search; "+" on headers; add as a menu grouped by type; 24 px rows with type or local time at the right; button rows removed
- [ ] Tests: mission rows have height at 960 x 640; search filters every section

### 8. Document tab model

**Files:** new `app-desktop/src/documents.rs` and its tests

- [ ] Tab kinds script, resource form, command summary, plot, report; open, focus, close, reorder by opening; one group, or two from 1600 px (scripts and forms left, results right)
- [ ] Tests: the model alone, no window

### 9. Document tabs on screen

**Files:** `panels/work_area.rs`, `script_tabs.rs`, `resource_events.rs`, `mission_events.rs`, `shell.rs` (split first)

- [ ] One tab row; one click on a resource opens its form; summary opens a tab; unsaved close asks
- [ ] Tests: the click, the close question, escaped names in tabs

### 10. Resource form

**Files:** `ui/src/components/resource_panel/`, `resource_layout.rs`

- [ ] Grouped label and value columns; more than three choices use a pop-up button; Apply and Revert only after a change; "Show script" in a header menu; errors under fields
- [ ] Tests: existing form tests; Apply hidden when unchanged

### 11. Editor without button rows

**Files:** `ui/src/components/{script_editor,script_editor_rows}.rs`, `script_pane.rs` (split first), `app_menu.rs`

- [ ] Every editor command is in the Edit menu, context menu or a shortcut before its button goes; sync state to the status bar; one-line bar only when a choice is needed
- [ ] Tests: editor top is the pane top when nothing is pending

### 12. Messages

**Files:** `ui/src/components/{message_list,message_rows,message_model}.rs`, `panels/messages_panel.rs`

- [ ] Header "Messages", run number, counts, segmented filter; rows with local time and severity icon
- [ ] Tests: filter, counts, a 20 px single-line row

### 13. Settings dialog

**Files:** `panels/settings_overlay.rs`, new `ui/src/components/settings_general.rs` and `settings_permissions.rs`

- [ ] Sections General (field script names: Always, On hover), Providers, Permissions with the saved rules
- [ ] Tests: everything inside the dialog surface; a rule can be removed

### 14. Chat conversation

**Files:** `ui/src/components/{agent_panel,agent_panel_rows,tool_call_row,approval_card,plan_card,question_card,thinking_row}.rs`

- [ ] User bubble right, at most 85%; agent text plain; tool calls one line in a grouped list; end of turn one line; "Working" only while running; no state bar
- [ ] Tests: bubble width, labels "You" and "Agent", approval shows everything it showed

### 15. Chat box and header

**Files:** `agent_panel*.rs`, `mode_menu.rs`, `thinking_menu.rs`, new `ui/src/components/composer.rs` and `model_menu.rs`, `shell_agent_panel.rs`

- [ ] One 14 px box, 1 to 8 lines, mode, model, effort, round Send that becomes Stop; header "Agent" and close; "N allowed" button; "Saved rules" gone; empty states
- [ ] Tests: Return sends, Shift+Return adds a line, `agent-stop` while running, no key shows "Connect a provider"

### 16. Formatted agent text

**Files:** new `ui/src/components/agent_markdown.rs`, `agent_panel_rows.rs`

- [ ] Toolkit `TextView` for agent answers only, escaped first; image resolver fetches nothing; a link click shows the address and asks; `http` and `https` only
- [ ] Tests: markdown image and HTML image not fetched; link asks; user text stays literal

### 17. Empty states and small windows

**Files:** `ui/src/components/panel_placeholder.rs`, `shell_body.rs`, `view_arrange.rs`

- [ ] Empty views name the next step and offer it; at 960 to 1099 px every panel has a visible way back
- [ ] Tests: each empty state's button runs its action at 960 x 640

### 18. Capture pass and docs (lead)

- [ ] App window captures at 960, 1280 and 1600 px, light and dark, of the views in the design's "Done when"
- [ ] `ui-rules.md`, `ui-tokens.md`, `ui-registry.md`, `progress-tracker.md`
