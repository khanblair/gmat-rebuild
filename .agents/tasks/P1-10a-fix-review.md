# Task P1-10a fix review: pre-run check

Worker: Codex, read-only review. Change nothing.

Review `engine-host/check.cpp`, `check_host.cpp`, `check_objects.cpp`, `check.hpp`, the changes to `host.cpp` (`wait_for_mission`), `PROTOCOL.md` and `scripts/engine_host_tests/checks.py` against `.agents/tasks/P1-10a-fix.md` and `docs/security.md` (Pre-run check). The one question that matters: give a mission that reaches something (calls, runs, writes, reads) while the check reports empty lists, or that makes the check hang or crash. Also say whether `::_exit` after 5 seconds can turn an ordinary stop into a run error.

Use GMAT's source under `third_party/gmat` to confirm each claim. Report findings only, most serious first, each with file, line, a script that triggers it and the impact. Say when you find nothing. Shell commands: `cat`, `rg`, `grep`, `ls`, `sed`, `nl`. Never open `.env`.
