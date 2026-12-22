# Task P1-02c check: does the delivery match its spec

Worker: read-only. Change nothing.

Compare `run.list`, `results.list` and `results.read` in `crates/app-core` with `.agents/tasks/P1-02c.md` and the "Authorization and permission modes" and "Handling untrusted input" parts of `docs/security.md`.

For each line under "Design" and "Done when", say whether it is met and cite the code and the test (file and line). Say which lines have no test. Report only mismatches you traced in the code.

Shell commands: `cat`, `rg`, `grep`, `ls`, and no others. Never open `.env`.
