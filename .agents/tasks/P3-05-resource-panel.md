# P3-05: script names setting and unsaved values

Worker: Haiku.

## Goal

1. A user setting "Field script names": `always` (default, as now) or `on hover`. Saved with the app's other
   settings and shown in the settings overlay.
2. In the resource panel, when the user has typed a value but not applied it and selects another resource, ask:
   Apply, Discard or Cancel (Cancel keeps the current resource and the typed text). Same prompt for anything
   else that would drop the typed values (closing or reloading the mission). Read `docs/ui-rules.md`.

## Files you may edit

- `crates/ui/src/components/resource_panel.rs`, `resource_panel/`, `resource_sections.rs`
- `crates/app-desktop/src/resource_book.rs`, `resource_events.rs`, `resource_events/`, `resource_ops.rs`,
  `resource_tests.rs`, `panels/settings_overlay.rs`, `shell.rs`, `shell_provider_settings.rs`, a new
  `ui_settings.rs`

## Done when

- Window or model tests for: each setting value, and Apply, Discard and Cancel.

## Rules for this run

Write code and tests only. Do not run cargo, cmake, or any build or test: the lead builds and runs them.
Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or chained commands. Edit only the files listed.
The files already hold working code: read before you change. Files stay under 500 lines, functions under 60
lines and at most 5 arguments. Simple English in code and comments, no em-dashes or emoji.
If you add a module to `app-desktop` or `app-core`, do not edit `main.rs` or `lib.rs` unless listed: report the
`mod` line the lead must add. End with the report format in AGENTS.md, and list what you could not be sure compiles.
