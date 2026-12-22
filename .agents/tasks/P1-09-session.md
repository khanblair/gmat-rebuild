# Task P1-09: agent session

Worker: hard task. `crates/agent` has a tool loop (`run_agent`). Add the session the panel needs. No `app-core` dependency: the adapter to app actions is a later task.

## Files you may edit

`crates/agent/src/**`, `crates/agent/tests/**`, `crates/providers/src/**`, `crates/providers/tests/**`. Every file 500 lines or fewer (`agent/src/lib.rs` is at 436, so use new files). No new dependencies, and no `tokio-util`. Other workers are editing `crates/app-core`, `crates/ui` and `crates/app-desktop`.

## Read

`docs/code-standards.md`, `docs/architecture.md` ("Agent turn" flow and state machine), `docs/product-scope.md` (F10, F11), `crates/agent/src/lib.rs`, `crates/providers/src/lib.rs` and `genai_adapter.rs`.

## Design

- States: `idle`, `streaming`, `awaiting-approval`, `running-tool`, `ended` (`done`, `stopped`, `error`).
- `run_session(provider, tools, messages, config, events, stop)` returns the end reason, the messages and the executed call ids. Events go out on a channel: state change, text delta, tool started (id, name, arguments), approval needed (call id, request id), tool finished (id, name, is_error, content), ended.
- A tool call either completes or needs approval. Extend `Tools` without breaking it: a method with a default that wraps `call`. A pending call carries a future that resolves when someone outside the agent decides: approved gives the action's result, rejected or cancelled gives an error. This crate has no way to approve.
- Stop: a cloneable handle. While streaming, drop the stream and keep the partial text. While awaiting approval, drop the wait. While a tool runs, let it finish and record its result, then end.
- Limits: turns (exists), wall time, and total tokens. Time spent waiting for approval does not count. Add token usage to `providers::Reply` as an option and fill it in the adapter; with no usage reported, the token limit cannot fire.
- After any end (stop, limit, error, rejection) every tool call in the history has a result, so the history can be sent again.
- Retry a failed provider call only if no text delta was sent for that reply.
- A default system prompt constant: claims about a run need its outcome read from a tool; numbers come only from tool results; short plain sentences. The caller decides whether to add it.
- Keep `run_agent` and its tests.

## Done when

Tests with a scripted provider cover: the event order for a text reply and for a tool call; approval accepted, rejected and cancelled; stop in each of streaming, awaiting approval and running a tool; each limit; the history invariant after each end; no retry after a delta. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p agent -p providers -- --check`, `cargo clippy -p agent -p providers --all-targets --offline -- -D warnings`, `cargo test -p agent -p providers --offline`. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Do not run ignored or live tests. Never open `.env`.
