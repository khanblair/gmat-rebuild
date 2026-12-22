# Task P1-04 fix: lead review of the main window

Worker: agy (fix run).

## Files you may edit

`crates/app-desktop/src/**`, `crates/app-desktop/tests/**`, `crates/ui/src/**`.

## Findings

1. `shell.rs` adds and removes panels from the resizable splits. The split keeps sizes by position (`gpui-base` `resizable/mod.rs`, `sync_panels_count`), so hiding the left panel hands its size to the work area, and the last panel's state is dropped. Always add every panel and hide with `resizable_panel().visible(..)`, which keeps the slot. The same applies to the messages panel in the vertical split.
2. The agent overlay in the compact tier does not block the mouse, so a click on the scrim or the panel also reaches the controls underneath. Add `occlude()` where needed.

## Done when

- A headless window test (`gpui-kit` has the `test-support` feature in this crate's dev-dependencies) hides and shows the left panel and the messages panel, and checks the panel widths and heights come back. Write it before the change and say in your report whether it failed. If a headless test cannot be made to work, say why and do not fake one.
- A test or a short explanation shows that a click on the overlay no longer reaches what is under it.

## Check

`cargo test -p app-desktop -p ui --offline`, `cargo fmt -p app-desktop -p ui --check`, `cargo clippy -p app-desktop -p ui --all-targets --offline -- -D warnings`.

## Rules for this run

- Read `AGENTS.md` (Workers section). Every file stays at 500 lines or fewer.
- Allowed commands: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head`, `find`, pipes or chained commands. Read files outside the project folder only with `cat`, `grep` or `rg`.
- Other workers are editing other crates now. `cargo` may wait for the build lock: let it wait. A failure outside your files is theirs: report it and leave it.
- `Cargo.toml` files and `Cargo.lock` belong to the lead.
