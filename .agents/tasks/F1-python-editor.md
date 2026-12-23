# F1: open and save `.py` files in the Script tab (user only)

Worker: Haiku.

## Goal

The owner can open, edit and save a `.py` file of the workspace in the Script tab. The agent and MCP clients
cannot read or write `.py` files (owner question A13, default until answered).

1. `app-core`: `script.read` and `script.edit` accept `.py` when the actor is `User`, on both the direct and the
   approval path. Every other actor and every other action keeps `.script` and `.gmf` only. The path rules
   (inside the workspace, no reserved folder, no link out, size limit, undo step, audit line) stay the same.
   `edit.undo` must not let another caller undo the user's `.py` edit (it already refuses user steps; add a test).
2. `app-desktop`: choosing a `.py` row in the Files list opens it in the Script tab, through the same
   unsaved-text gate as a mission file. The open mission does not change, and Run still runs the mission.
   With no mission open, or when the file is outside the session's workspace, show a notice that says what to do.
   Save (toolbar and tab) saves the file shown. GMAT completion and load-error marks do not apply to `.py`.
   Choosing the mission's own file shows the mission script again. A mission write (resource or tree edit)
   does not replace a `.py` file that has unsaved text.

## Files you may edit

- `crates/app-core/src/action_fs.rs`, `action_dispatch.rs`, `actions.rs`, `action_user_write.rs`
- `crates/app-core/tests/python_edit.rs` (new)
- `crates/app-desktop/src/workspace_actions.rs`, `workspace_files.rs`, `workspace_files_tests.rs`,
  `script_wiring.rs`, `script_pane.rs`, `script_pane/*.rs`, `script_gate.rs`, `script_completion.rs`

If another file must change, say so in your report. `action_dispatch.rs` is at 495 lines and no source file may
pass 500: put new logic in `action_fs.rs`.

## Read first

`docs/security.md` (file handling), `docs/code-standards.md`.

## Done when

- A test: the user reads and edits a `.py` file; the agent and MCP handles are refused for both, in every mode.
- A test: a `.py` path that is a link to a file outside the workspace is refused for the user.
- A test: `mission.open` and `run.start` still refuse a `.py` path.
- A window test: choosing a `.py` row shows its text, and saving writes it.
- Functions under 60 lines, at most 5 arguments, files under 500 lines.

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
