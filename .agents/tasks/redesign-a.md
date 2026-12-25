# Task redesign-a: work area of the window, to the prototype

## Goal

Make every part of the main window below, except the agent panel, Settings and the plot views,
look and behave like the prototype. The prototype is the design target. Compare section by
section with screenshots, and repeat until each section matches.

## Where things are

`SCRATCH` = the scratchpad folder the lead names in the dispatch message.

- Prototype source (decoded): `SCRATCH/proto/template.html`. Styles lines 12-43, markup lines
  44-504, logic lines 505-1496. Read all the parts that cover your sections. Every size, color,
  font, label and behavior comes from there.
- Prototype screenshots (1440x857 at 2x, dark unless named light): `SCRATCH/shots/proto/`.
  `01-open`, `02`..`29` are your states (form, dropdown, orbit empty, running, paused,
  succeeded, record, report, command summary, search, no tabs, dirty, unsaved dialog, load
  error, not converged), `6x` are light, compact and no-outline.
- The app before this task: `SCRATCH/shots/app/02-shell.png`.

## Already done by the lead (use it, extend it where needed)

- Theme colors: `assets/themes/app.json` and `AppExtraColors` (`ground`, `ok_bg`, `warn_bg`,
  `err_bg`, `space`). Sizes: `crates/ui/src/tokens.rs`.
- `crates/ui/src/icons.rs`: the prototype's own icons as `ui::icons::Glyph`. Use these, not
  Lucide, wherever the prototype shows an icon.
- `crates/ui/src/kit.rs`: `panel`, `ground`, `cap`, `dot`, `btn`, `text_button`, `icon_button`,
  `segmented`, `display_prefs`, `row_height`. Reuse them. Add shared pieces here when two
  places need the same thing.
- `crates/app-desktop/src/shell_body.rs`: ground, 8 px gaps, rounded bordered panels around the
  left panel, work area, messages and agent. So your panels draw no outer border or background
  of their own. `MainWindow::messages_collapsed` shows the Messages panel as its header only.

## Sections (check each against the markup and the screenshots)

1. Header: 48 px on the ground color, no bottom border, room for the macOS traffic lights.
   Outline toggle; file name (13 px semibold, dirty dot) over folder name and "Periapsis"
   (11 px muted); centered status (ready text, or running command with progress and elapsed
   time, or paused, or outcome with "Open record"); Run (filled, play icon), Pause/Resume and
   Stop (bordered icon buttons), divider, Settings button with icon and label, agent toggle.
   Show a progress bar or percent only from real run data.
2. Outline: search field with icon and placeholder; uppercase section captions with counts
   (Resources, Mission sequence, Runs); only groups that have items; a type icon per group and
   command; 26 px rows (`row_height`); type name at the right; selected, running and failed
   row styles; search highlight and "No match" text; mission commands show their GMAT labels
   (for example "Propagate to periapsis"); theme control (System, Light, Dark) pinned at the
   bottom, wired to `MainWindow::set_theme_choice`.
3. Document tabs: 40 px strip, 30 px tabs with icon, title, dirty dot and close, accent line on
   the active tab; the empty state; the loading state.
4. Script tab: the bar (sync dot and text, line count, load error link with line, Save); gutter
   with its border; GMAT syntax colors as the prototype's `tok` function does (line 876, `KW`
   line 559, styles lines 12-43). The app has no highlighting now. The editor supports
   application text decorations: `EditorState::create_decorations_collection` with
   `TextDecoration::new(range, HighlightStyle)` (see gpui-base `input/editor/decorations.rs`).
   Also the tinted error line. Font size and line numbers come from `ui::kit::display_prefs`.
5. Resource form: title and "<Type>, created on line N", "Not applied", Show script, Revert,
   Apply; section captions; label column, 28 px inputs, units, dropdowns with a check mark in
   the list, error text under a field.
6. Command summary, report view, run record (succeeded, not converged, load error): headings,
   large figures, goal table, record rows, table card style.
7. Messages panel: header with "Messages", All / Errors / Warnings segmented filter with counts
   (the filter works), collapse chevron (`messages_collapsed`); solver strip with the sparkline
   of goal misses when the run has solver data; run group header with outcome; rows with time,
   level icon, text and "Line N" link; empty text.
8. Footer: 28 px on the ground color: sync dot and text, "Mode: ...", "Model: ...", run count,
   "GMAT R2026a, arm64, sandboxed". Keep the app's notices visible here.
9. Dialogs you find in your sections (unsaved changes before a run), and the compact window
   (below 1100 px) and light theme for all of the above.

## Rules

- No action loses its last way to be reached. The app has things the prototype lacks (New,
  Open, Recent, Save, Messages toggle, section add buttons, filter, workspace Files section,
  command panel under the outline, help, find and replace). Keep each one, placed so the
  section still looks like the prototype, and say in your report where each went.
- No mock data and no control that does nothing. When the prototype shows data the app cannot
  get, leave that part out and report it with the file that would have to provide it.
- An approval or confirmation never shows less than it does today.
- Tests move with the controls. Do not delete or weaken a test.
- A Rust source file stays at 500 lines or fewer, a function at 60 or fewer. Put new code in
  new modules.
- Accessible names on icon buttons, and keyboard use keeps working.
- Code, comments and docs in simple English, no em-dashes or emoji.

## Files you may edit

- `crates/app-desktop/src/`: `panels/` except `agent_panel.rs`, `settings_*.rs`,
  `help_overlay.rs`; `progress/`; `script_pane*`; `shell*.rs`; `script_wiring.rs`,
  `output_*.rs`, `resource_*.rs`, `summary_*.rs`, `mission_*.rs`, `documents*.rs`; the test
  files beside these; new modules (and `main.rs` only to declare them).
- `crates/ui/src/`: `components/` except `agent_*`, `composer`, `mode_menu`, `model_menu`,
  `thinking_*`, `approval_*`, `plan_*`, `question_*`, `tool_call_row`, `provider_settings*`,
  `settings_permissions`, `permission_rule_list`, `session_allowance_*`, `help_*`; `kit.rs`,
  `icons.rs`, `tokens.rs`, `lib.rs`.

Not yours: agent panel, Settings, `viz/`, `plots/`, `engine-host/`, `app-core/`, Cargo files,
`docs/`, `third_party/`, `build/engine/`, `.env` (never open it). If another file must change,
say so in your report.

## Screenshots of the app

Build: `cargo build -p app-desktop --features driver -j 4` (from the project root).
Start in the background: `cd SCRATCH && SIZE=1440x857 ./app.sh ws/Hohmann.script`.
Drive it: `python3 SCRATCH/drive.py 'command' ...`, where commands are `screenshot <abs path>`,
`click x y`, `click label:<name>`, `find <selector>`, `key <keys>`, `wait <ms>`,
`appearance light|dark`, `resize w h`, `quit` (read `drive.py`; the driver's command list is in
`~/.cargo/registry/src/*/gpui-kit-1.1.0/src/driver/command.rs`). Screenshots are 2x. The
window stays at most 857 px high. Always send `quit` when done. Save shots as
`SCRATCH/shots/app/a-<state>.png` and read each next to the prototype shot of the same state.
The app runs the real engine, so Run works.

## Checks

One cargo command at a time. Run only: `cargo fmt -p ui -p app-desktop`,
`cargo clippy -p ui -p app-desktop --all-targets -j 4 -- -D warnings`,
`cargo test -p ui -j 4`, and `cargo test -p app-desktop -j 4 -- <names of tests for the files
you changed>`. No release build, no workspace-wide commands, no git commands that change
anything, no commits. No network use.

## Done when

- Each of sections 1 to 9 matches its prototype screenshot, or the report names the difference
  and why.
- The checks pass.
- The report has the list from AGENTS.md (Workers) plus a table: prototype element, app file,
  result (matches, differs and why, left out and why).
