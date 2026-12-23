# F10 and F11: undo an edit, show token use, name the provider in errors

Worker: Claude Haiku.

## Goal

From `docs/product-scope.md`:

1. F10 "every edit appears as a diff and can be undone". `ActionService::undo_last`
   (`crates/app-core/src/actions.rs`) exists and nothing outside app-core calls it. Add an undo action
   (follow how actions are declared in `action_table.rs`; a write, so it takes the same permission class
   as the edits it reverses, see `docs/security.md`), expose it to the agent and MCP the way other
   actions are, and give the user an "Undo" button on the finished tool-call row of an edit in the agent
   panel. Undo never overwrites a file that changed since the edit; say so in the message instead.
2. F11 "see token use": the agent crate already counts tokens for its budget
   (`crates/agent/src/session/runner.rs`). Show the conversation's total in the agent panel, only from
   numbers the provider reported.
3. F11 "a provider error names the provider and the cause": agent turn errors show the bare error text.
   Put the provider's name in them. No key or request body may appear.

## Files you may edit

`crates/app-core/src/`: `actions.rs`, `action_table.rs`, `action_dispatch.rs`, `undo.rs`;
`crates/app-core/tests/`; `crates/mcp/`; `crates/agent/`; `crates/providers/src/lib.rs`;
`crates/ui/src/components/`: `agent_panel.rs`, `agent_panel/`, `agent_panel_items.rs`,
`agent_panel_rows.rs`, `tool_call_row.rs`, `agent_conversation_model.rs`, `agent_model.rs`;
`crates/app-desktop/src/`: `agent_*.rs`, `actions.rs`, `mcp_wiring.rs`; `crates/ui/tests/` for the agent
panel. Read `docs/ui-rules.md` before the button.

## Done when

Tests cover: undo restores the file, undo is refused after an outside change, the token total, and the
provider name in a turn error.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.

Another worker owns `crates/app-desktop/src/main.rs`: if you need a new `mod` line there, put the new module behind a `#[path]` mod in a file you own, or give the line in your report.
