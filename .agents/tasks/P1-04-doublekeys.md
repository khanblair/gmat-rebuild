# P1-04 Enter and Space act once

Model: Haiku subagent. The lead reviews and commits.

## Goal

gpui already sends a click to a focused element on Enter and Space. A control that also has its own key handler for those keys and an `on_click` acts twice: a toggle looks dead, an event is sent twice. This was proven in two new components. Check every other place.

## Places to check

- `crates/viz/src/`: `view.rs`, `plot_common.rs`, `playback_chrome.rs`, `orbit_chrome.rs`
- `crates/ui/src/components/`: `output_tree.rs`, `message_list.rs`, `mode_menu.rs`, `tool_call_row.rs`, `mission_tree_keys.rs`, `approval_card.rs`, `resource_tree_keys.rs`, `provider_settings.rs`
- Anything else `rg` finds that handles "enter" or "space".

Do not touch `crates/viz/src/view_area.rs` or its test: another agent has them.

## Files you may edit

`crates/ui/src/`, `crates/ui/tests/`, `crates/viz/src/`, `crates/viz/tests/`. No `Cargo.toml` change.

## Behaviour

- For each place: first write a window test (inside `Root`) that presses the real key on the focused control and counts what happens (events emitted, or the state after one press). Keep the tests where a key already acted once.
- Fix only the places a test shows acting twice (or not at all). Pointer, Enter and Space must each act exactly once. Do not remove a key handler that does something `on_click` does not (arrow keys, rows that are not clickable).

## Done when

- Your report lists every place with the result: acted once, or twice and fixed.
- `cargo test -j 4 -p ui -p viz --offline -- --test-threads=4`, `cargo clippy -j 4 -p ui -p viz --all-targets --offline -- -D warnings` and `cargo fmt -p ui -p viz -- --check` pass. Every file has at most 500 lines.

## Allowed shell commands

`cargo`, `rg`, `ls`. One command per call, with no pipes, `&&`, `cd` or redirects. Edit files with the file tools. Never touch `.agents/`.

Only one build or test may run on this machine. Run cargo in the foreground, always with `-j 4`, tests with `-- --test-threads=4`, and never start one before the last has exited.
