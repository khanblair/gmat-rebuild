# P5-03 (build): build GMAT's PythonInterface plugin

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first, then `engine-host/README.md`.

## Goal

Five samples fail with our build because `scripts/build-engine` turns Python off (`-DCMAKE_DISABLE_FIND_PACKAGE_Python3=ON`). GMAT R2026a supports Python 3.9 to 3.14 (`third_party/gmat/CMakeLists.txt`, `GMAT_PYTHON3_VERSIONS`). Build the plugin for each supported Python that is already installed with its development files (Homebrew `python@3.x`, or the python.org framework), and keep building without Python when none is. Download nothing and install nothing.

## Do

1. Read `third_party/gmat/CMakeLists.txt` (`_SETPYTHONROOTDIR`), `third_party/gmat/plugins/CMakeLists.txt` near line 323, and the plugin's CMake file (all read only). Find how to point CMake at each installed Python although the build passes `-DCMAKE_IGNORE_PREFIX_PATH=/opt/homebrew`.
2. Change `scripts/build-engine`: detect the installed versions, pass what CMake needs, and print which were built. An existing build folder must reconfigure correctly. A variable (for example `GMAT_PYTHON=off`) turns Python off.
3. Make sure the generated startup file loads the plugin in a way that a Mac without that Python still starts GMAT (read how GMAT treats a plugin that fails to load, in the source), and that the sample Python modules in `userfunctions/python` are found.
4. Add a case to `scripts/test-plugins`: a small mission that calls a Python function that needs only the standard library; skip with a message when no plugin was built.
5. Update `engine-host/README.md`.

## Files you may edit

`scripts/build-engine`, `scripts/test-plugins`, `tests/fixtures/plugins/**`, `engine-host/README.md`.

## Limits and commands

Allowed: `ls`, `cat`, `grep`, `rg`, `wc`, `sh -n` on the scripts you change, `which`, `python3 --version` and `python3.13-config --prefix` style queries. Do not run `scripts/build-engine`, `scripts/test-plugins`, cmake or cargo: another worker is building, and `build/engine` belongs to the lead. Never open `.env`, start no subagents, leave git alone.

## Done when

The scripts pass `sh -n`, and the report says exactly what the lead should run and what output shows that it worked.
