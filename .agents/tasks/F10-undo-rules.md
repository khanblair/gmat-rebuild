# F10: agent undo only of agent edits, and show what it reverts

Worker: Claude Haiku.

## Goal

A review of the new `edit.undo` action (`crates/app-core`) found two gaps. Read `docs/security.md`.

1. `UndoStep` (`undo.rs`) does not record who made the edit, so the agent or an MCP client can undo a
   step the user made. Record the actor on each step. `edit.undo` from the agent or MCP is refused (and
   audited as refused) when the newest step is the user's, in every mode, before any approval is queued,
   and again at approval. The user's own undo is unchanged.
2. The approval for `edit.undo` shows only a note (`action_pending.rs`, `undo_view`). Show the text
   that will be reverted, before and after, as other edit approvals do, with the same size limits.
3. A restore refused because the file changed is audited as `Allow/Failed`; the same case in
   `apply_audited_write` (`action_dispatch.rs`) is `Refuse`. Make undo match it.

## Files you may edit

`crates/app-core/src/` and `crates/app-core/tests/`.

## Done when

Tests cover: agent undo of a user step is refused, agent undo of an agent step works, and the pending
request carries the two texts.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
