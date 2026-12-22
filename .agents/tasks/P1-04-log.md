# Task P1-04: keep engine messages for the Messages panel

## Goal

`app-core` drops `RunEvent::Log` (`crates/app-core/src/runs.rs`). Keep the messages so the window can show them later.

## Files you may edit

`crates/app-core/**`.

## Read

`crates/app-core/src/{runs,run_registry*,run_follow,actions,action_run}.rs`, `crates/engine-protocol/src/types.rs` (`LogFrame`), `docs/architecture.md` (run flow).

## Work

- Each run keeps its newest messages, bounded in count and in bytes (both constants), with a count of dropped ones. One huge line is cut.
- A new public method on `ActionSession`, `run_messages(run_id, after_seq)`, returns them with sequence numbers, so a caller can poll for new ones. No audit line: it is the user's own view. Unknown run id is an error.
- Additive only: do not change any existing public struct field, enum variant or signature, because `app-desktop` is being edited now. Do not change `RunRecord` or the record file format.
- Messages of runs no longer held may be empty; say so in the method's doc comment.

## Done when

Tests with a fake launcher cover: messages in order, poll after a sequence number, both bounds with the dropped count, an oversized line, unknown id, and messages still readable after the run ends.

## Checks

`cargo fmt -p app-core -- --check`, `cargo clippy -p app-core --all-targets --offline -- -D warnings`, `cargo test -p app-core --offline`.

## Rules

- Follow the Workers section of `AGENTS.md`. Every file 500 lines or fewer. No change to any `Cargo.toml` or `Cargo.lock`, `docs/`, `.github/`.
- Shell commands you may run: `cargo`, `ls`, `cat`, `grep`, `rg` (plus any this brief adds), one per call, no pipes, redirects, `cd` or chaining. Prefer the Read and Grep tools. Never read the terminal or the screen. Never open `.env`.
- Other workers are editing other crates now. If a build fails in a file outside your list, wait and retry, then report it. Do not edit it.
- Do not weaken or delete an existing test.
