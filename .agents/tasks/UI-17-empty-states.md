# UI-17: empty states that offer the next step, and small windows

## Goal

An empty view names the next step and offers it with one button. In a narrow window (960 to
1099 px) every hidden panel has a visible way back.

Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`. Plan task 17 in
`docs/superpowers/plans/2026-12-23-ui-redesign.md`. Today's placeholder is
`crates/ui/src/components/panel_placeholder.rs`; find its callers with `rg panel_placeholder`.

## Do

- `panel_placeholder` can take one optional action (label and callback). Keep its callers that
  have no sensible next step as they are.
- Add the button only where the app can really do the step from that view, using an action that
  exists today (for example: open a mission, create a new mission, run the mission, add to the
  plot). Read `crates/app-desktop/src/actions.rs`. No dead buttons. In your report, list every
  empty view, the step it offers, or why it offers none.
- The words say what to do next in plain English, short.
- 960 to 1099 px: check `shell_body.rs` and `view_arrange.rs`; any panel that is hidden or laid
  over at this width has a visible button or menu item that brings it back. Say what you found
  before you changed it.

## Files you may edit

- `crates/ui/src/components/panel_placeholder.rs`, `mission_tree.rs`,
  `command_summary_view.rs`, `report_viewer.rs`, `report_table.rs`, `output_rows.rs`
- `crates/viz/src/view.rs`
- `crates/app-desktop/src/shell_body.rs`, `view_arrange.rs`, `panels/work_area.rs`,
  `panels/toolbar.rs`, `plots/mod.rs`
- Existing test files of the files above. Do not add `mod` lines to `main.rs`.

Another worker is editing the agent panel files (`agent_panel*`, `composer.rs`,
`model_menu.rs`, `agent_markdown.rs`, `mode_menu.rs`, `thinking_menu.rs`,
`components/mod.rs`, `shell_agent_panel.rs`): do not touch them. If another file must change,
say so in your report instead.

## Tests (write first, as code; the lead runs them)

Each empty state button runs its action in a 960x640 window. At 960 px each hidden panel can
be brought back.

## Rules

- Run no `cargo` command, no `rustfmt` and no build. The lead compiles and tests afterwards.
- The only shell commands you may run are `rg` and `ls`, one at a time, no pipes, no `cd`. Do
  not run `sed`, `cat`, `cp`, `mkdir`, `rm`, `find`, `head` or `tail`: earlier workers did and
  broke their brief. Read files with the Read tool; change them with Edit or Write.
- Do not call the advisor tool. Do not kill any process. Never open `.env`.
- Limits: at most 5 function arguments, 60 lines per function, 500 lines per source file.
- Check every outside API against its source before you call it; you cannot compile.
- Plain, simple English in code and comments. No em-dashes, no emoji.

## Report

Files changed (one line each), the table of empty views, what is not verified, questions.
