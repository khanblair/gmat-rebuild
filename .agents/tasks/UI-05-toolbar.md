# UI-05: toolbar and status bar

## Goal

Make Run stand out, show the important state where it is easy to see, and keep
the status bar for real state only. Also make the MCP start failure say its
real cause.

Read `docs/superpowers/specs/2026-12-23-ui-redesign-design.md` (sections
"Toolbar and menu bar", "Status bar" and the "Heights" line), `docs/ui-rules.md`
and `docs/code-standards.md`.

## Toolbar

- New, Open and Save become icon buttons with no visible label. Each keeps its
  id (`tb-new`, `tb-open`, `tb-save`), a tooltip with its shortcut and an
  accessibility label.
- Open is a split button: a click on `tb-open` opens the file dialog as today,
  and a narrow chevron button joined to it keeps the id `tb-recent` and opens
  the recent missions menu.
- A divider, then Run as the only filled button, with its word. Pause or Resume
  and Stop are icon buttons with tooltip and accessibility label. Keep the ids
  and every enabled or disabled rule.
- The mission file name and its folder name sit in the middle of the bar,
  escaped for control and direction characters (`toolbar-mission-name`). They
  truncate and never overlap the buttons at 960 px wide.
- The run result (icon, word, run number and duration, as far as `RunStatus`
  has them) sits at the right, before the three panel toggles, which stay last.
- The bar stays 44 px high. The detail strip stays as it is.

## Status bar

- Left: the script sync state, in the same words the Script tab uses today (find
  where that state comes from; do not invent a new one), then real notices and
  runner messages only. Remove the "No mission" filler.
- "Mode: Bypass" in the theme's warning color when Bypass is on, and no mode
  text in any other mode (`sb-permission-mode`).
- Right: "GMAT " followed by the engine version, or "GMAT R2026a" before the
  engine has reported one (`sb-engine-version`), then the processor type:
  `arm64` or `x86_64` (from `std::env::consts::ARCH`, where `aarch64` shows as
  `arm64`).
- Remove "Model: None" and the window tier word. Update the call site if the
  signature changes.

## MCP start failure

Today `SocketOutcome::Failed` drops the error, so the notice always blames
another copy of the app. Carry the error's text in the outcome and show
"MCP clients cannot connect: " followed by that text. When there is no runtime,
say that the app could not start its background runtime.

## Files you may edit

- `crates/app-desktop/src/panels/toolbar.rs`
- `crates/app-desktop/src/panels/status_bar.rs`
- `crates/app-desktop/src/shell.rs` (only the status bar call site; the file is
  near the 500-line limit)
- `crates/app-desktop/src/mcp_wiring.rs` (near the limit too)
- `crates/app-desktop/src/mcp_socket.rs`
- `crates/ui/src/components/run_toolbar.rs`
- Tests: `crates/app-desktop/src/run_toolbar_tests.rs`,
  `mcp_run_window_tests.rs`, `run_live_tests.rs`, `run_fix2_state_tests.rs`,
  `script_gate_tests.rs`, `run_wiring_tests.rs`, `run_test_support.rs`, and
  `crates/ui/tests/keyboard_focus.rs`, `crates/ui/tests/key_activation.rs`

## Tests

Write each new test first and see it fail.

- The bar without a detail strip is `TOOLBAR_HEIGHT` high, and `tb-new`,
  `tb-open` and `tb-save` are square (bounds assertions).
- The mission name is near the middle of a 1280 px window and overlaps no
  button at 960 px wide.
- A name with a direction character stays escaped.
- Status bar: no mode text outside Bypass, the engine label starts with "GMAT ",
  the processor type shows.
- A socket path that is too long shows the real cause ("macOS allows at most").
- Existing tests that read a changed label move to the new label. Delete or
  loosen no test.

## Commands you may run

- `cargo fmt -p ui -p app-desktop`
- `cargo test --offline -p app-desktop -- <name filters for the tests of the files you touched>`
- `cargo test --offline -p ui --test keyboard_focus --test key_activation`
- `cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings`
- `sh scripts/check-file-length`

The owner has limited disk space and asked for small checks only. Never run
`cargo test` without a filter or `--test`, nothing workspace-wide, no
`cargo clean`, no release build. One cargo command at a time. Do not kill any
process; if a test hangs, stop and report it. Do not call the advisor tool.

## Done when

- Toolbar and status bar look as written above, with tooltips and accessibility
  labels on every icon button.
- The MCP notice names the real cause.
- The listed tests pass, clippy is clean for the two crates, and file and
  function length limits hold.
