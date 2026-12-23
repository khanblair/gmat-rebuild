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

- The two arm64 passes differ in 15 samples, all of them estimation or simulation
  runs that add noise with no seed. In one (DSN range and Doppler over three
  weeks) the noisy numbers are in a data file that the record keeps only as a
  checksum. Python bytecode caches that a sample's own modules leave behind are
  not outputs and are ignored.
- The x86_64 pass differs from arm64 in every sample under an exact comparison,
  in the last digits of floating point values among other things. See Tolerances.

## Our build against the record

Measured on 2026-12-23, arm64 against `arm64-1`, with `--strip-openframes` and
the tolerances, over all 162 samples. Every sample matches except these eight:

- Five need Python, which our build does not include yet: both external force
  model samples, `Ex_IOD`, `Ex_PythonInterface` and
  `Ex_DynamicDisplay_QuaternionPropagation`.
- Three differ only in the checksum of a file whose numbers the record does not
  keep. Compared with the stock files by hand: `Ex_TLE_Propagation` and
  `Ex_SGP4ToHighFidelity` agree to a relative difference of 7e-12, and
  `Ex_Simulate_And_Estimate_OEMPropagator` differs only in creation dates.

The fifteen noisy samples are not judged on numbers.

## Tolerances

`parity compare --tolerances tests/parity/tolerances.json` compares numbers with
the tolerances in that file. Without the option, comparison is exact.

- Two values are equal when `abs(a - b) <= max(abs_tol, rel_tol * max(|a|, |b|))`.
- Each type is recognised by its name in `final_state` (for example
  `EarthMJ2000Eq.X`), or by its column in `ParityState.txt` (columns repeat every 7:
  epoch, X, Y, Z, VX, VY, VZ). Other report numbers are the last rows of every other
  output. Values of unknown type are compared exactly.
- Each type has a tight default `rel_tol` (epoch 1e-11, position 6e-8, velocity
  9e-8, other report numbers 4e-8), set from the largest difference between
  arm64 and x86_64 among the samples that fit it. The absolute floors cover values
  near zero.
- `samples` widens the relative tolerance of one named sample, and only for the
  types it names (for example `"rel_tol": {"velocity": 6e-4}`). Every other type of
  that sample keeps its default. Each entry gives the measured value per type and a
  tolerance just above it. Only types measured above their default are listed. An
  entry above 1e-3, an unknown type name, or a sample not in the records makes the
  compare refuse the file.
- Samples above 1e-3 are findings. They keep no wider limit, so they show as
  differences and must be fixed.
- Fifteen samples differ between the two arm64 passes (unseeded noise). They are
  listed as not repeatable and are not used for the measurement. The fifteenth,
  `Tut_Simulate_DSN_Range_and_Doppler_Data_3_weeks.script`, adds noise with
  `Sim.AddNoise = On` and no seed. A change of their
  numbers or output contents is not a difference: the compare report lists them
  under "not repeatable, numbers not judged". A change of status, solver run
  counts or first error still counts.
- `parity run --strip-openframes` removes the OpenFrames display objects from a copy
  of each mission before the run, because the console build has no OpenFrames
  plugin. Only samples that create these objects are changed. Each stripped sample
  lists its object names as `openframes_stripped` in the record, and `parity compare`
  prints how many samples ran stripped. The records here were made without it.
- A change of status, solver run counts, first error or output set is always a
  difference. An output with a numeric last row is judged by its numbers, so a
  checksum change alone does not count. An output with no numeric last row (text
  without a numeric last line, binary files) is compared by checksum, and a change
  counts as a difference. `GmatLog.txt` is the exception, because status, first
  error and solver counts already cover it. The compare report counts samples that
  passed only by tolerance.
- Known limits:
  - Only the last all-numeric row of a report is in the record. Earlier rows, and a
    final line that has words, are not compared.
  - Report columns have no names in the record, so an epoch column in a report is
    held only to the `other` tolerance. At 4e-8 relative that is about 100 s on an
    A1ModJulian epoch near 3e4 days (about 8,500 s on a Julian date near 2.5e6).
  - Only the first error line is recorded.
