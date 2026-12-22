# Task P1-10a review: pre-run check in the engine host

Worker: Codex, read-only review. Change nothing.

Review `engine-host/check.cpp`, `check.hpp`, the `check` handling in `host.cpp`, `PROTOCOL.md` and `scripts/engine_host_tests/checks.py` against `.agents/tasks/P1-10a.md` and `docs/security.md` (Pre-run check). The question: what can a mission reach (call, run, write, read) that this check does not report, and can a hostile script make the check hang, crash or report a clean result? Use GMAT's source under `third_party/gmat` to find ways a mission reaches outside the engine.

Already found, do not repeat: command inspection only walks children and records nothing, so calls and `Save` or other writing commands are found only by text patterns; `Python.module.function(...)` calls are not matched; function names created in one file are not matched in another; scanned files have no size or file type limit; plots without a filename are reported as unknown outputs.

Report findings only, most serious first, each with file, line, a script that triggers it and the impact. Say when you find nothing. Shell commands: `cat`, `rg`, `grep`, `ls`, `sed`, `nl`. Never open `.env`.
