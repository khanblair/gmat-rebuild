# Review: run outcomes, run records and the action layer limits (read only)

Change nothing. Report findings only, most serious first, each with the file and line, the input that triggers it and what goes wrong. Say when you are not sure.

Files: `crates/app-core/src/script_facts.rs`, `runs.rs`, `run_store.rs`, `actions.rs`, `action_dispatch.rs`, `action_search.rs`, `workspace_guard.rs`, `undo.rs`.

Read `docs/security.md` and `engine-host/PROTOCOL.md` (solver results, known gaps).

Look hardest for:

1. Any way a run is recorded `completed` when a solver may have failed or was never checked (script syntax GMAT accepts that `script_facts.rs` misses: case, line continuation `...`, semicolons, several statements on one line, includes, functions, nested loops).
2. Any way a script or the run host changes or redirects `record.json` or the script copy, or makes the store read or write outside the workspace.
3. Any way an agent call passes a permission check, size cap or audit line it should not.
