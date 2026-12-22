# Check the P1-07 hardening against its brief

Worker: read-only. Change nothing.

## Read

`.agents/tasks/P1-07-hardening.md`, `docs/security.md` (workspace boundary, audit log), then `crates/app-core/src/{dir_handle,dir_handle_tests,undo,run_store,run_store_io,run_follow,action_search,arg_digest,actions,safe_file,atomic_write}.rs` and `crates/app-core/tests/{hardening,undo,run_store,search_limits}.rs`.

## Question

Where does the code differ from the brief, the documented rules or its own doc comments? Did moving undo, run records and search to folder handles change what a user sees in ordinary use (which files search finds and in what order, size limits, skipped folders, file modes after a write or undo, error messages)? Which "done when" lines have no test that would fail if the behaviour broke?

Report each finding with file and line, expected behaviour, actual behaviour and the ordinary user steps that show it. Leave style out. Say "none" if there is none.

Shell commands: `cat`, `rg`, `grep`, `ls`, one per call with no pipes or chaining. Never open `.env`. Use no other tool that reads the terminal or the screen.
