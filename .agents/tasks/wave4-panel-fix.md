# Fix run: review findings on the resource panel and engine catalog

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

This run writes code only. Another worker is building right now, so run no `cargo` command at all. The lead compiles and tests afterwards. Read the types you call carefully so the code compiles the first time.

## Findings to fix (crates/app-desktop/src/resource_events.rs unless named)

1. A form left over from the previous mission can write into the new one. `resource_mission_changed` does not clear or disable the panel's form, and `resource_write` takes the mission from the currently open one. Pressing Apply before the new detail read lands writes the old form's edits to the same-named resource in the new mission. Cause to fix: clear the form and selection when the mission changes, and refuse a write whose form was loaded for another mission.
2. `resource_mission_changed` resets the catalog state but leaves `catalog_task` set, so `resource_catalog_start` returns early for the new mission and `apply_catalog` later stores the old session's answer. Drop the task on a mission change and check a generation in `apply_catalog`, the way `apply_list` and `apply_detail` do.
3. A late catalog answer calls `resource_load_detail`, and `apply_detail` replaces the form, which throws away text the user typed and has not applied. When the form holds unapplied edits, do not replace it from a catalog answer.
4. `crates/app-desktop/src/resource_catalog.rs` shows the first assignment of a repeated field, while `crates/app-core/src/script_resource_edit.rs` writes the last one, which is the one GMAT applies. Show the last one, and do not list the same field name twice.
5. `crates/engine-client/src/describe.rs` adds `frame.skipped_fields` (a u64 from the host) with `+=`. Use `saturating_add`.

Add a test for each of 1 to 4 in `crates/app-desktop/src/resource_tests.rs` or `resource_catalog_tests.rs`, following how the tests there drive the window and the fake catalog source.

## Files you may edit

- `crates/app-desktop/src/resource_events.rs`, `resource_book.rs`, `resource_ops.rs`, `resource_catalog.rs`, `resource_tests.rs`, `resource_catalog_tests.rs`
- `crates/ui/src/components/resource_panel.rs` and `resource_form_model.rs`, only if the panel needs a new method (for example to ask whether it has unapplied edits, or to clear the form)
- `crates/engine-client/src/describe.rs`

Do not edit `crates/app-core`.

## Limits and commands

500 lines per file, 60 lines per function, at most 5 arguments per function. Allowed commands: `ls`, `cat`, `grep`, `rg`, `rustfmt --edition 2024 --check <file>`. Nothing that builds.

## Done when

Each finding is fixed with its test written, and the files are formatted and within the limits.

End with the report format from `AGENTS.md`, and say what you could not check without a build.
