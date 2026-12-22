# Task: MessageList

Worker: Gemini Helium.

## Goal

The Messages panel shows engine messages grouped by run, with errors first and a way to jump to the script line. Interface only: no engine, no `app-core`. Real runs are wired in a later task.

## Files you may edit

`crates/ui/src/**`, `crates/app-desktop/src/**`, `assets/**`. Every file 500 lines or fewer (`shell.rs` is at 493, so move code out before you add to it). No new dependencies. Other workers are editing `crates/app-core` and `engine-host`; if a build fails there, report it and leave it.

## Read

`docs/ui-rules.md` (Messages row, empty states, virtualized lists, keyboard), `docs/ui-tokens.md`, `docs/ui-registry.md` (`MessageList`), `docs/code-standards.md`, `crates/app-desktop/src/panels/messages_panel.rs`.

## Work

- Plain data in `ui`: a run with its messages; each message has a level (error, warning, info), text and an optional line number.
- Grouped by run, newest run first, errors first inside a run. Filter by level. Virtualized.
- Each level has an icon and a word, never colour alone. A message with a line number can be activated by mouse or keyboard and emits an event with the line.
- Text comes from scripts and the engine: escape control and direction characters with the existing `safe_text` helpers, and wrap long text.
- Empty state says "No messages yet". A test-only setter fills the panel.

## Done when

Tests cover grouping and order, each filter, the empty state, the line event by keyboard, escaping, long text at the minimum window width, and a list of 10,000 messages that renders only visible rows. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Never open `.env`.
