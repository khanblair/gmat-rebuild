# Task redesign-b1-fix: join the panel to Settings, and two gaps

Your panel, Settings and the plots are now merged in the main folder
(`feat/redesign-interface`). Work there. You may edit the agent panel files, `agent_*` and
`mcp_wiring*` in `app-desktop/src`, the approval and diff components in `ui/src/components`, and
their tests.

1. In `agent_wiring/stop.rs`, `agent_new_chat`: after `self.agent.clear()` add
   `self.apply_new_chat_defaults(cx);`.
2. In `agent_wiring/permissions.rs`, `agent_set_mode`, the branch with no open session: add
   `self.remember_mode_without_mission(mode, cx);`.
3. Check that "new chat" defaults and the thinking rows setting work from Settings to the panel, and
   that "Delete this workspace's sessions and runs" clears the new panel's rows.
4. "New chat" drops the "Allow edits for this session" allowances of the agent, so a chat that looks
   new never edits or runs without a card. The mode stays. Test it.
5. The edit card's diff opens at line 1, so the changed line can be out of view when the user
   presses Allow. Show the changed lines with a few lines of context, as the prototype's card does,
   and keep the whole diff reachable. An approval must never show less than the full change. Test a
   change far down a long file, and two changes far apart.
6. An MCP run that needs no card does not wait for an Apply. Make it wait, as the agent's run does.

## Done when

Each item is done with a test where behaviour changes, format and clippy with `-D warnings` pass with
and without the `driver` feature, and `cargo test -p ui -p app-desktop` passes. Run every cargo
command through the shared lock. Screenshot items 4 and 5 from your scratch folder with its
`app.sh` pointed at the main folder's binary. Do not commit; do not edit `docs/`.
