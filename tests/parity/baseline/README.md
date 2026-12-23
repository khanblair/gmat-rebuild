# Stock GMAT R2026a baseline

Records of every stock sample run with NASA's own R2026a Mac package, made by the
`Stock baseline` workflow (`scripts/parity run` and `record`) on 2026-12-23 on a
GitHub `macos-26` runner. Sample files and GMAT are NASA's, under Apache 2.0.

| File | Run |
| --- | --- |
| `arm64-1.json` | first arm64 pass |
| `arm64-2.json` | second arm64 pass |
| `x86_64-1.json` | x86_64 pass under Rosetta |

## Counts (first arm64 pass, 162 samples)

| Status | Samples |
| --- | --- |
| completed | 131 |
| load error | 29 |
| run error | 2 |

## What differs

- The two arm64 passes differ in 19 samples. Fourteen change numbers, all of them
  estimation or simulation runs that add noise with no seed. Five change output
  text only (`ExternalForceModel` twice, `IOD`, `PythonInterface`, DSN three weeks).
- The x86_64 pass differs from arm64 in every sample under an exact comparison,
  in the last digits of floating point values among other things. Tolerances are
  task P0-08.
