# P7-06: close two open security items

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `docs/security.md`.

## Goal

The 2026-12-23 audit left these open:

1. `RunHost::spawn` (`crates/engine-client/src/host.rs`) starts an unsandboxed host when `LaunchConfig.sandbox` is false. Every application caller sets it to true, but nothing enforces it. Make `spawn` refuse `sandbox == false` with a clear error. Tests that drive a fake host without a sandbox get their own entry point, `#[doc(hidden)]`, with a name that says what it does (for example `spawn_unsandboxed_for_tests`). No code outside tests may call it: add a test or script check that fails if a file under `crates/*/src` calls it.
2. No test proves that a provider key stays out of logs and files. Add an end-to-end test in the `agent` crate: a fake key given to a provider against a local mock server (see the existing provider and agent tests), one turn with a tool call, then one turn where the server answers with an error that echoes the key. Assert the key is in no file under the temporary workspace and audit folder, in no error or event the session hands to the application, and in no `Debug` output of the provider settings. If it leaks anywhere, fix the cause and say where. Also report (do not necessarily change) whether any panic message could carry a key.

## Files you may edit

`crates/engine-client/src/**`, `crates/engine-client/tests/**`, `crates/agent/tests/key_stays_out.rs` (new), `crates/agent/src/**` and `crates/providers/src/**` only to fix a leak the test finds, `crates/app-core/tests/live_run.rs` and `crates/app-core/src/run_registry_host.rs` only if the change to `spawn` needs it.

## Limits and commands

500 lines per source file, 60 lines per function, at most 5 arguments. No new dependency, no weakened test. Allowed: `cargo test -p engine-client`, `cargo test -p agent`, `cargo test -p providers`, `cargo clippy -p engine-client -p agent -p providers --all-targets -- -D warnings`, `cargo fmt`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command at a time. Use the Edit and Write tools for edits. Never open `.env` and never use a real key, start no subagents, leave git alone.

## Done when

Both tests pass, and clippy and format pass for the three crates.
