# P1-05: load errors and completion in the script editor

Worker: Claude Code subagent (Haiku).

## Goal

The script editor widget (`crates/ui/src/components/script_editor.rs`) already has `set_diagnostics`
and `set_completion_source`, and nothing in the app calls them. Feed both.

1. Load errors on the line. When a run of the mission shown in the editor ends with load errors
   (`RunRecord.load_errors` in `crates/app-core/src/runs.rs`: a message and line numbers), show
   each one on its line in the editor.
   - Show them only when the text in the editor is the text that ran.
   - Clear them when the text changes, when another file is opened, and when a later run of this
     mission has no load errors.
   - A line may belong to an `#Include` file. GMAT messages often quote the line, for example
     `in line:    " 102: GSFC.HorizonMaskFileName = '...';"`. When a message quotes `N: text`,
     mark line N only if line N of the editor holds that text. When it quotes nothing, mark the
     listed lines that exist.
2. Completion from the engine. Give the editor the names it may offer: resource type names after
   `Create`, and field names after `Name.` for the resources in the script, taken from the
   engine's describe catalog (`crates/app-desktop/src/resource_catalog.rs`, `CatalogState`).
   - Reuse the catalog the resource panel already asks for. Ask for it when a mission opens if no
     one has asked yet. Never start an engine call on a keystroke.
   - Without a catalog, offer nothing.
   - Update the names when resources are added, renamed or removed and the mission is read again.

## Files you may edit

- `crates/app-desktop/src/script_wiring.rs`
- `crates/app-desktop/src/script_pane.rs` and `crates/app-desktop/src/script_pane/*.rs`
- `crates/app-desktop/src/output_wiring.rs`
- `crates/app-desktop/src/resource_events.rs`
- `crates/app-desktop/src/mission_events.rs`
- `crates/app-desktop/src/shell.rs` and `crates/app-desktop/src/main.rs` (only the lines needed to wire it)
- new files `crates/app-desktop/src/script_diagnostics.rs`, `script_completion.rs` and their test files

Name in your report any other file that must change.

## Read

`docs/code-standards.md`, `docs/ui-rules.md`.

## Done when

- A window test: a run that ends with a load error marks that line in the editor; editing the
  text clears the mark.
- A test: a message quoting a line that does not match the editor gets no mark.
- A window test: with a catalog, the editor completes a resource type after `Create` and a field
  after a resource name; without a catalog it offers nothing.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
cargo test -p app-desktop
cargo clippy -p app-desktop --all-targets -- -D warnings
cargo fmt -p app-desktop
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
