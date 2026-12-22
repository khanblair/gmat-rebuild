# Engine build spike

This spike builds the GMAT R2026a console natively for Apple Silicon. Run
`scripts/fetch-deps` first, then `scripts/build-engine`. The console is at
`build/engine/gmat/bin/GmatConsole` after a successful build. Run
`scripts/smoke-engine` to execute the Hohmann transfer check without a GUI.

## Reproducible inputs

The three downloads are checked by SHA-256 before unpacking. The source is
never built in place. `scripts/build-engine` makes an APFS clone at
`build/engine/gmat-source`, applies patches from `engine-host/patches`, and
keeps all build and install output below `build/engine`.

The Xerces-C 3.2.2 configuration uses Ninja, Release mode, arm64,
macOS 14.5, the minimum CMake policy version 3.5, no network, the macOS
Unicode transcoder, the in-memory message loader, static libraries, and
position-independent code.

The GMAT configuration uses Ninja, Release mode, arm64, macOS 14.5,
`GMAT_INCLUDE_GUI=OFF`, the checked CSPICE N0067 tree, the locally installed
Xerces tree, and disables the Matlab and Python package searches. It does not
disable floating-point contraction. Stock GMAT's arm64 libraries use fused
multiply-add instructions, so keeping contraction enabled is required for
numeric parity with the stock reference. The CSPICE library satisfies GMAT's
macOS Matlab architecture probe. Homebrew paths are ignored so the build does
not link against an incidental local dependency.

## Plugins

The startup file is generated after installation and keeps only plugin lines
whose dylib was installed. This build produces and enables DataInterface, EKF,
EphemPropagator, EventLocator, ExtraPropagators, Formation, GmatEstimation,
GmatFunction, Msise00, NewParameters, PolyhedronGravity,
ProductionPropagators, SaveCommand, ScriptTools, Station, ThrustFile,
YukonOptimizer and TLEPropagator. ExtraPropagators, PolyhedronGravity and
SaveCommand are added when their dylibs are installed so the generated startup
file matches the stock package.

The CInterface, DataCallback and GeometricMeasurement
plugins remain disabled by the source defaults. ExternalForceModel and
PythonInterface are left out because no supported Python runtime is present.
MatlabInterface and FminconOptimizer are left out because no Matlab runtime is
present. OpenFrames and its OVtoOFI adapter are left out because the source
archive does not contain the OpenFrames dependency. No patch is needed for
this build.

## Measured result

Measured from a clean `build/` folder on the first dev Mac:

- Build time: 187 seconds.
- Installed output size: 388M.

The output includes GMAT data, startup configuration, help files, sample
missions, the arm64 `GmatConsole`, and the installed plugins. The smoke check
accepts either this output or a stock GMAT folder through `GMAT_ENGINE_DIR`.
It copies the selected folder to a temporary directory, removes the
OpenFrames-only objects from a copy of `Ex_HohmannTransfer.script`, adds a
report after the last maneuver, and requires both `Mission run completed.` and
`The Targeter converged!` in `GmatLog.txt`. It also fails when the log or the
console says a solver did not converge, because GMAT exits 0 then. The report remains at
`build/engine/smoke/hohmann-smoke.report`, or at the path in
`GMAT_SMOKE_REPORT`.

## Against stock GMAT

On the first dev Mac the Hohmann report from this build is identical, in every
printed digit, to the report from the stock R2026a package. That is one
mission. The comparison over all samples is task P0-07. With floating-point
contraction turned off the values differed in the tenth digit.
