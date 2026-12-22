# Task P1-09 adapter: the agent uses app actions

Worker: hard task. Connect `agent::Tools` to `app_core::actions::ActionHandle`.

## Files you may edit

`crates/agent/src/**`, `crates/agent/tests/**`. `app-core` is already added to `crates/agent/Cargo.toml`; do not edit other crates. Every file 500 lines or fewer. No new dependencies. Other workers are editing `crates/engine-protocol`, `crates/engine-client`, `crates/ui`, `crates/app-desktop` and `engine-host`; if a build fails there, report it and leave it.

## Read

`docs/security.md` (permission modes), `docs/architecture.md` (Agent turn, Run a mission), `crates/app-core/src/{actions,action_types}.rs`, `crates/agent/src/{approval,session}.rs` and `session/`.

## Design

- Tool definitions come from `ActionHandle::list_actions`, so they cannot drift from the action table.
- `ActionHandle::call` is synchronous: run it off the async thread. You may change the `start_call` signature (for example to return a future) if that is cleaner.
- A `Pending` outcome becomes a `PendingCall`. The decision comes from the app through a channel you define: the app holds the `ActionSession`, shows the request (`ActionSession::pending_requests`), and answers Approved with a future that calls `approve`, or Rejected, or Cancelled (a mode change cancels requests in `app-core`). The agent side never calls `approve`, `reject` or `set_mode`, and holds no `ActionSession`.
- Results sent to the model are the action output as JSON, capped in size with a note when cut. Errors are sent as short text.
- `run.start` returns at once. After an approved or allowed start, wait for the run to end up to a time limit (default 60 s), polling `run.status`, then return the run id with its state, outcome and `live`.
- Keep the ids of runs started in this turn and expose them, so the app can stop them when the user stops the turn.
- A stop while waiting on a run ends the wait; the run id is still recorded.

## Done when

Tests use a real `ActionSession` on a temporary workspace with a fake run launcher and a scripted provider: a read in read-only mode; an edit that asks, approved and rejected; a refused action in read-only mode; a mode change while pending; a run start that waits to the end and one that times out; the started run ids. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p agent -- --check`, `cargo clippy -p agent --all-targets --offline -- -D warnings`, `cargo test -p agent --offline`. The `tool_loop` tests need loopback, which your sandbox blocks: their failure there is expected, the lead runs them. Stay inside the sandbox. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Do not run ignored or live tests. Never open `.env`.

## Already done

An earlier worker was cut off. These exist, unfinished and unchecked: `src/action_tools/format.rs`, `src/action_tools/run_wait.rs`, `src/approval_desk.rs`, and edits to `src/lib.rs`, `src/session/tool_phase.rs` and `tests/scripted/mod.rs`. Read them first and continue them; the module that ties them to `Tools`, and its tests, are still missing. Keep the edit to `tool_phase.rs` only if the design needs it, and say why.
