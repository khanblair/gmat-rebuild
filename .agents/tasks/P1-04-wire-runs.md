# Task P1-04 wiring, part 1: run a mission from the window

## Goal

The window opens a mission, runs and stops it through `app-core`, and shows the live state, outcome and messages. The output tree and report viewer are part 2, not this task.

## Files you may edit

`crates/app-desktop/src/**`, `crates/ui/src/**`. `app-core` and `serde_json` are dependencies of `app-desktop`, and `engine-client` and `engine-protocol` are dev-dependencies for a fake launcher. Do not edit any `Cargo.toml`. Every file 500 lines or fewer (`shell.rs` is large: put the new logic in its own module). No new dependencies.

## Read

`docs/architecture.md` (Run a mission, frame budget), `docs/security.md` (permission modes, workspace boundary, audit log), `docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md`; `crates/app-core/src/{actions,action_types,action_run,run_registry,run_registry_host,run_record}.rs`; `crates/app-desktop/src/{shell.rs,main.rs}` and `panels/`; `crates/app-cli/src/main.rs` (how it finds the engine and reads a run); `crates/app-core/tests/run_actions.rs` (fake launcher).

## Work

- Mission: the first command line argument, or an "Open mission" control that uses the platform file dialog. The workspace is the mission's folder. With none, keep today's empty state and keep Run disabled.
- Engine: `GMAT_HOST` and `GMAT_ENGINE`, as `app-cli` reads them. If one is missing or wrong, say which in the window and keep Run disabled.
- The audit log is `~/Library/Application Support/gmat-rebuild/audit.jsonl` (`AuditLog::open`); tests use a temporary path. If it cannot be opened, say so and keep Run disabled.
- One `ActionSession` per workspace. Run and Stop are user actions on it (`run_as_user`), so they are audited as the user's. Never start a run without the sandbox.
- Never call `app-core` or touch files on the interface thread: use the background executor. Poll the run state on a timer that stops when the run ends.
- Show the state, the outcome badge and the reason from the run record. A run that did not converge must never look completed.
- Messages panel: the run's messages and load errors with their line numbers, with a bounded number kept. Text from the engine is shown as plain text.
- Closing the window or opening another mission stops the live run first.
- Keyboard: Run, Stop and Open work without a mouse.

## Done when

Window tests with a real `ActionSession` on a temporary folder and a fake launcher cover: no mission; a missing engine setting; run to completed; not converged; load error with its line; stop; a second mission opened while a run is live; messages bounded. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Stay inside the sandbox. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Do not run ignored or live tests. Never open `.env`.
