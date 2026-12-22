# Task P1-09 session check: does the delivery match its spec

Worker: read-only. Change nothing.

Compare the agent session in `crates/agent/src` (`approval.rs`, `session.rs`, `session/`) and the usage field in `crates/providers/src` with `.agents/tasks/P1-09-session.md` and the "Agent turn" flow and state machine in `docs/architecture.md`.

For each line under "Design" and "Done when", say whether it is met and cite the code and the test (file and line). Say which lines have no test. Report only mismatches you traced in the code.

Shell commands: `cat`, `rg`, `grep`, `ls`, and no others. Never open `.env`.
