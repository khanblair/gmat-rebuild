# Task P1-12 review: command line runs

Worker: Codex, read-only review. Change nothing.

Review `crates/app-cli/src/main.rs` and `tests/live_cli.rs` against `.agents/tasks/P1-12.md` and `docs/security.md`: process handling (host start, stop, timeout, a host that hangs or dies, signals), that no path turns the sandbox off, workspace and mission path checks, untrusted text reaching the terminal, and wrong exit codes.

Already found, do not repeat: errors print without their cause chain; a huge `--timeout` panics; control characters are removed rather than replaced and text direction characters pass through.

Report findings only, most serious first, each with file, line, what triggers it and the impact. Say when you find nothing. Shell commands: `cat`, `rg`, `grep`, `ls`, `sed`, `nl`. Never open `.env`.
