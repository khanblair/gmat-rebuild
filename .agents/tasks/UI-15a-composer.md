# UI-15a: chat box and model button

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`, except where this brief says otherwise.

## Goal

The chat box in the style of Claude and Codex, and the model button, as new components. Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Agent panel". Read `crates/ui/src/components/agent_panel.rs`, `agent_panel_rows.rs`, `mode_menu.rs` and `thinking_menu.rs` to see today's input, ids and menus.

## New files

`crates/ui/src/components/composer.rs` and `model_menu.rs`

## Do

- One box with 14 px corners. The text field has no border of its own and grows from 1 to 8 lines. Bottom row: mode, model, effort (passed in as elements), then a round Send button that becomes Stop while the agent runs.
- Return sends. Shift+Return adds a line. Empty or blank text does not send. Keep the element ids the panel uses today for the input, Send and Stop (`agent-stop`).
- Model button: shows the selected provider's model, or "Choose model" when none. Its menu lists only the providers passed in (those with a key) and "Provider settings". An optional token-use line sits at the foot of the menu.
- Use a props struct for each, with callbacks in the style of the existing menus.
- Text on buttons that are only icons gets an accessibility label.

## Tests

Return sends, Shift+Return adds a line, blank does not send, Stop while running, the menu lists what it was given.

## Rules for this task

This is a write-only task. Another worker is building the app now, and only one build may run at a time.

- Create only the files listed. Edit no existing file. Do not declare the module (`mod.rs`, `main.rs`, `lib.rs`): the lead does that later. Add no file under a `tests/` folder, because cargo would compile it now.
- Run no `cargo` command and no build. Allowed shell commands: `ls`, `cat`, `grep`, `rg`, one at a time, no pipes and no `cd`. Do not call the advisor tool.
- You cannot compile, so check every outside API you call against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`, `gpui-kit-1.1.0`, `gpui-base-1.1.0`) and follow how this repository already uses it. In your report, list each outside API with the file and line that shows its signature.
- Put tests in `#[cfg(test)] mod tests` inside your new file. They run after the lead declares the module.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Simple English in comments, no em-dashes or emoji.
- Never open `.env`. Leave git, `third_party/` and `build/engine/` alone.

End with the report in `AGENTS.md`, plus the public names and types you made and the lines the lead must add to use them.
