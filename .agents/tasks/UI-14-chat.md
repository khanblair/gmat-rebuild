# UI-14: the agent conversation

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Agent panel", "Exact values"), `docs/ui-rules.md`,
`docs/security.md` (approvals) and `docs/code-standards.md`. `Periapsis.html` at
the repository root is a mock to borrow ideas from, not to copy.

## What to build (conversation only)

- Your message: a right-aligned bubble, muted background, corner 14, at most 85%
  of the panel. Agent answer: plain text, no box, no label. Accessibility labels
  keep "You" and "Agent".
- Tool calls: one line each (icon, name and target, result), grouped in one
  bordered list, expandable to what they show today. Thinking: one folded line.
- Approval card: category line, title, who asked, what happens, the diff, then
  Allow (filled), Refuse, "Allow edits for this session"; an external action uses
  the warning color and "Allow once". It shows everything it shows today.
- Question card: the choices stacked, then free text. Plan card: numbered steps,
  "Approve plan", "Keep planning".
- End of turn: one line with icon, word and cause.
- No state bar. While running, a spinner line "Working" ends the conversation.
- New rows follow the newest text unless the user scrolled up; "Jump to latest"
  stays.

The header and the chat box are the next task: leave them as they are.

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

If another file must change (for example `shell.rs`, which another worker owns),
say so in your report instead.

## Tests

The bubble is at most 85% wide at 320 and 560 px panel widths, long text wraps
inside the panel, the labels "You" and "Agent" are there, and the approval card
shows everything it showed before.

## Rules: several workers are writing at once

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
