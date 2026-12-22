# Task: AgentPanel conversation and ModeMenu

## Goal

The agent panel shows a conversation and takes input. Interface only: plain data types in `ui`, no `agent`, `app-core` or engine dependency. Wiring is a later task.

## Files you may edit

`crates/ui/src/**`, `crates/app-desktop/src/**`, `assets/**`. Every file 500 lines or fewer (move code out before adding to a nearly full file). No new dependencies. Other workers are editing `crates/app-core`, `crates/agent` and `crates/providers`; if a build fails there, report it and leave it.

## Read

`docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md` (`AgentPanel`, `ModeMenu`, `ToolCallRow`, `ApprovalCard`), `docs/security.md` (permission modes), `docs/architecture.md` ("Agent turn" state machine), and the existing components in `crates/ui/src/components/`.

## Work

- Conversation list: user messages, agent text that grows as it streams, tool call rows and approval cards in place (reuse the existing components), an end line for stopped or error. Virtualized, stays at the bottom while the user is at the bottom.
- States by name: idle, streaming, awaiting approval, running tool, ended (done, stopped, error). Each shows as text, never colour alone.
- Input box: Enter sends, Shift+Enter makes a new line, Send is disabled when empty or while a turn runs, Stop shows while a turn runs. It emits send and stop events.
- `ModeMenu` in the panel header: read-only, ask (default), auto, each with one line saying what it allows, taken from the security doc. Keyboard operable. It emits a mode change event.
- All text from the model and tools is untrusted: escape control and direction characters with the existing `safe_text` helpers and wrap long text.
- Empty state says what the agent can do in one sentence. A test-only setter fills the panel.

## Done when

Tests cover: each state; send, stop and mode change by keyboard; streaming text appends to one message; an approval card in the list emits its decision; escaping; long text at the minimum window width; a long conversation renders only visible rows. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Never open `.env`.
