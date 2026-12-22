# Task P1-09 review: tool call row and approval card

Worker: Codex, read-only review. Change nothing.

Review the permission interface in `crates/ui/src/components/` (`approval_card.rs`, `agent_model.rs`, `diff_view.rs`, `line_diff.rs`, `safe_text.rs`, `tool_call_row.rs`) and its use in `crates/app-desktop/src/panels/agent_panel.rs` and `shell.rs`, against `.agents/tasks/P1-09-ui.md`, `docs/security.md` and `docs/ui-rules.md`. The rule that matters most: what the user approves is what the user sees. Look for any way an allow button stays enabled while part of the request is hidden, clipped, stale or shown misleadingly, and any way a key press or a changed request allows something the user did not choose.

Already found, do not repeat: long diff lines are cut off at the panel edge; a change to only the final newline shows "No line changes"; every line of a CRLF file shows an escape.

Report findings only, most serious first, each with file, line, what triggers it and the impact. Say when you find nothing. Shell commands: `cat`, `rg`, `grep`, `ls`, `sed`, `nl`. Never open `.env`.
