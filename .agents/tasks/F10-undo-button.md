# F10: Undo button on the agent's newest edit

Worker: Claude Haiku.

## Goal

F10 in `docs/product-scope.md`: every edit can be undone. The action `edit.undo` exists
(`crates/app-core/src/actions/undo_action.rs`, args `path` and `after_digest`, newest step only). Give
the user an "Undo" button on the finished tool-call row of the newest undoable edit in the agent panel.
It calls the action as the user with that edit's path and after-digest, shows the result or the refusal
in words, and goes away once used or once a newer edit exists. Read `docs/ui-rules.md`,
`docs/ui-tokens.md`. `crates/ui/src/components/agent_model.rs` is at 500 lines: split it first.

## Files you may edit

`crates/ui/src/components/`: `agent_model.rs`, `tool_call_row.rs`, `agent_panel.rs`, `agent_panel/`,
`agent_panel_items.rs`, `agent_panel_rows.rs`, `agent_conversation_model.rs`, `message_rows.rs`,
`mod.rs`, new files beside them; `crates/ui/tests/`; `crates/app-desktop/src/agent_*.rs`.

## Done when

Tests cover: the button shows only on the newest edit, clicking it restores the file, and a refusal is
shown.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
