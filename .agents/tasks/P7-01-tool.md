# P7-01 (tool): compare our build with the stock record

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

## Goal

We ran every sample with our own engine build and compared with `tests/parity/baseline/arm64-1.json`. Two faults of the tool hide the result.

1. Our console build has no `OpenFramesInterface` plugin, so 58 samples that create OpenFrames display objects fail to load. They are display only and change no number. (The app's engine host defines these types itself; the console does not.)
2. `parity compare --tolerances` checks the `not_repeatable` list of the tolerance file but still reports those samples' numbers as differences, although their numbers differ between two runs of stock GMAT too.

## Do

1. `parity run --strip-openframes`: before the run, remove from the copy of the mission (never the original) the OpenFrames display objects: `Create` lines of `OpenFramesInterface`, `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask` (several names may follow one `Create`), the lines that set their fields (`Name.Field = ...`, with or without `GMAT`), and their names in `Toggle`, `PenUp`, `PenDown`, `ClearPlot` and `MarkPoint` commands (drop the command when no name is left). Other lines stay byte for byte. Include scripts pulled in with `#Include` only if the samples need it (check, and say so). `scripts/smoke-engine` shows a simpler version for one sample. The run record must say that objects were stripped, per sample, and `parity compare` must print how many samples ran with them stripped. Samples without these objects are not touched.
2. `parity compare`: for a sample on the `not_repeatable` list, a difference in status, solver message, solver run counts or first error is still a difference. A difference only in numbers or output contents is not counted as one: list those samples under their own heading, "not repeatable, numbers not judged", with the count in the totals.
3. Add cases for both to `scripts/test-parity`.
4. Add two or three lines to the "Tolerances" section of `tests/parity/baseline/README.md`.

Before writing step 1, check with `grep` which forms these objects take in `third_party/gmat-mac/samples` (read only).

## Files you may edit

`scripts/parity_tool/**`, `scripts/test-parity`, `scripts/parity`, `tests/parity/baseline/README.md`.

## Limits and commands

500 lines per source file, 60 lines per function, at most 5 arguments. No new dependency. Allowed: `ls`, `cat`, `grep`, `rg`, `wc`, `sh scripts/test-parity`, `sh scripts/parity compare` on stored records, `python3 -I` on your own throwaway script in your temporary folder. Do not run cargo or a sample run with the engine. Do not change `third_party`. Never open `.env`, start no subagents, leave git alone.

## Done when

`sh scripts/test-parity` passes with the new cases.
