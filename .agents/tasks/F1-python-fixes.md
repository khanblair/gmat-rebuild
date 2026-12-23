# F1: close the ways around the `.py` rule

Fix run. Worker: Haiku.

## Goal

Only the user may write or read `.py` files of the workspace (owner question A13). The direct actions hold.
Three side doors remain (review findings):

1. A run can write a `.py`. `output_is_clean` (`run_check.rs`) accepts any output inside the workspace, so a
   report file named `helper.py`, or a path that climbs into the workspace, gives no finding. Any output whose
   name ends in `.py` (any case) must be a finding that makes the run `external`, including inside the run's
   own output folder.
2. `results.read` and `results.list` (`action_results.rs`): refuse to read `.py`, and leave `.py` out of the
   list.
3. The pre-run check reads `#Include` targets ending in `.py` (`script_facts.rs`, `resolve_include`) and
   reports facts from their text. Treat such an include as unreadable, the way `action_resource.rs` does.
4. `ScriptPane::open` (`crates/app-desktop/src/script_pane.rs`) keeps the previous file's `disk_text` and
   digest while the next file loads. Clear them when a load starts.

## Files you may edit

- `crates/app-core/src/run_check.rs`, `action_results.rs`, `script_facts.rs`
- `crates/app-core/tests/python_edit.rs`
- `crates/app-desktop/src/script_pane.rs`

## Done when

- A test for each of 1, 2 and 3: `.py` output is a finding and the agent's run is not allowed without asking;
  `results.read` of a `.py` is refused and it is not listed; a `.py` include is not parsed.
- Existing tests are not weakened.
- Functions under 60 lines, files under 500 lines (`action_results.rs` and `run_check.rs`: check first).

## Commands you may run

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <file>`. No pipes, no chained commands, no sed,
no python, no cargo, no git.
