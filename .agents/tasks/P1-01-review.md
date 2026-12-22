# Task P1-01 review: engine protocol and host supervision (read only)

Worker: agy. Change nothing.

Read `engine-host/PROTOCOL.md`, `docs/security.md` ("Run host sandbox"), then every file in `crates/engine-protocol/` and `crates/engine-client/`. The host is in `engine-host/`.

Look for real bugs: a host process left running or unreaped, a hang in `spawn`, `drop`, `stop` or event reading, a run reported with the wrong outcome or no final event, two final events, a frame the real host can send that the client cannot decode, a file or log with the wrong contents, and any way around the sandbox.

For each: file and line, the exact sequence that triggers it, what the user sees, and how sure you are. No style points.

Commands allowed: `ls`, `cat`, `grep`, `rg` only. No `sed`, `head`, `find`, pipes or chained commands. Read files outside the project folder only with `cat`, `grep` or `rg`.
