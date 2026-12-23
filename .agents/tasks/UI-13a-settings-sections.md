# UI-13a: settings sections

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`, except where this brief says otherwise.

## Goal

The General and Permissions sections of the one Settings dialog, as new components. Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Settings and help". Read `crates/app-desktop/src/panels/settings_overlay.rs`, `crates/ui/src/components/permission_rule_list.rs`, `session_allowance_list.rs` and `provider_settings.rs`.

## New files

`crates/ui/src/components/settings_general.rs` and `settings_permissions.rs`

## Do

- General: "Field script names", with the choices Always and On hover, as one segmented control. Keep the element ids and values the overlay uses today.
- Permissions: the saved rules, using `render_permission_rules`, with a way to remove or loosen each as today, and a plain empty state saying what a saved rule is. A broken rules file warning is shown when given. A rule name is data from a file: escape it with the strict escaper in `safe_text.rs` if the existing list does not.
- Each section is a render function that takes its data and callbacks; it holds no state and reads no file.
- Say in your report what the section names and the switch between General, Providers and Permissions need in the dialog.

## Tests

The selected choice is shown as selected, a change calls back once with the new value, removing a rule calls back with that rule, the empty state shows with no rules.

## Rules for this task

This is a write-only task. Another worker is building the app now, and only one build may run at a time.

- Create only the files listed. Edit no existing file. Do not declare the module (`mod.rs`, `main.rs`, `lib.rs`): the lead does that later. Add no file under a `tests/` folder, because cargo would compile it now.
- Run no `cargo` command and no build. Allowed shell commands: `ls`, `cat`, `grep`, `rg`, one at a time, no pipes and no `cd`. Do not call the advisor tool.
- You cannot compile, so check every outside API you call against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`, `gpui-kit-1.1.0`, `gpui-base-1.1.0`) and follow how this repository already uses it. In your report, list each outside API with the file and line that shows its signature.
- Put tests in `#[cfg(test)] mod tests` inside your new file. They run after the lead declares the module.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Simple English in comments, no em-dashes or emoji.
- Never open `.env`. Leave git, `third_party/` and `build/engine/` alone.

End with the report in `AGENTS.md`, plus the public names and types you made and the lines the lead must add to use them.
