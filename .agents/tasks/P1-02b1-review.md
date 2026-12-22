# Task P1-02b1 review: run registry

Worker: Codex, read-only review. Change nothing.

Review `crates/app-core/src/run_registry.rs`, `run_registry_tests.rs` and the changes in `run_store.rs` (`inspect`, `create_from_inspection`) against `.agents/tasks/P1-02b1.md`. Focus: races and deadlocks between start, stop, finish and drop; leaked run slots, threads or host processes; a run that starts with content other than what was inspected; paths that can be swapped for links.

Already found, do not repeat: `Drop` relies on `Arc::strong_count` and can skip stopping runs; finished thread handles are never removed; missing engine paths still create a run folder; `status` returns the stored record for live runs and can report a run that just ended as unfinished and not live.

Report findings only, most serious first, each with file, line, how it happens and the impact. Say when you find nothing. Shell commands: `cat`, `rg`, `grep`, `ls`, `sed`, `nl`. Never open `.env`.
