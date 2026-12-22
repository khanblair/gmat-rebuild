# P7-02a fix run: evaluation harness review findings

Task brief: `.agents/tasks/P7-02a.md`. The first version is in place and passes its checks. Fix the cause of each finding and add a test for each.

Files you may edit: `crates/agent/src/`, `crates/agent/tests/`, `tests/eval/`.

1. A task definition can set any permission mode, including `auto`, where edits run without a request and the report's approval list is incomplete. A task may only use the mode that asks for every edit (or a stricter one); reject others. Give `max_turns` and `max_tokens` upper bounds, and give each evaluation a wall-clock limit (a task value with a default and a maximum).
2. `results_read` returns pages. The value check reads only the first and ignores `truncated`, so a long report fails wrongly and a number cut in half can pass. Read all pages within a total cap, and fail the check, with the reason, when the result is larger.
3. A run can outlive the evaluation, and nothing ever uses the stop handle. On every exit (success, failed check, limit, error, time limit) stop the session and any run this evaluation started.
4. `validate_relative_path` looks only at the first path component, so `./.gmat-rebuild/x` is accepted. Refuse any `.` component and any component equal to the reserved folder name, without regard to case.
5. An approval request with an unknown id ends the evaluation with the request left pending. Refuse it (session and desk), record it, and continue.
6. A named value takes the first match, so a repeated name can be checked instead of the final one. When the name matches more than once, fail the check and say so.

## Commands

You have the build slot. One command at a time, foreground, always with `-j 4` and `-- --test-threads=4`: `cargo fmt -p agent`, `cargo clippy -j 4 -p agent --all-targets --offline -- -D warnings`, `cargo test -j 4 -p agent --offline -- --test-threads=4`, `sh scripts/check-file-length`. Files at most 500 lines, functions at most 60.
