# Task P0-13 fix: review findings on the agent loop

Worker: agy (fix run). Same files, rules and check commands as `.agents/tasks/P0-13.md`.

## Findings

1. Wrong results, `crates/agent/src/lib.rs`: tool calls are skipped when their ID was seen before anywhere in the run. Providers do repeat IDs. `genai` 0.7.7 makes up `call#<name>#<n>` for Gemini calls without an ID and restarts `n` for every stream chunk and every turn (`gemini/adapter_impl.rs` around line 343), and uses `call_<index>` for OpenAI-style streams without one. The second call then returns the first call's result without running. Each tool call in a reply must run exactly once; retries already happen before any tool runs, so no cache across turns is needed. Fix the test that asserts the old behaviour, and add one: two turns that call the same tool with no ID from a mock Gemini server run the tool twice.
2. Replay loses tool calls, `crates/providers/src/genai_adapter.rs` `convert_message`: when `provider_data` exists but its `content` is `None` (only a response ID or reasoning was captured), the assistant message is sent empty, without its text and tool calls. Build it from `text` and `tool_calls` in that case. Add a test.
3. History is lost on failure, `crates/agent/src/lib.rs`: a turn limit or a provider error after tools have run drops the messages and the list of calls that ran. The error must carry both, so the app can show what was done.
4. Unbounded wait: a server's `retry-after` is obeyed with no ceiling. Above 60 seconds, return the rate limit error instead of sleeping. Add a test.
5. `redact_secret` in `crates/providers/src/lib.rs` stops at the first `key=` that is already redacted, so later `key=` values stay in the text. Add a test with two.
6. `crates/agent/tests/tool_loop.rs` is 677 lines. Every file must be at most 500: move the mock server and helpers to `crates/agent/tests/common/`.

## Note

Your sandbox refuses requests to a localhost address. The lead runs those tests; say which ones you could not run.
