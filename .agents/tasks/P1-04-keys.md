# P1-04 keyboard: Tab must reach every control

Model: Haiku subagent. The lead reviews and commits.

## Goal

P1-04 is done only when every control works by keyboard. A known GPUI behaviour in this project: when an element uses `track_focus`, `tab_stop(true)` must be set on the focus handle itself; the element-level `.tab_stop(true)` does not apply. Several controls in `crates/ui` create a handle with `cx.focus_handle()` and set the tab stop on the element, so Tab probably skips them.

Candidates, to confirm with a test first: `agent_panel.rs`, `provider_settings.rs`, `mode_menu.rs`, `diff_view.rs`, `message_list.rs`. Check the rest of `crates/ui/src` for the same pattern.

## Files you may edit

- `crates/ui/src/`
- `crates/ui/tests/`

No `Cargo.toml` change and no new dependency. Do not edit other crates. `crates/viz` shows the working pattern (read it, do not edit it).

## Read

`AGENTS.md` (Workers section), `docs/code-standards.md`, `docs/ui-rules.md` (keyboard and focus), `docs/ui-registry.md`.

## Done when

- For each control, a window test inside `Root` presses Tab and Shift+Tab and shows the control receives focus. Run each test before the fix and report which failed.
- Enter or Space on a focused button does what a click does, tested.
- A focused control shows a visible focus style.
- Controls that are hidden or disabled are not Tab stops.
- `cargo test -p ui --offline`, `cargo clippy -p ui --all-targets --offline -- -D warnings` and `cargo fmt -p ui -- --check` pass. Every file has at most 500 lines.

## Allowed shell commands

`cargo`, `rg`, `ls`. One command per call, with no pipes, `&&` or redirects. Edit files with the file tools.
