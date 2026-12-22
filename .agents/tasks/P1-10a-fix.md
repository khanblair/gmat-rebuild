# Task P1-10a fix: review findings on the pre-run check

Worker: fix run (Codex `gpt-6-sol`). The first delivery is in `engine-host`. Fix the cause of each finding below.

## Files you may edit

`engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`, the link line in `scripts/build-engine-host`, `scripts/engine_host_tests/**`, `tests/fixtures/**`. Every file 500 lines or fewer, so split `check.cpp` as needed. `third_party/` and `build/engine/` stay unchanged. Other workers are editing `crates/ui` and `crates/app-desktop`.

## The rule

The check must never report a mission as clean when it could reach something the check did not see. Take facts from GMAT's own loaded objects and commands where GMAT exposes them; text matching is only a backstop. When something cannot be determined, add an `unknown` entry.

## Findings

1. Command inspection walks children and records nothing. Inspect each command: `Save`, `Write`, `Report`, the Python, MATLAB and GMAT function calls, and every other command that writes, reads or calls outside.
2. `Python.module.function(...)`, the form GMAT's samples use, is not found.
3. A function created in one file and called in another is not found.
4. `#Include` of a `String` variable is not followed, so a whole file is hidden (`ScriptInterpreter.cpp` around line 3200).
5. `ForceModel.External` (`ExternalForceModelPlugin`) calls Python and is not reported.
6. File fields on resources other than subscribers are missed, for example `SolarSystem.SPKFilename`, and locators that write under a default name. Report reads and writes, and mark paths inside the engine's own folder so the app can ignore them.
7. Paths are only normalised. `docs/security.md` requires symbolic links to be resolved before a path is reported.
8. A plot with no filename is reported as an unknown output, so ordinary missions never come out clean. Only things that write a file count.
9. Scanned files have no type or size limit, so `FunctionPath = '/dev/zero'` hangs the check. Regular files only, with size and count caps, and an `unknown` entry when refused.
10. Command recursion has no depth limit. Cap it and add an `unknown` entry.
11. `docs/security.md` also asks for the needed plugins. List them if GMAT exposes which plugin provides a type or command; otherwise say in `PROTOCOL.md` that the check cannot.
12. Separate engine gap: when the app's end of the socket closes, the host waits for the mission to finish (`host.cpp`, `wait_for_mission`). It must stop the mission and exit within a bounded time.

## Done when

A test for each finding that would fail without the fix (where a plugin is missing from this build, a test that the mission ends `load-error` or is listed). A clean mission with an orbit view and an XY plot reports empty lists. Earlier tests pass and none is removed or weakened.

## Checks

`sh scripts/build-engine-host build/engine` with no warnings, then `sh scripts/test-engine-host build/engine`. Never open `.env`.
