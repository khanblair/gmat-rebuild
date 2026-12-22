# Task P1-10a fix 2: pre-run check

Worker: second fix run. The check is in `engine-host`. Fix the cause of each finding in the existing code.

## Files you may edit

`engine-host/*.cpp`, `engine-host/*.hpp`, `engine-host/PROTOCOL.md`, the link line in `scripts/build-engine-host`, `scripts/engine_host_tests/**`, `tests/fixtures/check-*`. Every file 500 lines or fewer (`check.cpp` is at 500, so move code out before you add any). `third_party/` and `build/engine/` stay unchanged. Another worker is editing `crates/app-core`.

## Findings (confirmed)

1. **File reads are hidden.** `check_objects.cpp` only takes parameters of `Gmat::FILENAME_TYPE`. Many file names are `STRING_TYPE`: `SolarSystem.SPKFilename`, `LSKFilename`, `PCKFilename`, `DEFilename` (`solarsys/SolarSystem.cpp` around line 96), `EopFileName` (`solarsys/Planet.cpp`), `CSSISpaceWeatherFile` and `InputFile` (`forcemodel/DragForce.cpp`), `CSSIFileName` and `schattenFileName` (`solarsys/AtmosphereModel.cpp`). Report them too. Also check that the solar system object itself and the force model's owned objects are inspected: it may not be in the configured object map (ask the Moderator for the one in use). Values left at GMAT's default must not appear: a clean mission still reports empty lists.
2. **The check can hang before its guard runs.** `safe_sources` in `check_host.cpp` reads only the mission file, so `#Include '/dev/zero'`, an include of a FIFO, or an included file with `FunctionPath = '/dev/zero'` is opened by GMAT. Follow quoted `#Include` lines (and `FunctionPath` lines in every file reached) with a visited set and caps on count and depth, and refuse with `load-error` anything that is not a regular file of 1 MiB or less.
3. **An empty engine folder path hides every input file** (`check.cpp`, the `rfind(engine_directory_ + "/")` test). Treat an empty engine folder as "not inside".

## Done when

Tests in `scripts/engine_host_tests/checks.py` that would fail without the fix: a mission setting `SolarSystem.SPKFilename` (or `Earth.EopFileName`) to a file outside the engine folder is listed or ends `load-error`, never clean; an include of `/dev/zero` and of an included `FunctionPath = '/dev/zero'` end `load-error` quickly. The clean and plot checks still report empty lists. Earlier tests pass and none is removed or weakened.

## Checks

`sh scripts/build-engine-host build/engine` with no warnings, then `sh scripts/test-engine-host build/engine`. Allowed commands: those two, `ls`, `cat`, `grep`, `rg`. Never open `.env`.
