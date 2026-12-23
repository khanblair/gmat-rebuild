# UI-08: document tab model

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`, except where this brief says otherwise.

## Goal

A plain model of the one row of document tabs in the work area. No window code. Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Work area". Read `crates/app-desktop/src/panels/work_area.rs` and `script_tabs.rs` to see what is open today.

## New file

`crates/app-desktop/src/documents.rs` (move tests to `documents_tests.rs` beside it, declared from it with `#[cfg(test)] #[path]`, if it nears 500 lines).

## Do

- Kinds: script, resource form, command summary, plot, report. A tab is identified by kind and a string key (path, resource name, command, plot or report name) and has a title, stored raw.
- `open` adds a tab at the end and focuses it; opening an open one only focuses it and keeps the order.
- `close` focuses the right neighbour, else the left, else none. A tab marked unsaved is not closed: `close` says it needs a confirmation, and a separate call closes it anyway.
- Two groups from a window width of 1600 px: scripts and resource forms left; command summaries, plots and reports right. Below that, one group. Widening or narrowing keeps every tab and the focused one.
- Rename and remove by key, for a renamed or deleted resource.

## Tests

The model alone: each rule above, closing the last tab, reopening, and two resources with the same title and different keys.

## Rules for this task

This is a write-only task. Another worker is building the app now, and only one build may run at a time.

- Create only the files listed. Edit no existing file. Do not declare the module (`mod.rs`, `main.rs`, `lib.rs`): the lead does that later. Add no file under a `tests/` folder, because cargo would compile it now.
- Run no `cargo` command and no build. Allowed shell commands: `ls`, `cat`, `grep`, `rg`, one at a time, no pipes and no `cd`. Do not call the advisor tool.
- You cannot compile, so check every outside API you call against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`, `gpui-kit-1.1.0`, `gpui-base-1.1.0`) and follow how this repository already uses it. In your report, list each outside API with the file and line that shows its signature.
- Put tests in `#[cfg(test)] mod tests` inside your new file. They run after the lead declares the module.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Simple English in comments, no em-dashes or emoji.
- Never open `.env`. Leave git, `third_party/` and `build/engine/` alone.

End with the report in `AGENTS.md`, plus the public names and types you made and the lines the lead must add to use them.
