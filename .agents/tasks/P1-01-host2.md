# Task P1-01 host, second part (send after `P1-01-host.md` is delivered)

Worker: agy (fix run). Same rules and files as `.agents/tasks/P1-01-host.md`.

1. GMAT only warns when an `#Include` file cannot be read, then runs without it and reports success (`security.md`, "Rules for the host"). Treat that warning as a load failure: `load-error`, no run. It reads `*** WARNING *** The include file "<name>" was not found on line ...` (`ScriptInterpreter.cpp`, near line 3251).
2. `stop` before `run` sends nothing, so the caller waits for its timeout. Answer it with `end` and status `stopped`, then finish as usual.

Add a test for each.
3. `deleted_plot_case` in `scripts/engine_host_tests/hardening.py` times out. GMAT does not check for a stop while it runs commands inside a `GmatFunction`, so the run ends only when the function returns (24 s here). Do not rely on stop in that case: shorten the propagation in `tests/fixtures/LocalPlot.gmf`, read slowly so points are dropped, let the run complete, and assert `completed` with the dropped count.
4. State in `PROTOCOL.md`: inside a `GmatFunction`, pause and stop take effect only when the function returns, so a caller needs its own stop timeout. Add solver blocks inside functions to the known gap for solver status.

The lead built your last change: no compile errors, and every test except the one above passed. The lead runs the build and tests again.
