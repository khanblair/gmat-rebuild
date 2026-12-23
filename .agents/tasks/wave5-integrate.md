# Wave 5 integration: compile, wire and test three deliveries

Worker: Codex. You have the build slot: nothing else builds while you run.

## Goal

Three workers wrote code without building it (a later pass made it compile, and the tests of `app-core`, `agent`, `mcp`, `ui` and `app-desktop` pass). Their briefs are `.agents/tasks/P4-02b.md` (mission tree and command panels), `P1-16.md` (session allow list and saved permission rules) and `P1-17.md` (plan mode). Fix the review findings below, add the missing parts, and make all three actually work in the window. Read the three briefs: their "done when" lines are yours.

The uncommitted changes in this folder are those deliveries: `git diff` and `git status` show them.

## Review findings to fix (reviewers traced these; confirm each, fix the cause, add a test)

Mission script (losing the user's text):
1. HIGH: `set_command` (`crates/app-core/src/script_sequence_edit.rs`) has no shared-line guard. With `Propagate Prop1; Propagate Prop2;` on one line, both tree rows carry that line, and `sequence.set` for the second overwrites the first. Refuse `set` when another statement shares the command's lines, as move and remove do, and do not offer the edit in the tree for such a command.
2. Rename (`mission_ops.rs`, `renamed_text`) replaces the first whole-word match, so renaming in `Sat.SMA = Sat.SMA + 1;` changes only the left side. A command's name here is not a resource name: offer rename only where the text has a real command name or label, and refuse otherwise.
3. Move down past an `Else` or `ElseIf` puts the command into that branch without saying so. Refuse a move across a branch marker.

Permissions:
4. `agent_set_mode` (`agent_wiring.rs`) changes the window's mode at once and the core's mode in a background job with no order between two such jobs, so read-only then auto can end with the core in one mode and the window showing the other. With no open session the core is not set at all until a run starts. Make the core mode follow the user's last choice, in order, and test two quick changes.
5. `mcp_socket.rs` pushes the window's mode into the core on every socket start, which also drops allowances, pending requests and a waiting plan. Start the socket without changing the mode when it already matches.
6. Plan approval is not tied to the text shown: a second `propose_plan` can replace the plan before the click. Pass the plan's digest (or call id) to `approve_plan` and refuse a stale one.
7. A rules file with the same action twice keeps the last value without a word. Reject duplicate keys (the whole file, like other broken files).
8. Approving a plan should clear the window's pending approval cards the way a mode change does.

The reviewers ran out of time on `crates/mcp`, `agent/src/session/runner.rs` and `agent/src/action_tools/`: check that no path there reaches the core with a different actor or mode, and say what you found.

## Parts that are still missing

The workers were kept off each other's files, so these were left for you:

1. P1-16: give the session its rules file where the app builds it (`run_controller.rs`, `.with_permission_rules(agent_permissions::default_permission_rules_path())`, skipping the call on error).
2. P1-16: show the session allow list in the chat and connect Remove; refresh it after approvals and mode changes. Then remove the `#![allow(dead_code)]` in `agent_permissions.rs`.
3. P1-16: let the user see and set the saved rules (per action: refuse, ask, allow, or clear), in the settings or beside the mode menu, following `docs/ui-rules.md` and reusing existing components. Only actions that a rule may loosen offer "ask" and "allow". Show the text when the rules file is broken.
4. Anything the P1-17 worker could not do in `shell.rs`.
5. P4-02b: the window tests its brief asks for are not written.
6. P4-02b: a new command is written as the bare text `Type;`, which the engine will reject. Write a template per common type (Propagate, Maneuver, BeginFiniteBurn, EndFiniteBurn, Report, Toggle, Target/EndTarget, Vary, Achieve, If/EndIf, For/EndFor, While/EndWhile) using the names of resources the mission already has, and only offer a type whose template can be completed.
7. P4-02b: check that `sequence.insert` and `sequence.move` with `after_line` set to a block's first line place the command after the whole block, as `mission_ops.rs` assumes.

## Security checks to make and test

- A rules file inside the open workspace is ignored: the agent can write the workspace.
- In plan mode no saved rule, session allowance or pending approval lets a change through.
- Only the user can change the mode, set a rule or revoke an allowance. MCP and the agent cannot.

## Files you may edit

`crates/app-core/**`, `crates/agent/**`, `crates/app-desktop/**`, `crates/ui/**`. No manifest or lockfile change. No new dependency.

## Commands

`cargo fmt --all`; `cargo clippy -j 4 --keep-going --workspace --all-targets --offline -- -D warnings`; `cargo test -j 4 --offline -p app-core -p agent -p mcp -p ui -p app-desktop --no-fail-fast -- --test-threads=4`; `sh scripts/check-file-length`; `sh scripts/lint-text`. One command at a time.

## Limits

500 lines per file, 60 lines per function, at most 5 arguments. Do not weaken or delete a test to make it pass; if a test is wrong, say why in the report.

End with the report format from `AGENTS.md`.
