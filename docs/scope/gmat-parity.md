# GMAT parity list

Everything "GMAT features" means for v1. Checked against GMAT R2026a (`docs/help/html/RefGuide.html`, `docs/help/html/ReleaseNotes.html`, `docs/help/html/Assignment.html`, `bin/gmat_startup_file.txt`, `plugins/` in the stock R2026a Mac package, and `src/base/factory/`, `src/base/executive/Moderator.cpp`, `src/gui/debugger/`, and `plugins/` in the R2026a source).

**Availability** (seen on R2026a on a Mac): `core` built in, `plugin` enabled plugin, `off` shipped or in source but not enabled, `licensed` needs software the user supplies, `private` needs a plugin NASA does not publish, `failed` did not load on this Mac, `absent` not in that build.

While the engine is behind the app, everything the engine build supports works **by script** from P1. The phase column says when it gets native interface support and agent actions.

## Desktop interface

| Surface | Contents | Phase |
| --- | --- | --- |
| Main window | Menus, toolbar, messages, status bar, welcome page | P1 |
| Run controls | Run, pause, stop, save, open, recent files | P1 |
| Script editor | Multiple scripts, active script marker, find and replace, go to line, comment and indent, Save-Sync, Save-Sync-Run | P1 |
| Output tree | Report files and graphics windows | P1 |
| Graphics | 3D orbit view, ground track, XY plot, animation, tiling and cascade, dynamic data display | P2 |
| Resources tree | Grouped resources; add, clone, rename, delete; property panels; show script | P3 |
| Help | Context help per panel | P3 |
| Mission tree | Nested sequence; insert, edit, delete, rename; view filters; undock | P4 |
| Command summary | Spacecraft state after each command, in a chosen coordinate system | P4 |
| Interface and script sync | synchronized, gui-modified, script-modified, unsynchronized | P4 |
| Keyboard shortcuts | GMAT's list, adjusted to Mac conventions | each phase |

## Script language

| Item | Detail | Availability |
| --- | --- | --- |
| Structure | `Create` resources, one `BeginMissionSequence`, then commands | core |
| Data types | `Variable`, `Array` (1D and 2D), `String` | core |
| Operators | `+ - * / ^ '` with vector and matrix rules | core |
| Scalar math | `sin cos tan asin acos atan atan2 log log10 exp sqrt abs DegToRad RadToDeg mod ceil floor fix Min` (`Deg2Rad`, `Rad2Deg` aliases in `MathFactory.cpp`) | core |
| Random, matrix | `rand randn SetSeed norm det cross inv Diag Transpose` (`Diag`, `Transpose` in `MathFactory.cpp`) | core |
| String | `strcat strfind strrep strcmp strlen substr sprintf` | core |
| Time and other | `Pause ConvertTime SystemTime Sign Str2num Num2str RotationMatrix Angle GetLastState` (`GetLastState` in `FunctionFactory.cpp`) | core |
| Quaternions (new in R2026a) | `QuaternionProduct QuaternionRotation QuaternionToDCM` (`ReleaseNotes.html`, `Assignment.html`, `FunctionFactory.cpp`) | core |
| Reuse | `#Include`, GMAT functions (`.gmf`), `Global` | plugin (`libGmatFunction`) |
| Calculation parameters | 314 creatables in `ParameterFactory.cpp` (includes `Variable`, `String`, `Array`, and matrix/coefficient entries), plus 11 in `NewParameterPlugin`, 3 in `ThrustFilePlugin`, and 1 in `PolyhedronGravityPlugin` | core and plugin |

## Resources (59)

Counts match the 59 resource pages in R2026a `docs/help/html/RefGuide.html`. Every resource name was checked against `RefGuide.html`, `Moderator.cpp` core factories, and `plugins/` factories.

| Group | Resources | Availability | Phase |
| --- | --- | --- | --- |
| Spacecraft and hardware | Spacecraft, ChemicalTank (`FuelTank` deprecated alias), ChemicalThruster (`Thruster` deprecated alias), ElectricTank, ElectricThruster, SolarPowerSystem, NuclearPowerSystem, Plate, Imager, FieldOfView | core | P3 |
| Environment | SolarSystem, CelestialBody, Barycenter, LibrationPoint, CoordinateSystem (adds SPICE `Axes` in R2026a), ForceModel (adds `SRP.ExtraShadowBodies`, exponential drag at any body, and `NRLMSISE00` plugin model in R2026a), Propagator, PlanetographicRegion | core (`NRLMSISE00` via `libMsise00` plugin; `libPolyhedronGravity` is uncommented in stock Mac startup file, commented out in source public startup file) | P3 |
| Ground and formation | GroundStation, Formation | plugin (`libStation`, `libFormation`; `AssetFactory.cpp` and `FormationFactory.cpp` are not in `src/base/CMakeLists.txt`) | P3 |
| Maneuvers | ImpulsiveBurn, FiniteBurn | core | P3 |
| Thrust history | ThrustHistoryFile, ThrustSegment | plugin (`libThrustFile`) | P3 |
| Data input | FileInterface | plugin (`libDataInterface`) | P3 |
| Output | ReportFile, EphemerisFile, XYPlot, GroundTrack (replaces `GroundTrackPlot` in R2026a; `GroundTrackPlot` still creates `GroundTrack` per `SubscriberFactory.cpp` and `ReleaseNotes.html`), OrbitView (deprecated in R2026a; mapped to `OpenFramesInterface` by default `libOVtoOFI` plugin), OpenFramesInterface, DynamicDataDisplay | core; OpenFramesInterface and OVtoOFI are external plugins shipped and enabled in stock Mac package | P2 |
| Solvers | DifferentialCorrector, Yukon | core and plugin (`libYukonOptimizer`) | P4 |
| MATLAB optimizer | FminconOptimizer | off, licensed (MATLAB; commented out in startup file, no dylib in `plugins/`, CMake default `OFF`) | P5 |
| Private optimizers | SNOPT, VF13ad | private (uncommented in stock Mac startup file under `plugins/proprietary/`, absent on disk); stand-ins of ours | P5 |
| Event location | ContactLocator, EclipseLocator, IntrusionLocator (generalized for non-central bodies in R2026a) | plugin (`libEventLocator`) | P5 |
| Estimation | BatchEstimator (`BatchEstimatorInv` deprecated alias), ExtendedKalmanFilter, Smoother, Simulator, ErrorModel, EstimatedParameter, ProcessNoiseModel, TrackingFileSet, AcceptFilter, RejectFilter, Antenna, Receiver, Transmitter, Transponder | plugin (`libGmatEstimation`, `libEKF`) | P5 |
| Programming | Variable, Array, String, GMATFunction (`GmatFunction` in `GmatFunctionFactory.cpp`) | core and plugin (`libGmatFunction`) | P4 |
| External | MatlabFunction | licensed, failed (`libMatlabInterface` enabled in startup file, failed to load on this Mac) | P5 |

Spacecraft navigation fields used by estimation are part of Spacecraft.

Plugin-registered model types without standalone RefGuide resource pages (seen in `plugins/` factories): `NRLMSISE00` (`libMsise00`, enabled), `SPICESGP4` (`thinksys/libTLEPropagator`, enabled), `PrinceDormand853` (`libProductionPropagators`, enabled), `BulirschStoer` (`libExtraPropagators`, alpha), `PolyhedronGravityModel` (`libPolyhedronGravity`, alpha), `ExternalModel` (`libExternalForceModel_py312`, alpha, Python-dependent), `DataCallback` (`DataCallbackPlugin`, CMake default `OFF`), and `GeometricRange`/`GeometricRangeRate`/`GeometricAzEl`/`GeometricRADec` (`GeometricMeasurementPlugin`, CMake default `OFF`). `libOVtoOFI` also registers `OrbitView`, `Enhanced3DView`, `OpenGLPlot` and `OpenFramesView`. The samples also create `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask`, which have no page of their own.

## Commands (38)

Counts match the 38 command pages in R2026a `docs/help/html/RefGuide.html`. Every command name was checked against `RefGuide.html`, `src/base/factory/CommandFactory.cpp`, `src/gui/debugger/DebuggerCommandFactory.cpp`, and `plugins/` factories.

| Group | Commands | Availability | Phase |
| --- | --- | --- | --- |
| Motion | Propagate, Maneuver, BeginFiniteBurn, EndFiniteBurn | core | P4 |
| File thrust | BeginFileThrust, EndFileThrust | plugin (`libThrustFile`) | P4 |
| Solvers | Target, Optimize, Vary, Achieve, Minimize, NonlinearConstraint | core | P4 |
| Output | Report, Write, Set, Toggle, ClearPlot, MarkPoint, PenUpPenDown (`PenUp`/`PenDown`), UpdateDynamicData, GetEphemStates() (`FunctionFactory.cpp`) | core; `Set` is plugin (`libDataInterface`) | P4 |
| Control flow | Assignment (`GMAT`/`Equation` aliases), BeginMissionSequence, BeginScript, If, For, While, Stop, Breakpoint, CommandEcho, Global | core except: `Breakpoint` is GUI-only (`src/gui/debugger/DebuggerCommandFactory.cpp`, registered in `GmatApp.cpp`); `CommandEcho` is plugin (`libScriptTools`); `Global` is plugin (`libGmatFunction`) | P4 |
| Events | FindEvents | core (`CommandFactory.cpp`); locator objects are plugin (`libEventLocator`) | P5 |
| Functions | CallGmatFunction, CallPythonFunction, CallMatlabFunction | plugin (`libGmatFunction`); Python (`libPythonInterface_py312`) and MATLAB (`libMatlabInterface`) failed to load on this Mac; MATLAB is licensed | P5 |
| Estimation | RunSimulator, RunEstimator, RunSmoother | plugin (`libGmatEstimation`, `libEKF`) | P5 |

Other commands registered in factories without RefGuide command pages: `Save` (`libSaveCommand`, alpha), `SaveMission` (`CommandFactory.cpp`, hidden in GUI unless `HIDE_SAVEMISSION = FALSE`), and `PrepareMissionSequence` (`CInterfacePlugin`, CMake default `OFF`).

## Parts NASA does not publish

The stock R2026a Mac `bin/gmat_startup_file.txt` lists these under `../plugins/proprietary/` (uncommented there, commented out in source `application/bin/gmat_startup_file_mac_linux.public.txt`), and the package holds no `plugins/proprietary/` folder. So stock GMAT on this Mac fails to load them.

| Part | What is public | Plan |
| --- | --- | --- |
| SNOPT and VF13ad optimizers | No plugin source | Stand-ins under the same script names, on open solvers: NASA's Yukon first, IPOPT if needed (P5-04) |
| Optimal control: `Trajectory`, `Phase`, `OptimalControlGuess`, `OptimalControlFunction`, `CustomLinkageConstraint`, `DynamicsConfiguration`, `EMTGSpacecraft`, `Collocate` | The CSALT library (Apache 2.0), wired to SNOPT; its IPOPT file is a stub that still calls SNOPT. No GMAT plugin. R2026a adds CSALT interface scripts and 6 tutorials under `samples/CSALT/`; optimal control remains Beta | Write the IPOPT backend and our own plugin (P6) |
| EMTG models | NASA's EMTG repository (NASA Open Source Agreement) | Study in P6 |
| MSISE-86 atmosphere | A plugin in the GMAT-Qt fork (Apache 2.0 repository) around the 1987 public Fortran model. `NRLMSISE00` (`libMsise00`) is public and enabled in R2026a | Use it after confirming the model's terms (P5-05) |
| MarsGRAM atmosphere | Nothing found | Not planned (proposed) |
| OpenFramesInterface | Separate project (Apache 2.0, Emergent Space Technologies). No OpenFramesInterface source in `third_party/gmat/plugins/`, but `libOpenFramesInterface.dylib` is shipped and enabled in the stock R2026a Mac package, alongside `libOVtoOFI.dylib` (source in `third_party/gmat/plugins/OVtoOFI`, skipped unless `PLUGIN_OPENFRAMESINTERFACE` is set) | Our 3D view replaces it (Q5) |

Stand-in check, 2026-12-22, **stock R2025a** (not re-run on R2026a) with VF13ad and SNOPT swapped for Yukon and their solver-only settings removed: 15 of 16 samples run as intended (14 converge, 1 stops because its script says to). Step 3 of the lunar flyby tutorial does not converge within Yukon's default 1000 evaluations, and GMAT still exits 0.

**Converged is not the same as NASA's answer.** In step 4 of that tutorial NASA prints an orbit insertion burn of about -0.0915 km/s with VF13ad. Yukon converged at -0.1446 km/s. Step 5 is step 4 plus one more limit (flyby periapsis of at least 5000 km), and there Yukon reached -0.0878, so its step 4 answer was a poor one that the starting guess or stopping settings may fix. That is untested, as is IPOPT. No other results were compared. No solver run failed to converge in any other sample log.

### Which samples need them

Checked on 2026-12-22 for task P0-14 (question Q5). The counts come from reading the 162 sample scripts of the stock R2026a Mac package with comments removed. They are not a load test of every sample. Each of the 67 resource types the samples create was also tried on its own in our native build and in stock: ours lacks exactly four that stock has, `OpenFramesInterface`, `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask`. Commands were not checked this way.

| A sample needs | Samples |
| --- | --- |
| Any OpenFrames type (`OpenFramesInterface` 98, `OpenFramesView` 97, `OpenFramesVector` 8, `OpenFramesSensorMask` 1) | 98 |
| VF13ad or SNOPT | 16 |
| Optimal control (`Trajectory`, `EMTGSpacecraft`) | 9 |
| MATLAB or Python calls | 5 |
| None of the above | 53 |
| None of the above except OpenFrames types | 132 |

Tested with our native build: a script that creates an `OpenFramesInterface` does not load at all without a provider ("unknown object type"). With NASA's prebuilt `libOpenFramesInterface` and `libOVtoOFI` plugins, and the stock app's libraries beside them (wxWidgets among them), the unchanged Hohmann sample loads, runs and converges. OpenFramesInterface is Apache 2.0, from Emergent Space Technologies (`README_OpenFramesInterface.txt` in the package); its source is not in GMAT's archive.

| Plugin | Can a prebuilt one load in our build | Plan |
| --- | --- | --- |
| OpenFramesInterface, OVtoOFI | Yes, tested; it needs the stock app's window libraries | Our own resources with the same four type names and fields that feed our 3D view, with no window libraries (proposed, task P1-13) |
| SNOPT, VF13ad, CSALT, EMTG models, MarsGRAM, MSISE-86 | No: the stock package holds no such files | As in the table above |
| MATLAB interface, FminconOptimizer | Not tested: needs a MATLAB licence | The user supplies MATLAB |
| Python interface | Not tested: our build leaves it out, and it needs a Python 3.12 framework | P5 |

## Files, data and interfaces

| Area | Supported |
| --- | --- |
| Ephemeris output | CCSDS-OEM, SPK, Code-500, STK `.e` |
| Ephemeris and orbit input | SPK, CCSDS-OEM, Code-500, STK, TLE (SGP4) |
| Attitude input | CCSDS-AEM, SPICE attitude and frame kernels |
| State and tracking input | TVHF ASCII, GMD; UTDF and TDM converters are beta (R2026a updates `utilities/python/navigation/utdf_to_gmd.py` for one-way downlink range-rate) |
| Other inputs | Thrust history, SPAD solar pressure model, space weather (`SpaceWeather-All-v1.2.txt`, `SpaceWeather-v1.2.txt`, `SchattenPredict.txt`), gravity fields, DE405/DE421/DE424 (`data/planetary_ephem/de/`), exponential atmosphere files (`data/atmosphere/earth/`, `data/atmosphere/mars/`), leap seconds, Earth orientation |
| Ways to run | Desktop (universal x86_64 and arm64, signed and notarized in R2026a), console (`--run`, `--batch`, `--startup_file`), Python API (`py39` to `py314` dylibs shipped; Python 3.6 to 3.8 discontinued), Java API, MATLAB through Java, C interface (CMake default `OFF`) |
| Content | 162 sample scripts in stock R2026a Mac package (140 in source archive; extras are in `samples/NeedOpenFramesInterface/`), tutorial scripts, user guide, HTML reference (replaces `.chm`), math and estimation documents, data file manager |

## Off, alpha or licensed

| Item | State in R2026a | Plan |
| --- | --- | --- |
| `libExtraPropagators`, `libPolyhedronGravity`, `libSaveCommand`, `libExternalForceModel_py312` | Listed under `# Alpha plugins (disabled by default)` in `bin/gmat_startup_file.txt`, yet **uncommented** and shipped as dylibs in the stock R2026a Mac package (commented out in source `application/bin/gmat_startup_file_mac_linux.public.txt`). `libExternalForceModel` ships `py39` to `py314` and activates `py312` | Build and offer as options, P5 |
| `AlphaAndBetaFeatures` samples | `samples/AlphaAndBetaFeatures/` in the stock R2026a Mac package holds only `readme.txt` (no TLE writer sample found there) | Not in the parity set |
| Optimal control (CSALT, EMTG) | Beta in R2026a; private plugins absent | P6, our own plugin (above) |
| Initial orbit determination | Python functions (`InitialOrbitDetermination.html`) | P5 |
| `CInterfacePlugin`, `DataCallbackPlugin`, `GeometricMeasurementPlugin`, `FminconOptimizerPlugin` | CMake default `OFF` in `plugins/CMakeLists.txt`; not shipped in stock Mac package | Not planned unless needed |

## R2026a changes to cover

From R2026a `docs/help/html/ReleaseNotes.html` (released April 2026, 16th release):

### General capabilities and models
- Exponential drag at any solar system body using a user coefficient file (GMT-8449, GMT-8160; Earth and Mars examples in `data/atmosphere/`; `Ex_ForceModels.script`).
- `GroundTrackPlot` replaced by custom `GroundTrack` component that works on macOS and fills its window instead of keeping a 2:1 aspect ratio; scripts using `GroundTrackPlot` still create `GroundTrack` (GMT-8451, GMT-8507).
- Public NRLMSISE-00 (`NRLMSISE00`) atmosphere drag model added via `libMsise00` plugin (GMT-8487).
- `OrbitView` deprecated and mapped to `OpenFramesInterface` by new default plugin `libOVtoOFI`; disabling `libOVtoOFI` in the startup file restores deprecated `OrbitView` (GMT-8322).
- SPICE readers and writers updated to treat SPICE ephemerides as ICRF and transform states to ICRF on write, which may slightly change propagation, orbit determination, and coordinate transform results (GMT-5211, GMT-8468, GMT-8300).
- Lagrange interpolator fixed for intermediate points and ascending or descending independent data (GMT-8443).
- GMAT errors and exits when `--startup_file` names a missing file (GMT-7802).
- New ForceModel parameter `SRP.ExtraShadowBodies` for third-body SRP shadow modeling (GMT-6543, GMT-8403).
- ShadowState percent-shadow code refactored (GMT-8077).
- More resource parameters can be read ("Get") inside the MissionSequence (GMT-8111, GMT-8363).
- `IntrusionLocator` generalized to non-central bodies for transits and occultations (GMT-7572, GMT-8332, GMT-8482).
- Ground station mask file NAIF ID conflict fixed in `ContactLocator` (GMT-8416).
- Ephemeris propagator lowers interpolation order when a segment has fewer points than scripted and posts a message (GMT-8238).
- CSALT interface scripts updated and six tutorials added (`samples/CSALT/`) (GMT-8298).
- Built-in quaternion functions added: `QuaternionRotation`, `QuaternionProduct`, `QuaternionToDCM` (GMT-8110, GMT-8371).
- SPICE coordinate system axes (`Axes = 'SPICE'`, `SpiceFrameId`) supported using SPICE kernels (GMT-8255, GMT-8300).
- Help system switched from `.chm` to `.html` (GMT-8500).

### Beta and alpha
- Python utility `utilities/python/navigation/utdf_to_gmd.py` updated for UTDF one-way downlink range-rate tracking (GMT-8228, GMT-8229).

### Navigation and orbit determination
- One-way downlink `RangeRate` (km/s) measurement type for GN/DTE (GMT-8226, GMT-8227).
- Batch estimator report hostname formatting fix (GMT-8275).
- Ionosphere modeling refactored from f2c code for speed (GMT-8459, GMT-8168).
- Fixed bug in `BatchEstimator` inner-loop data editing scheme (GMT-7281).

### Scripting and API
- Prevented setting these parameters in the MissionSequence: `NAIFIdReferenceFrame`, `SPADSRPInterpolationMethod`, `SPADDragInterpolationMethod`, `ModelFile`, `ModelOffsetX`, `ModelOffsetY`, `ModelOffsetZ`, `ModelRotationX`, `ModelRotationY`, `ModelRotationZ`, `ModelScale`, `NAIFId`, `Id`.

### Optimal control and visualization
- Optimal control remains Beta in R2026a.
- OpenFramesInterface fixes: New Vector view panel resizing (GMT-8427), OpenFramesView panel display (GMT-8355), font options (GMT-8536). `SystemTime()` rerun fix after interruption (GMT-6571).

### Compatibility, fixed, and known issues
- Universal macOS app (x86_64 and arm64) and fixed notarization (GMT-8340, GMT-8339); release notes caution that future Mac versions may drop full Intel support due to third-party dependencies such as MATLAB.
- wxWidgets high-DPI workaround (GMT-6125), SWIG update (GMT-8299), CMake 4 build system update (GMT-8434), missing OSG plugins resolved (GMT-8242, GMT-8523), PCRE dependency update (GMT-8530), Python 3.6 to 3.8 support discontinued.
- 29 high-priority bugs closed, including GMT-8357 (external force model Linux crash) and GMT-8160 (Mars exponential atmosphere had no effect).
- Known issue noted: GMT-8024 (Windows Defender pop-up).

## Not checked in this pass

- Stand-in check with Yukon was run on R2025a only, not re-run on R2026a.
- Exact row count of `CalculationParameters.html` (only `ParameterFactory.cpp` and plugin parameter factories were counted).
- Runtime load status of the four uncommented alpha plugins (`libExtraPropagators`, `libPolyhedronGravity`, `libSaveCommand`, `libExternalForceModel_py312`) on this Mac was not separately recorded.
- Individual sample scripts were not run here; the Hohmann report match and the 162 vs 140 sample counts come from the lead's check.
