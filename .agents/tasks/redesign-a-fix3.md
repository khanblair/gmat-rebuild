# Task redesign-a-fix3: defects in Apply and its engine check

Do this after redesign-a-fix2. Same rules and file list. A second worker reviewed your file writing
code by reading it. The lead confirmed findings 1, 2 and 4 in the code. Reproduce each one with a
test before you fix it, and say which you could not confirm.

Most come from one thing: Apply now waits for the engine while the rest of the window keeps working.

1. Discard or Revert during a check still writes the values (`resource_events/apply.rs`
   `write_checked`, `resource_events/unsaved.rs`). `write_checked` only compares the mission epoch.
2. A refused edit can be written (`app-core/src/candidate_check.rs`, about line 110). When the edited
   copy fails with an error that names no edited field (`SMA = -1` reports `ECC`) and the unedited
   copy fails with any other load error, times out or the host fails, the edit is written as
   "Unchecked" and the edited copy's error is dropped. Write without a check only when both copies
   give the same error text, or when the engine could not give any verdict on the edited copy.
   Compare messages without the temporary paths.
3. Text typed while the check or write runs is lost on the reload (`resource_events.rs`
   `finish_writes`, `resource_events/detail.rs`). The "file changed, apply again" message also has
   nothing left to apply.
4. Opening another mission during a check leaves its resource tree empty: `resource_reload` returns
   early while `busy` is set and the stale-epoch return in `write_checked` never reloads. A refused
   return also drops a reload asked for in between. The dropped edit gives no message.
   `resource_mission_changed` must also clear `pending_select` and `write_note`.
5. Cmd+R or Run during a check runs the old file while the form shows the new values.
6. Quit or window close during a check drops the edit silently, and may leave a copy of the mission
   in `$TMPDIR/gmat-check-*`.
7. "Discard changes" on closing the mission script tab keeps the recovery file, so the discarded text
   is offered again (`mission_close.rs`). `docs/security.md` says Discard removes it.
8. `refuse_writes` and the error reload set errors by field name without checking which resource is
   shown.
9. Includes that do not end in `.script` or `.gmf`, symlinked includes and other input files are not
   staged, so some missions never get a real check. Stage what the mission names, inside the
   workspace only, never following a link out. If a case cannot be staged safely, say so in the note.

The simplest sound shape for 1, 3, 5 and 6: while an Apply is in progress the form shows it, and
typing, Revert, Discard, Run, quit and close wait for it or say that an Apply is in progress. Choose
another if you can show it is as safe.

## Done when

Tests cover 1, 2, 4, 5 and 7, and the checks of redesign-a-fix2 pass.
