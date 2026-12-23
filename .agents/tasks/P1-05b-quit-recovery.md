# P1-05b: keep unsaved text when the recovery write fails at quit

Worker: Codex gpt-5.6-luna.

## Finding

On an app or system quit that the window cannot stop, `begin_app_quit`
(`crates/app-desktop/src/run_controller_poll.rs` around line 224) writes the unsaved editor text to the
recovery file and only logs if that fails (`script_pane/recovery.rs`). The text is then lost.

## Goal

When the normal recovery location cannot be written, the text goes to a second location that the next
start also looks in, with owner only permissions and no following of links, the same care the first
location gets (read `docs/security.md`). The text is never written to the log.

## Files you may edit

- `crates/app-desktop/src/script_pane/recovery.rs`, `recovery_ui.rs`, and their tests
- `crates/app-desktop/src/run_controller_poll.rs`

## Done when

A test makes the first location unwritable and finds the text offered on the next open.

## Write only

Other workers are writing in this folder at the same time, on other files. Run **no** build or test
command. Edit only your listed files. The lead builds and tests everything after all workers finish and
sends you any failures. If a test needs a new test file, put the file in your folder and give the `mod`
line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (move code into a new file rather than deleting blank lines), functions under 60 lines, at most
5 function arguments.
