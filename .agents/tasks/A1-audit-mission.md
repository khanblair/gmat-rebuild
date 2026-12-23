# A1: audit P4-02 and P4-03 against their done-when lines (read only)

Read `docs/build-plan.md` (P4), `docs/scope/gmat-parity.md`, `docs/security.md` and the code. Change
nothing and run no build or test.

1. P4-02 "Command panels for all 38 commands. Each sets its fields and saves." List every command in
   the parity list and say for each whether the window can add it, edit every field it has, and save
   it to the script. Name the ones that cannot, with file and line evidence.
2. P4-03 "Script sync states. No text is lost without a prompt in any transition." Walk every path that
   writes or reloads the mission script (editor save and reload, resource panel edits, resource tree
   actions, mission tree and command panel edits, undo, agent and MCP writes, mission switch, quit,
   external change on disk) while the editor holds unsaved text. Report each path that loses or
   overwrites text without a prompt, with a concrete sequence of user actions.

Report only what you can support from the code, ordered by severity.
