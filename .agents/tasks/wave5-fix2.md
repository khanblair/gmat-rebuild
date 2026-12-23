# Fix run: three findings left after the wave 5 integration

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first. You have the build slot.

## Findings (fix the cause, add a test for each)

1. A move can still cross an `Else` from inside a nested block. `sibling_markers` in `crates/app-core/src/script_sequence_edit.rs` returns only the innermost list that holds a command, so an enclosing `If`'s `Else` is never seen. With

   ```
   If Sat.X > 1;
      For i = 1:1:2;
         Report r Sat.X;
      EndFor;
   Else;
      Report r 0;
   EndIf;
   ```

   `move_command` on the first `Report` with `after_line` naming the `Else` line puts the command into the `Else` branch. Refuse any move whose source and destination are in different branches of any enclosing `If` or switch-like block. Moving a command out of a block to a place that is not inside another branch stays allowed. Test nested moves both ways, and that an ordinary move out of a `For` still works.
2. `sequence.set` refuses a command that shares its line with another statement, but the tree and panel still offer the edit (`crates/app-desktop/src/mission_ops.rs`, `edit_write` and what builds the panel). Show such a command as read only, with a short line saying why.
3. `agent_render` (`crates/app-desktop/src/agent_wiring/permissions.rs`) runs on the UI thread and calls `allowance_rows`, `rules_problem` and `rule_rows`, which lock `ActionSession`'s state. `run_as_user` holds that lock for a whole action, so the window can freeze. Keep the rows in the window's state, refresh them on the background executor after approvals, mode changes, rule changes, revokes and session open, and draw from the kept copy. The note at the top of `agent_permissions.rs` says these calls run on the session thread: make that true.

## Files you may edit

`crates/app-core/src/script_sequence*.rs`, `crates/app-desktop/src/**`. No manifest change.

## Commands

`cargo fmt --all`; `cargo clippy -j 4 --keep-going --workspace --all-targets --offline -- -D warnings`; `cargo test -j 4 --offline -p app-core -p app-desktop --no-fail-fast -- --test-threads=4`; `sh scripts/check-file-length`; `sh scripts/lint-text`. One at a time. Never open `.env`, start no subagents, leave git alone.

## Done when

Each finding has a test that fails without the fix, the commands pass, and no existing test is weakened.

End with the report format from `AGENTS.md`.
