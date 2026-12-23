# P4-04a: command summary action

Worker: Claude Code subagent (Haiku).

## Goal

The engine host can send GMAT's command summary (spacecraft state after each command) for a run it
has finished, and `engine-client` can ask for it (`RunHost::command_summaries`, which needs
`LaunchConfig::with_keep_alive_after_end`). Nothing in `app-core` uses it. Add it.

1. A run started by the app keeps its host open after `end` for 10 idle minutes. At most one
   finished host is kept: starting another run, or opening another mission session, closes the
   older one. Dropping the registry closes it, so no host outlives the app. Waiting for a run to
   end must not wait for the idle time.
2. A new action `results.command_summary` (tool `results_command_summary`, risk `read`), with
   `run_id` and optional `coordinate_system` (default `EarthMJ2000Eq`), and paging so one answer
   stays within the size limits the other results actions use. It returns each command's index,
   type and summary text, with truncation flags and the run's outcome.
3. When the host of that run is gone (app restarted, idle time passed, another run since), it says
   so in plain words and tells the caller to run the mission again. It never starts a run.
4. Names pass through to the host only when they are valid GMAT names (letters, digits,
   underscore, 64 at most); refuse others before asking the host.

## Files you may edit

- `crates/app-core/src/run_registry*.rs`
- `crates/app-core/src/action*.rs` and new files in `crates/app-core/src/`
- `crates/app-core/src/lib.rs`
- tests in `crates/app-core/`
- `crates/agent/src/` and `crates/mcp/src/` only where a list or match over actions or tools needs
  the new one (with its tests)

Name in your report any other file that must change (`engine-client` is complete; if it needs a
change, say why).

## Read

`docs/code-standards.md`, `docs/security.md` (processes, permissions), `engine-host/PROTOCOL.md`
(Summary).

## Done when

- A test with a fake run host: the action returns the pages; unknown run, closed host, bad name and
  host refusal each give a clear error.
- A test: a second run closes the first run's kept host.
- A live ignored test on the real engine: run `tests/fixtures/simple.script`, ask for the summary,
  and find a `Propagate` command whose text holds the spacecraft state. Follow how the other live
  tests read `GMAT_HOST` and `GMAT_ENGINE`.
- No source file is over 500 lines and no function over 60 lines.

## Allowed commands

```
cargo test -p app-core -p agent -p mcp
GMAT_HOST="$PWD/build/engine-host/engine-host" GMAT_ENGINE="$PWD/build/engine/gmat" cargo test -p app-core <your live test name> -- --ignored --test-threads=1
cargo clippy -p app-core -p agent -p mcp --all-targets -- -D warnings
cargo fmt -p app-core -p agent -p mcp
sh scripts/check-file-length
```

Run one at a time. File search and reading tools are allowed. Stop only processes you started.
