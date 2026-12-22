# Task P1-02b2 check: does the delivery match its spec

Worker: read-only. Change nothing.

Compare the run actions in `crates/app-core` with `.agents/tasks/P1-02b2.md` and the "Authorization and permission modes" table in `docs/security.md`.

For each line under "Design" and "Done when" in the brief, and each row of the mode table as it applies to `run.start`, `run.stop` and `run.status`, say whether it is met, and cite the code and the test (file and line). Say which lines have no test. Report only mismatches you traced in the code.

Shell commands: `cat`, `rg`, `grep`, `ls`. Never open `.env`.
