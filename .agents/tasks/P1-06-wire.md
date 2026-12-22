# Task P1-06: output tree and report viewer on real runs

## Goal

The window's output tree lists the workspace's runs and their report files, and opening one shows it in the report viewer. Today the tree says "No runs yet".

## Files you may edit

`crates/app-desktop/src/**`, `crates/ui/src/**`. `shell.rs` is near 500 lines: put new logic in its own module. No new dependencies.

## Read

`docs/product-scope.md` (F4), `docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md`; `crates/app-core/src/{action_types,action_results,action_results_types,actions}.rs` (`run.list`, `results.list`, `results.read`); `crates/ui/src/components/{output_tree,output_model,report_viewer,report_parser}.rs`; `crates/app-desktop/src/{run_controller*,run_stop_wait,shell}.rs`, `output_tests.rs`, `run_test_support.rs`.

## Work

- After a mission opens, and after each run ends, fill the tree from `run.list` and `results.list` through the same `ActionSession`, off the interface thread.
- Selecting a report reads it with `results.read`, bounded (at most 2 MiB); say when it is cut. Text from files is shown as plain text.
- A stale result (mission switched, other report selected since) never updates the window.
- Keyboard: the tree and viewer work without a mouse.
- Loading, empty and error states for tree and viewer.

## Done when

Window tests with a fake launcher that writes report files into the run's output folder cover: runs listed after a run ends; a report opens with its values; a large report is cut and says so; a mission switch replaces the list and drops a late read; a read error is shown. Earlier tests pass.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`.

## Rules

- Follow the Workers section of `AGENTS.md`. Every file 500 lines or fewer. No change to any `Cargo.toml` or `Cargo.lock`, `docs/`, `.github/`.
- Shell commands you may run: `cargo`, `ls`, `cat`, `grep`, `rg` (plus any this brief adds), one per call, no pipes, redirects, `cd` or chaining. Prefer the Read and Grep tools. Never read the terminal or the screen. Never open `.env`.
- Other workers are editing other crates now. If a build fails in a file outside your list, wait and retry, then report it. Do not edit it.
- Do not weaken or delete an existing test.
