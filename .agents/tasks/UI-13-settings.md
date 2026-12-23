# UI-13: one Settings dialog with three sections

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` ("Settings and help"), `docs/ui-rules.md`, `docs/security.md`
(permissions) and `docs/code-standards.md`.

## What to build

- One Settings dialog (Cmd+comma) with sections General (field script names:
  Always or On hover), Providers, and Permissions (the saved rules, each with a
  way to remove or loosen it as today). Everything is inside the dialog surface;
  today the "Field script names" buttons float outside it.
- Two section files already exist and have never been compiled:
  `crates/ui/src/components/settings_general.rs` and `settings_permissions.rs`.
  Check them against the outside sources, fix them, declare them and use them.
- "Provider Settings..." in the Agent menu keeps opening the dialog, on Providers.
- Leave the "Saved rules" button in the agent panel; another task removes it.

## Files you may edit

- `crates/ui/src/components/settings_general.rs`, `settings_permissions.rs`,
  `provider_settings.rs`, `provider_settings_entry.rs`, `provider_settings_rows.rs`,
  `permission_rule_list.rs`, `mod.rs`
- `crates/app-desktop/src/panels/settings_overlay.rs`, `shell.rs` (485 lines: add a
  new module if it would pass 500), `shell_provider_settings.rs`,
  `provider_settings_wiring.rs`, `ui_settings.rs`, `resource_book.rs`, and the
  tests of these files; a new `settings_dialog_tests.rs` with its `mod` line

If another file must change (for example `app_menu.rs` or `shell_actions.rs`,
which another worker owns), say so in your report instead.

## Tests

Every control of each section is inside the dialog's bounds, switching section
works from the keyboard, and removing a rule removes it.

## Rules: several workers are writing at once

- Edit only the files listed. Other workers are editing other files in this
  folder right now. In `crates/ui/src/components/mod.rs` and the app's `mod`
  declarations, add or change only your own lines, with a small Edit.
- Run no `cargo` command, no `rustfmt` and no build. The lead compiles, formats
  and tests your work afterwards, one build at a time. Allowed shell commands:
  `rg` and `ls`, one at a time, no pipes. Read and edit with your Read, Edit and
  Write tools. Do not kill any process. Do not call the advisor tool.
- You cannot compile, so write with care: check every outside API you call
  against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`,
  `gpui-kit-1.1.0`, `gpui-base-1.1.0`; search them with `rg`) and follow how this
  repository already uses it. Keep imports and types exact.
- Still write the tests first, as code. The lead runs them.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Text from
  the engine, files and the model stays escaped for control and direction
  characters. No test is deleted or loosened because a control moved. An element
  keeps its id when its label becomes an icon. Every layout change has a bounds
  assertion (`window.find(id).bounds()`).

End with the report in `AGENTS.md`, plus the outside APIs you used with the file
and line that shows each signature.
