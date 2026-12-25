# Task redesign-b2-fix: defects from the Settings review

Fix round for the Settings work, from your own read-only review. It is now merged into the branch in
the main folder. Fix there. Reproduce findings 1, 2 and 5 with a test before fixing.

1. A plugin switch (and a GMAT folder choice) leaves MCP and a live agent turn on the old session.
   After a rebuild every holder must use the new session, with the same permission mode, rules and
   session allowances as before. Block the switches while a run is live or reserved or an agent turn
   or approval is open, and say why on the page. Say in your report whether the undo history can be
   kept across the rebuild; do not build a large change for it.
2. A broken or wrongly typed settings file silently restores defaults. Keep the broken file aside
   instead of overwriting it, write the file with a temporary file and rename, tell the user on the
   Settings page, and choose the cautious value for what cannot be read: no update check, "Ask" for
   new chats. A file that is simply missing still gives the normal defaults.
3. "Mode for new chats" is not applied when the mission changes. Apply it wherever the chat is
   cleared, if that can be done outside the agent panel files; otherwise give the lead the line.
4. A run record does not name the plugins that were off. Record them, show them on the run record
   only when there are any, and keep old records readable.
5. Delete all: write an audit line before deleting and one after; log a refusal; on a partial
   failure say how many runs were removed and still refresh the views; an audit write that fails
   after the delete must not report the delete as failed.
6. Delete while an MCP approval card waits must not drop the card from view. Do it outside the agent
   panel files if possible; otherwise give the lead the lines.
7. The delete's completion must not clear another mission's chat and views.
8. With no mission open, turning Bypass off is not saved. With the Python plugin off, the approval
   card loses the "Python is not set up" finding. The delete question and button must say that only
   this workspace's runs are removed.

## Not yours

Another worker is still building the agent panel in its own worktree. Do not edit `agent_chat*`,
`agent_wiring*`, `panels/agent_panel.rs` or composer files; report the lines needed there.

## Done when

Each item is fixed or your report says why not, and format, clippy with `-D warnings` and tests pass
for the crates you changed. Run every cargo command through the shared lock. Do not commit.
