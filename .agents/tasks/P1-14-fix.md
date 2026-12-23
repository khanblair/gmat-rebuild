# P1-14-fix: two compile errors and the run wait time limit

Worker: Haiku. You have the build slot: you are the only one building or testing.

## Findings

1. `crates/ui/tests/question_card.rs:126`: `focus_handle` does not exist on `InputBaseState<TextareaMode>` (E0599). Find how other tests or components in this repo, or the `gpui-kit` source, reach the input's focus. Keep what the test proves.
2. `crates/mcp/tests/run_results.rs:40`: the test function has 65 lines, the limit is 60. Split it into helpers. Keep every assertion.
3. `crates/agent/src/action_tools/run_wait.rs`: `wait_for_run` ends only on stop or its own 60 s deadline, so a session with a wall clock limit (`max_wall_time`) can overshoot it by up to 60 s. The wait must also end when the session's time limit is reached. Find how the session tracks that limit and follow the same pattern as the stop signal. The result given back must not read as if the run finished. Add a test with a short limit that fails without the fix.

4. `crates/agent/src/evaluation_checks.rs`, `find_named_values` and `line_value`: a repeated name whose other value is not a number (`apogee_km = 42164.5` then `apogee_km = n/a` or `4,2164`) is counted once, so the check passes. Count every line that carries the name, and fail the check when a matching value is not a number.
5. Same function, JSON branch: `serde_json::Value` keeps only the last of two equal keys in one object, so `{"apogee_km": 1.0, "apogee_km": 42164.5}` passes. A repeated key with the name must fail the check.
6. `crates/agent/src/evaluation.rs`, `evaluate_task`: `wind_down` runs only on a returned error and after the checks. A panic in the provider, or a caller that drops the future (a timeout, a cancel), leaves the session turn and the started runs live. Add a drop guard that stops them, without blocking or panicking inside `drop`, and disarm it on the normal path. Test the dropped future case.
7. `crates/agent/src/session/runner.rs`, `take_turn`: a reply with `usage: None` adds 0 tokens, so the token limit is never reached. When usage is missing, add an estimate from the size of the sent messages and the reply (about 4 bytes per token). Test it.

Each finding gets a test that fails without its fix.

## Files you may edit

- `crates/agent/src/evaluation*.rs`, `crates/agent/src/evaluation*/**`, `crates/agent/src/lib.rs`

- `crates/ui/tests/question_card.rs`
- `crates/ui/src/components/question_card.rs` (only if the test needs a small accessor)
- `crates/mcp/tests/run_results.rs`
- `crates/agent/src/action_tools/**`, `crates/agent/src/session.rs`, `crates/agent/src/session/**`
- `crates/agent/tests/**` (not `tests/eval/*.json`)

## Allowed commands, one at a time, with `-j 4`

- `cargo fmt -p ui -p mcp -p agent`
- `cargo clippy -j 4 -p ui -p mcp -p agent --all-targets --offline -- -D warnings`
- `cargo test -j 4 -p ui -p mcp -p agent --offline --no-fail-fast -- --test-threads=4`
- `sh scripts/check-file-length`

## Done when

- The four commands pass.
- Files are at most 500 lines and functions at most 60.
- No test is removed, ignored or weakened.
