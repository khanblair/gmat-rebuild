# GMAT parity list

Everything "GMAT features" means for v1. Source: the reference pages bundled with GMAT R2025a. The target is R2026a, so task P0-06 in [build-plan.md](../build-plan.md) re-checks this list against R2026a.

**Availability** (seen on R2025a on a Mac): `core` built in, `plugin` enabled plugin, `off` shipped but not enabled, `licensed` needs software the user supplies, `private` needs a plugin NASA does not publish, `failed` did not load here, `absent` not in that build.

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
| Scalar math | `sin cos tan asin acos atan atan2 log log10 exp sqrt abs DegToRad RadToDeg mod ceil floor fix` | core |
| Random, matrix | `rand randn SetSeed norm det cross inv` | core |
| String | `strcat strfind strrep strcmp strlen substr sprintf` | core |
| Time and other | `Pause ConvertTime SystemTime Sign Str2num Num2str RotationMatrix Angle` | core |
| Reuse | `#Include`, GMAT functions (`.gmf`), `Global` | plugin |
| Calculation parameters | About 240 names (orbit, time, attitude, mass, propulsion, solver) | core and plugin |

## Resources (59)

| Group | Resources | Availability | Phase |
| --- | --- | --- | --- |
| Spacecraft and hardware | Spacecraft, ChemicalTank, ChemicalThruster, ElectricTank, ElectricThruster, SolarPowerSystem, NuclearPowerSystem, Plate, Imager, FieldOfView | core | P3 |
| Environment | SolarSystem, CelestialBody, Barycenter, LibrationPoint, CoordinateSystem, ForceModel, Propagator, PlanetographicRegion | core (polyhedron gravity off) | P3 |
| Ground and formation | GroundStation, Formation | plugin | P3 |
| Maneuvers | ImpulsiveBurn, FiniteBurn | core | P3 |
| Thrust history | ThrustHistoryFile, ThrustSegment | plugin | P3 |
| Data input | FileInterface | plugin | P3 |
| Output | ReportFile, EphemerisFile, XYPlot, GroundTrackPlot, OrbitView, OpenFramesInterface, DynamicDataDisplay | core and plugin | P2 |
| Solvers | DifferentialCorrector, Yukon | core and plugin | P4 |
| MATLAB optimizer | FminconOptimizer | licensed (MATLAB) | P5 |
| Private optimizers | SNOPT, VF13ad | private; stand-ins of ours | P5 |
| Event location | ContactLocator, EclipseLocator, IntrusionLocator | plugin | P5 |
| Estimation | BatchEstimator, ExtendedKalmanFilter, Smoother, Simulator, ErrorModel, EstimatedParameter, ProcessNoiseModel, TrackingFileSet, AcceptFilter, RejectFilter, Antenna, Receiver, Transmitter, Transponder | plugin | P5 |
| Programming | Variable, Array, String, GMATFunction | core and plugin | P4 |
| External | MatlabFunction | licensed | P5 |

Spacecraft navigation fields used by estimation are part of Spacecraft.

## Commands (38)

| Group | Commands | Availability | Phase |
| --- | --- | --- | --- |
| Motion | Propagate, Maneuver, BeginFiniteBurn, EndFiniteBurn | core | P4 |
| File thrust | BeginFileThrust, EndFileThrust | plugin | P4 |
| Solvers | Target, Optimize, Vary, Achieve, Minimize, NonlinearConstraint | core | P4 |
| Output | Report, Write, Set, Toggle, ClearPlot, MarkPoint, PenUpPenDown, UpdateDynamicData, GetEphemStates() | core and plugin | P4 |
| Control flow | Assignment, BeginMissionSequence, BeginScript, If, For, While, Stop, Breakpoint, CommandEcho, Global | core | P4 |
| Events | FindEvents | plugin | P5 |
| Functions | CallGmatFunction, CallPythonFunction, CallMatlabFunction | plugin; Python failed to load here; MATLAB licensed | P5 |
| Estimation | RunSimulator, RunEstimator, RunSmoother | plugin | P5 |

## Parts NASA does not publish

The R2025a startup file lists these under `plugins/proprietary/`, and the download holds no such files. So stock GMAT on this Mac cannot run them either.

| Part | What is public | Plan |
| --- | --- | --- |
| SNOPT and VF13ad optimizers | No plugin source | Stand-ins under the same script names, on open solvers: NASA's Yukon first, IPOPT if needed (P5-04) |
| Optimal control: `Trajectory`, `Phase`, `OptimalControlGuess`, `OptimalControlFunction`, `CustomLinkageConstraint`, `DynamicsConfiguration`, `EMTGSpacecraft`, `Collocate` | The CSALT library (Apache 2.0), wired to SNOPT; its IPOPT file is a stub that still calls SNOPT. No GMAT plugin | Write the IPOPT backend and our own plugin (P6) |
| EMTG models | NASA's EMTG repository (NASA Open Source Agreement) | Study in P6 |
| MSISE-86 atmosphere | A plugin in the GMAT-Qt fork (Apache 2.0 repository) around the 1987 public Fortran model. MSISE-00 is in R2026a | Use it after confirming the model's terms (P5-05) |
| MarsGRAM atmosphere | Nothing found | Not planned (proposed) |
| OpenFramesInterface | A separate project; no plugin in GMAT's source | Our 3D view replaces it (Q5) |

Stand-in check, 2026-12-22, stock R2025a with VF13ad and SNOPT swapped for Yukon and their solver-only settings removed: 15 of 16 samples run as intended (14 converge, 1 stops because its script says to). Step 3 of the lunar flyby tutorial does not converge within Yukon's default 1000 evaluations, and GMAT still exits 0.

**Converged is not the same as NASA's answer.** In step 4 of that tutorial NASA prints an orbit insertion burn of about -0.0915 km/s with VF13ad. Yukon converged at -0.1446 km/s. Step 5 is step 4 plus one more limit (flyby periapsis of at least 5000 km), and there Yukon reached -0.0878, so its step 4 answer was a poor one that the starting guess or stopping settings may fix. That is untested, as is IPOPT. No other results were compared. No solver run failed to converge in any other sample log.

## Files, data and interfaces

| Area | Supported |
| --- | --- |
| Ephemeris output | CCSDS-OEM, SPK, Code-500, STK `.e` |
| Ephemeris and orbit input | SPK, CCSDS-OEM, Code-500, STK, TLE (SGP4) |
| Attitude input | CCSDS-AEM, SPICE attitude and frame kernels |
| State and tracking input | TVHF ASCII, GMD; UTDF and TDM converters are beta |
| Other inputs | Thrust history, SPAD solar pressure model, space weather, gravity fields, DE405, DE421, DE424, leap seconds, Earth orientation |
| Ways to run | Desktop, console (`--run`, `--batch`), Python API, Java API, MATLAB through Java, C interface (P5) |
| Content | Sample and tutorial scripts, user guide, reference, math and estimation documents, data file manager |

## Off, alpha or licensed

| Item | State | Plan |
| --- | --- | --- |
| ExternalForceModel, ExtraPropagators, PolyhedronGravity, SaveCommand plugins | Shipped, not enabled in R2025a | Build and offer as options, P5 |
| TLE writer and other `AlphaAndBetaFeatures` samples | Alpha in GMAT | Not in the parity set |
| Optimal control (CSALT, EMTG) | Private plugin | P6, our own plugin (below) |
| Initial orbit determination | Python functions | P5 |

## R2026a changes to cover

Exponential drag at any body, a reworked 2D ground track, the MSISE-00 atmosphere model, OpenFrames as the default 3D view (OrbitView is converted to it), and better intrusion location. The source tree has no OpenFrames plugin, so how those scripts load is question Q5.
