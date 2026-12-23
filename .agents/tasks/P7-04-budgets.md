# P7-04: measure the run and editor performance budgets

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then "Performance budgets" in `docs/architecture.md`.

## Goal

"Every budget in `architecture.md` met or changed with a reason." Measure the ones that need no screen, and write the measurement so it can be repeated. Do not open the app window: nobody is at the machine and timing with a window needs the owner.

1. **Run start** (budget 500 ms: click to engine running) and **run time** (at most 10 percent slower than `GmatConsole`). Write `scripts/measure-run` (a shell or `python3` script, no new dependency): for about ten samples that run from a few seconds to a minute (pick from the stock samples that complete, under `build/engine/gmat/samples`, without OpenFrames objects), time `build/engine/gmat/bin/GmatConsole --run` and `target/release/app-cli run` with the engine host, several times each, alternating, and report the median of each, the overhead, and the time to engine start from the run record. Run each in a temporary copy so `build/engine` does not change (the parity tool in `scripts/parity_tool/run.py` shows how to clone the engine).
2. **Editor** (16.7 ms keystroke on 10,000 lines): time the editor model's insert, delete and line lookup on a 10,000-line script in a release build, as an ignored test in `crates/ui/src/components/script_editor_model_tests.rs` or a new test file. Say clearly that it times the model only, not drawing.

## Files you may edit

`scripts/measure-run` (new), `crates/ui/src/components/script_editor_perf_tests.rs` (new), `crates/ui/src/components/script_editor_model.rs` only to add the test module line.

## Limits and commands

500 lines per source file, 60 lines per function. Allowed: `cargo build --release -p app-cli`, `cargo test --release -p ui -- --ignored <name>`, `cargo clippy -p ui --all-targets -- -D warnings`, `cargo fmt -p ui`, `sh scripts/measure-run`, `ls`, `cat`, `grep`, `rg`, `wc`. One cargo command or measurement at a time, and nothing else running while you measure. Use the Edit and Write tools for edits. Never open `.env`, leave `third_party` and `build/engine` unchanged, start no subagents, leave git alone.

## Done when

The report gives the measured numbers for run start, run overhead per sample and the editor model, against each budget, with how to repeat them.
