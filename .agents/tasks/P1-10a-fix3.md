# Task P1-10a fix 3: close the remaining gaps against the spec

Worker: fix run on the pre-run check in `engine-host`.

## Files you may edit

`engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`, the link line in `scripts/build-engine-host`, `scripts/engine_host_tests/**`, `tests/fixtures/check-*`. Every file 500 lines or fewer. `third_party/` and `build/engine/` stay unchanged. Other workers are editing `crates/`.

## Fix (requirements from `.agents/tasks/P1-10a-fix.md`)

1. Item 5: every external force model object is reported as a Python call, whether or not any file field on it is set.
2. Item 10: object inspection and command inspection share one depth limit, so it holds across both.
3. The `FunctionPath` listing in `check.cpp` matches the same lines as the reader in `check_host.cpp`, not only lines that start with it.
4. Item 2: its test passes even when the mission fails to load, so it proves nothing. Make the fixture load, and assert that the call is listed.

## Done when

Each item has a test that fails without the fix. Earlier tests pass and none is removed or weakened.

## Checks

`sh scripts/build-engine-host build/engine` with no warnings, then `sh scripts/test-engine-host build/engine`. Allowed commands: those two, `ls`, `cat`, `grep`, `rg`, and no others. Never open `.env`.
