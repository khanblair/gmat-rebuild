# Three small gaps: resource clone, a named missing Python, help on every panel

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `docs/ui-rules.md`.

## Do

1. **Clone (P3-03).** The resource tree can add, rename and delete but not clone. `resource.add` in `app-core` already takes `clone_from` (check what it copies: a clone must have every field of the source, so it behaves the same; fix that if it copies less). Add "Clone" to the resource tree's actions (mouse and keyboard, like the others), with a free default name, through the same audited write path with undo.
2. **Missing Python named (P5-03).** When a mission calls Python (`Python.Module.function`) and the engine cannot run it, the user must be told that Python is missing, not only GMAT's `cannot create a Command type "CallPythonFunction"`. Add a plain sentence to the run's reason or the load error shown to the user and the agent: which Python versions work (3.9 to 3.14), and that the engine must be built with it (`scripts/build-engine`). Keep GMAT's own message. Cover both a load error and a plugin that fails to load on this Mac.
3. **Help on every panel (P3-04).** "Every panel opens its help page." Today the resource and command panels have a Help button. Give the script, output, messages, plot and agent panels one too, each opening the GMAT help page that fits best (check the page exists in `build/engine/gmat/docs/help/html`, read only), and `index` where GMAT has none.

## Files you may edit

`crates/app-core/src/**`, `crates/app-core/tests/**`, `crates/ui/src/**`, `crates/app-desktop/src/**`.

## Limits and commands

500 lines per source file, 60 lines per function, at most 5 arguments. No new dependency, no weakened test. Window tests that start threads need `cx.executor().allow_parking()`. Allowed: `cargo test -p app-core`, `cargo test -p ui`, `cargo test -p app-desktop`, `cargo test -p agent`, `cargo test -p mcp`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt`, `sh scripts/check-file-length`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command at a time. Use the Edit and Write tools for edits, never a script or heredoc. Never open `.env`, leave `third_party` and `build/engine` unchanged, start no subagents, leave git alone.

## Done when

Each item has a test (window test for clone and one help button; unit test for the Python sentence), and tests, clippy, format and file length pass.
