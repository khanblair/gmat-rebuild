# Engine host spike

This spike builds `engine-host`, a small process that links to the GMAT core,
loads one mission, runs it and reports messages, solver status and plot data
over an already connected Unix socket. It opens no listening socket. The host
also supports pausing and resuming a run.

Build it after the GMAT engine has been built:

```sh
sh scripts/build-engine-host build/engine
sh scripts/test-engine-host build/engine
```

The executable is `build/engine-host/engine-host`. Its command line is:

```text
engine-host <engine-folder> <script-path> <socket-fd> <output-folder> [gmat-data-folder] [gmat-samples-folder]
```

The output folder receives GMAT's log and any mission output. The host's
standard output is redirected to `engine-stdout.log` there, so it cannot mix
with the protocol. See [PROTOCOL.md](PROTOCOL.md) for the frame format and
message types.

The optional `gmat-data-folder` is the `data` folder of the user's own GMAT
R2026a install. When it is given, the startup file points `DATA_PATH` and
`FILE_UPDATE_PATH` at it. Without it, the engine folder's own data is used
(development). The app's run sandbox lets the host read this folder and never
write it. The folder must exist, or the host refuses to start.

GMAT also opens some files as `../data/...` and `../samples/...` from its
working folder. So with a data folder, the host works from `.engine-paths/bin`
in the output folder, where `data` and `samples` link to the install. The
optional `gmat-samples-folder` is the install's `samples` folder.

On macOS, GMAT cuts a path at its last `.app`. An engine inside an app bundle
is therefore reached through the link `.engine-paths/engine` in the output
folder, or GmatFunction files are not found.

The measured stop delay belongs to GMAT's polling behavior. In the included
fixtures, each still active after 5 seconds without stop, it was 13.6 ms in
a long `Propagate` and 1.2 ms inside a targeter block.
The delay can be reduced by adding more frequent interrupt checks inside
GMAT's propagation and solver loops. `Sandbox::Interrupt` currently checks
only every few commands, and some propagators do not check it during a single
propagation.

The host test prints the measured plot throughput and the elapsed time for a
20 day propagation with and without an XY plot. Plot points are sent in
batches of up to 32 rows and remain lossless while the caller reads. The
engine build has no `OpenFramesInterface` plugin. The host defines its own
OpenFrames resource types instead (see "OpenFrames types" below). Its
`OpenFramesInterface` is an OrbitView, so its plot data reaches the host through
GMAT's `PlotReceiver::UpdateGlPlot` callback, which the OrbitView fixture
exercises.

## Engine build

The engine build spike builds the GMAT R2026a console natively for Apple Silicon. Run
`scripts/fetch-deps` first, then `scripts/build-engine`. The console is at
`build/engine/gmat/bin/GmatConsole` after a successful build. Run
`scripts/smoke-engine` to execute the Hohmann transfer check without a GUI.

## OpenFrames types

The host registers four resource types at startup, with no window library and
no NASA prebuilt plugin:

- `OpenFramesInterface` is a subclass of GMAT's `OrbitView`, so it sends the
  same plot points as an OrbitView. Only the OrbitView settings a stock script
  uses keep their meaning here (`Add`, `CoordinateSystem`, `DrawObject`,
  `ShowPlot`, `Axes`, `XYPlane`, `EclipticPlane`, `EnableStars`, `StarCount`).
  The Subscriber settings `SolverIterations`, `Maximized`, `UpperLeft`, `Size`
  and `RelativeZOrder` are GMAT's own: the base class checks and stores them.
  Other OrbitView names, such as `ViewPointReference`, are unknown fields.
- Setting ids: `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask`
  number their settings after GMAT's own base ids, so no id collides with one.
- A `[ ... ]` list is written one element at a time, from element 0 up. Element
  0 starts a new value, so a list replaces the old one, longer or shorter.
  GMAT's script syntax has no single-element write for an object property
  (`V.X[0] = 5` and `V.X(0) = 5` are both rejected), so no other path reaches
  this.
- A plain (unindexed) string-list assignment appends, as stock `OrbitView.Add`
  does (checked on the stock engine: `Add = {Sat, Earth, Luna}` then
  `Add = {Sat2}` saves as `{Sat, Earth, Luna, Sat2}`). So `O.View = {A, B, C}`
  then `O.View = {D}` gives `{A, B, C, D}`.
- GMAT's writer saves an empty vector as `[  ]`, which it cannot read back. So
  each vector setting starts with a value (for example `DefaultEye` starts at
  `[ 0 0 30000 ]`) and each boolean list starts as `[ false ]`.
- `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask` store their
  settings and draw nothing.

The setting names and value kinds come from the stock samples and from the
stock `OpenFramesInterface` help. The stock plugin's own field list is not in
the source tree, so a setting the samples never use is unknown here.

Settings that are stored but have no effect yet:

- `OpenFramesInterface`: every setting beyond the OrbitView set (`View`,
  `Vector`, `DrawXYPlane`, `DrawLabel`, `DrawGrid`, `DrawTrajectory`,
  `DrawAxes`, `DrawUsePropLabel`, `DrawCenterPoint`, `DrawEndPoints`,
  `DrawVelocity`, `DrawLineWidth`, `DrawMarkerSize`, `DrawFontSize`,
  `DrawFontPosition`, `AxesLength`, `MinStarMag`, `MaxStarMag`,
  `MinStarDimRatio`, `PlaybackTimeScale`, `AxesLabels`, `FrameLabel`,
  `MultisampleAntiAliasing`, `StarCatalog`, `SensorMask`, `StarSettings`,
  `TimeSyncParent`, `MinStarPixels`,
  `MaxStarPixels`, `SolverIterLastN`, `MSAASamples`, `ShowToolbar`,
  `ShowVR`). The OrbitView settings it keeps (`Add`, `CoordinateSystem`,
  `DrawObject`, `ShowPlot`, `Axes`, `XYPlane`, `EclipticPlane`,
  `EnableStars`, `StarCount`) keep their OrbitView meaning. The Subscriber
  settings keep GMAT's checks and storage. `Axes`, `XYPlane` and
  `EclipticPlane` reach the orbit view through the `view` block of plot-open
  (see PROTOCOL.md); the other kept settings have no visible effect. The names
  in `View` are not checked against the objects.
- `OpenFramesView`: every setting (`ViewFrame`, `ViewTrajectory`,
  `InertialFrame`, `SetDefaultLocation`, `SetCurrentLocation`, `DefaultEye`,
  `DefaultCenter`, `DefaultUp`, `FOVy`, `CurrentEye`, `CurrentCenter`,
  `CurrentUp`, `LookAtFrame`, `ShortestAngle`).
- `OpenFramesVector`: every setting (`VectorColor`, `SourceObject`,
  `VectorType`, `DestinationObject`, `VectorLabel`, `VectorLengthType`,
  `BFStartPoint`, `BFDirection`).
- `OpenFramesSensorMask`: every setting (`Source`, `Hardware`, `Label`,
  `LengthType`, `Length`).

The object references (`SourceObject`, `DestinationObject`, `Source`,
`Hardware`, `View`) are stored as names only. They are not checked, and no
object reference is created.

`openframes-save` is a test helper built next to `engine-host`. It loads one
script and writes it back with GMAT's writer. The host tests use it to compare
set and saved values, and to load every stock sample that creates one of these
types.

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
plugins remain disabled by the source defaults. MatlabInterface and FminconOptimizer are
left out because no Matlab runtime is present. OpenFrames and its OVtoOFI
adapter are left out because the source archive does not contain the
OpenFrames dependency. No patch is needed for this build.

### Python

`scripts/build-engine` builds PythonInterface once for each installed Python
from 3.9 to 3.14 that has development files and an arm64 library. It looks in
the Homebrew framework (`/opt/homebrew/opt/python@3.X/Frameworks/Python.framework/Versions/3.X`)
and in `/Library/Frameworks/Python.framework/Versions/3.X`. It passes each
root to CMake as `GMAT_PYTHON3XY_ROOT_DIR`, so the search does not depend on
`/opt/homebrew` being searched while `CMAKE_IGNORE_PREFIX_PATH` is set. The
build prints the versions it found and the one it enabled.

- `GMAT_PYTHON=off scripts/build-engine` builds without Python. The default is
  `auto`.
- ExternalForceModel is built for the same versions. It links to
  PythonInterface of its version, so the two always match.
- Only one Python runtime may load in a process. The startup file lists the
  newest built version (for example `libPythonInterface_py314`) and no other.
  It also enables the matching `libExternalForceModel_py314`, which the stock
  file has commented out. The stock package enables it too.
- A Python dylib links to its Homebrew library path. On a Mac where that
  library is missing, GMAT prints `*** Error loading ...` for that plugin and
  keeps starting, because `Moderator::LoadAPlugin` only reports the failure.
- The startup file's `PYTHON_MODULE_PATH` points at `userfunctions/python`,
  so the sample modules (for example `MathFunctions.sqrt`) are found.

`scripts/test-plugins` runs one mission each for ExtraPropagators (NASA's
`Ex_Integrators` sample), SaveCommand and PolyhedronGravity (fixtures in
`tests/fixtures/plugins`). PolyhedronGravity needs a `CreateForceBody` line and
the shape file's full path: GMAT does not look beside the mission. When a
PythonInterface plugin is enabled, it also runs `python-function.script`, which
calls `Python.MathFunctions.sqrt(2500)` and expects 50. Otherwise it prints a
skip line.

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
