# Task P1-02a fix: review findings on the action layer

Worker: fix run. The first delivery (`.agents/tasks/P1-02a.md`) is in `crates/app-core`. The findings below are confirmed: fix their cause in that code.

## Files you may edit

`crates/app-core/src/**`, `crates/app-core/tests/**`. No manifest changes. No `unsafe`. Every file stays at 500 lines or fewer (`audit.rs` is at 489, `action_fs.rs` at 415); split a file if a change would pass that.

## Findings and choices

1. The home folder, a parent of it, or `/` is accepted as a workspace, so the engine and the agent can reach all of it. Refuse these with a typed error. Read the home folder from `HOME`, and keep the check in a function that takes the home folder as an argument so a test does not change the environment.
2. Pending requests are unlimited. Keep at most 16; when full, refuse the new call with a typed error and audit the refusal.
3. A pending result hands both whole file texts back to the agent. `CallOutcome::Pending`, as the agent handle returns it, carries only the id, action and path. The app still gets the texts from `pending_requests()`.
4. The undo stack keeps every earlier file in memory with no limit. Keep at most 100 steps and 64 MiB of saved contents, dropping the oldest.
5. `script.search` returns a whole line once per match, so one long line can return hundreds of MiB. One result per matching line; cut the line text to 400 characters on a character boundary and mark it cut. Stop after 2,000 files or 32 MiB read and report the result as cut.
6. An unreadable folder fails the whole search. Skip it.
7. Arguments are serialized and parsed with no size limit. Refuse arguments over 5 MiB before anything else, with one audit line.
8. An unknown action name is written to the audit log at any length, so a few calls can rotate the history away. Write at most 64 characters of it.
9. Approving writes to the stored path even if the relative path now resolves elsewhere (a link changed after the request). Refuse as a changed file.
10. A mode change drops pending requests with no audit line, and `approve` removes a request before it knows the audit log can be written. Record one `cancelled` line for each dropped request, and check the log first so the request stays.

## Done when

A test for each finding (6 may skip if a folder cannot be made unreadable in the test). The earlier tests still pass and none is removed or weakened.

## Checks (only these)

`cargo fmt -p app-core -- --check`, `cargo test -p app-core --offline`, `cargo clippy -p app-core --all-targets --offline -- -D warnings`.
