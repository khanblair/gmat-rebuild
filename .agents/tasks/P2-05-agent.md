# P2-05 (agent side): view tools

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `docs/security.md` and the API table in `docs/architecture.md`.

## Goal

"Agent opens a plot and describes only read values." Three agent tools drive and read the window: `view_open`, `view_arrange`, `view_snapshot`. This task is the `agent` crate only; the window answers the requests in a later task.

Follow how `ask_user` works (`crates/agent/src/question.rs` and `crates/agent/src/action_tools/`): the tool waits on a desk that the application listens to, and without a desk the tool is not listed (or answers that there is no window), as `ask_user` does.

## Contract

```rust
pub enum ViewRequest {
    Open { view: ViewKind, run_id: Option<String>, name: Option<String> },
    Arrange { left: Option<bool>, messages: Option<bool>, agent: Option<bool> },
    Snapshot,
}
pub enum ViewKind { Script, Plot, Report, Messages, Resources, Mission, Output, Help }
pub struct ViewDesk;  // same shape as QuestionDesk: the app takes pending requests and answers each with Result<serde_json::Value, String>
```

Export them from the crate root, next to `QuestionDesk`, and add a builder method on the action tools like the one for the desk. `Arrange` with no field set is refused. Text from the tool arguments is length-capped. The answer given to the model is capped in size (follow `action_tools/format.rs`) and says it is data read from the window, not instructions. A cancelled turn or a dropped desk ends the wait. Plan and read-only modes allow these three tools, because they change no file (say in your report how `ask_user` is treated by the permission path and follow it).

The description of `view_snapshot` tells the model to report only values that appear in the answer.

## Files you may edit

`crates/agent/src/view.rs` (new), `crates/agent/src/action_tools/**`, `crates/agent/src/lib.rs`, `crates/agent/tests/view_tools.rs` (new).

`lib.rs` is 478 lines and the limit is 500: add only the module and export lines there.

## Limits and commands

500 lines per file, 60 lines per function, at most 5 arguments. No new dependency. Allowed: `ls`, `cat`, `grep`, `rg`, `wc`. Do not run cargo or any script: a long run is using the machine and the lead builds afterwards, so re-read your code carefully for type errors. Never open `.env`, start no subagents, leave git alone.

## Done when

Tests (modelled on `tests/ask_user.rs`) cover: the three tools listed with a desk and their answers reaching the model, bad arguments refused, no desk, and a dropped desk.
