# UI-14b: the agent conversation's tool rows and cards

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Agent panel", "Exact values"), `docs/ui-rules.md`,
`docs/security.md` (approvals) and `docs/code-standards.md`. `Periapsis.html` at
the repository root is a mock to borrow ideas from, not to copy.

## Already done by an earlier worker (keep it)

Your-message bubble, plain agent text, the one-line end of turn, the removal of
the state bar and the "Working" line under the scroller (it stays there). Changes
are in `agent_panel_rows.rs`, `agent_panel.rs`, `agent_panel_tests.rs` (app) and
`crates/ui/tests/agent_panel_wrap.rs`. Nothing of it has been compiled.

## What to build

- Tool calls: one line each (icon, name and target, result). Calls that follow
  each other are grouped in one bordered list. A row expands to what it shows
  today.
- Approval card: category line, title, who asked, what happens, the diff, then
  Allow (filled), Refuse (bordered), "Allow edits for this session" (link style).
  An external action uses the warning color and "Allow once". It shows
  everything it shows today and offers no choice it does not offer today.
- Question card: the choices stacked, then free text.
- Plan card: numbered steps, "Approve plan" (filled), "Keep planning".
- Add the missing bounds assertions for the end-of-turn line and the working line.
- Check that new rows follow the newest text unless the user scrolled up, and
  that "Jump to latest" stays.

The header and the chat box are a later task: leave them as they are.

## Files you may edit

- `crates/ui/src/components/`: `agent_panel.rs`, `agent_panel/*.rs`,
  `agent_panel_items.rs`, `agent_panel_question.rs`, `agent_panel_rows.rs`,
  `agent_conversation_model.rs`, `agent_model.rs`, `agent_model_tests.rs`,
  `tool_call_row.rs`, `approval_card.rs`, `approval_parts.rs`, `plan_card.rs`,
  `question_card.rs`, `thinking_row.rs`, `mod.rs`
- `crates/ui/tests/agent_*.rs`, `plan_card.rs`, `question_card.rs`, `thinking_controls.rs`
- `crates/app-desktop/src/panels/agent_panel.rs`, `shell_agent_panel.rs`,
  `agent_panel_tests.rs`, `agent_panel_conv_tests.rs`, `agent_window_tests.rs`,
  `agent_window_support.rs`

If another file must change, say so in your report instead.

## Tests

Grouped tool calls sit in one list and each row is one line high; the approval
card shows everything it showed before; its buttons are inside the card at a
320 px panel width.

## Rules: several workers are writing at once

- The only shell commands are `rg` and `ls`. An earlier worker also used `cat`,
  `sed`, `cp`, `mkdir` and `rm`; that breaks this brief. Read files with the Read
  tool and change them with Edit or Write.

- Edit only the files listed. Other workers are editing other files in this
  folder right now. In `crates/ui/src/components/mod.rs` and the app's `mod`
  declarations, add or change only your own lines, with a small Edit.
- Run no `cargo` command, no `rustfmt` and no build. The lead compiles, formats
  and tests your work afterwards, one build at a time. Allowed shell commands:
  `rg` and `ls`, one at a time, no pipes. Read and edit with your Read, Edit and
  Write tools. Do not kill any process. Do not call the advisor tool.
- You cannot compile, so write with care: check every outside API you call
  against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`,
  `gpui-kit-1.1.0`, `gpui-base-1.1.0`; search them with `rg`) and follow how this
  repository already uses it. Keep imports and types exact.
- Still write the tests first, as code. The lead runs them.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Text from
  the engine, files and the model stays escaped for control and direction
  characters. No test is deleted or loosened because a control moved. An element
  keeps its id when its label becomes an icon. Every layout change has a bounds
  assertion (`window.find(id).bounds()`).

End with the report in `AGENTS.md`, plus the outside APIs you used with the file
and line that shows each signature.
