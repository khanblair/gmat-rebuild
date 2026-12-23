# F1 and F9: open a folder, and edit GMAT functions and Python files

Worker: Claude Haiku.

## Goal

From `docs/product-scope.md`: F1 "the workspace is a plain folder ... open a folder"; F9 "the app has a
Python editor for user functions". Today the workspace is the open mission's folder and only `.script`
and `.gmf` can be opened.

1. "Open folder" in the toolbar: the user picks a folder, and it becomes the workspace (the rule in
   `check_workspace_root` still applies; say why when it refuses).
2. A Files list of the workspace's `.script`, `.gmf` and `.py` files (bounded depth and count, links not
   followed, hidden folders and `.gmat-rebuild` skipped). Choosing one opens it in the Script tab through
   the same unsaved-text gate as Open. A `.py` or `.gmf` file opens and saves as text; Run is disabled for
   it with the reason.

Read `docs/security.md` (files), `docs/ui-rules.md`, `docs/architecture.md`. If opening a non-mission
file in the Script tab needs changes to app-core's path rules that would let the agent write a new kind of
file, stop and say so instead.

## Files you may edit

`crates/app-desktop/src/` (not `agent_*.rs`), `crates/ui/src/components/` (not the `agent_*` files or
`tool_call_row.rs`), new files in both, and their tests.

## Done when

Tests cover: opening a folder, the file list rules, unsaved text is asked about, and a `.py` file saves.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
