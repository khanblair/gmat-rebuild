# GMAT rebuild: research and scope

Date: 2026-12-22 (EAT). Status: research record. No code has been written.

**Later the same day the owner decided more, and the docs in `docs/` now own those facts.** Where this file differs, they win: v1 is all GMAT features plus the agent, the phone app and remote are v2, phase numbers follow `build-plan.md`, the agent uses its own loop with five AI providers, and the reference version is R2026a. See [project-overview.md](../project-overview.md).

## 1. Summary

- GMAT (General Mission Analysis Tool) is NASA's open source (Apache 2.0) tool for spacecraft mission design, optimization and orbit determination. It is a C++ engine with a wxWidgets GUI and its own script language.
- You have **R2025a** installed. NASA's GitHub repository is tagged **R2026a** (released 2026).
- "Rebuild as is" covers 59 script resources, 38 commands, a desktop GUI, a script editor, plots, a console runner and an API.
- **Decided:** a new Rust app with a native GPUI interface, with NASA's C++ engine kept behind it for good.
- **Also decided:** open source, macOS first, a phone remote on the same Wi-Fi, and an agent that can use and control the whole app.
- The engine already runs headless on this Mac, both through `GmatConsole` and through the Python API.
- Two projects already cover part of your idea: **GMAT-Qt** (a new Qt GUI) and **GMAT-mcp** (agent access to GMAT). Both are young and unaffiliated with NASA.

## 2. What was checked

Install: `~/Applications/GMAT R2025a`, about 542 MB, Apple Silicon (arm64). The GUI app is labelled Beta on macOS.

| Test | Result |
| --- | --- |
| `GmatConsole` on the Hohmann transfer sample | Converged in 12 iterations, run time 0.15 s |
| Script with a bad field and a missing propagator | Exit code 1, errors name the line number |
| Targeter limited to 1 iteration | **Exit code 0**, only a warning: `Targeter did NOT converge!` |
| Python API with a local Python 3.12: load, run, read results | Worked. A `Spacecraft` object exposed 121 fields by reflection |
| All sample scripts, headless | See section 9 |
| Python interface plugin (script calls into Python) | Failed to load: it expects the python.org 3.12 framework |
| MATLAB interface plugin | Failed to load: MATLAB is not installed |

Side effect of testing: outputs were redirected to a temporary folder, but `output/GmatLog.txt` inside the install was still rewritten by the console runs. It was the only file changed in the install.

Not checked: the GUI itself (screens were not opened or driven), building GMAT from source, R2026a behaviour, and any Rust prototype.

## 3. Feature inventory (parity list)

Source for every row: `docs/help/html/` in the install (the reference guide pages are named after each resource or command).

**Availability** on this Mac: `core` (built in), `loaded` (plugin enabled), `off` (shipped but not enabled), `fails` (did not load here), `licence` (needs commercial or separate software), `absent` (not in this build). Plugin mapping is inferred from plugin names.

**Proposed phase** (when the new app gives it a native UI):

- P0: technical spikes
- P1: script workbench (open, edit, run, messages, output) plus first AI agent
- P2: plots and 3D
- P3: resource tree and resource panels
- P4: mission tree, command panels, GUI and script sync
- P5: estimation, event location, optimizers, external interfaces
- P6: phone remote control
- P7: optimal control

While the C++ engine is behind the app, every resource and command that the engine build supports should work **by script** from P1. Phases describe GUI coverage only. Nothing is dropped. Agent control is not a separate phase: each phase adds its actions to the command layer (section 7.0).

### 3.1 Desktop GUI

| Surface | Contents | Phase |
| --- | --- | --- |
| Main window | Menus, toolbar (vertical on macOS), message window, status bar, welcome page | P1 |
| Run controls | Run, pause, stop, save, open, recent files | P1 |
| Script editor | Multiple scripts, active script marker, find and replace, go to line, comment and indent, Save-Sync, Save-Sync-Run | P1 |
| Output tree | Report files and graphics windows | P1 |
| Graphics | 3D orbit view, ground track, XY plot, animation controls, window tiling and cascade, dynamic data display | P2 |
| Resources tree | Grouped resources, add, clone, rename, delete, per-resource property dialogs, show script | P3 |
| Mission tree | Nested command sequence, insert, edit, delete, rename, view filters, undock | P4 |
| Command summary | Spacecraft state after each command, in a chosen coordinate system | P4 |
| GUI and script sync | Four states: synchronized, GUI modified, script modified, unsynchronized. No automatic merge | P4 |
| Keyboard shortcuts | See `KeyboardShortcuts.html` | each phase |
| Help | Context help per panel (F1) | P3 |

### 3.2 Script language

| Item | Detail | Availability |
| --- | --- | --- |
| Structure | `Create` resources, one `BeginMissionSequence`, then commands | core |
| Data types | `Variable`, `Array` (1D and 2D), `String` | core |
| Operators | `+ - * / ^ '` with vector and matrix rules | core |
| Scalar math | `sin cos tan asin acos atan atan2 log log10 exp sqrt abs DegToRad RadToDeg mod ceil floor fix` | core |
| Random | `rand randn SetSeed` | core |
| Matrix | `norm det cross inv` | core |
| String | `strcat strfind strrep strcmp strlen substr sprintf` | core |
| Time | `Pause ConvertTime SystemTime` | core |
| Other | `Sign Str2num Num2str RotationMatrix Angle` | core |
| Reuse | `#Include` macro, GMAT functions (`.gmf`), `Global` | loaded |
| Calculation parameters | About 240 names (orbit, time, attitude, mass, propulsion, solver) listed in `CalculationParameters.html` | core and loaded |

### 3.3 Resources (59)

| Group | Resources | Availability | Phase |
| --- | --- | --- | --- |
| Spacecraft and hardware | Spacecraft (orbit state, epoch, attitude, mass and ballistics, hardware, visualization), ChemicalTank, ChemicalThruster, ElectricTank, ElectricThruster, SolarPowerSystem, NuclearPowerSystem, Plate, Imager, FieldOfView | core | P3 |
| Environment | SolarSystem, CelestialBody, Barycenter, LibrationPoint, CoordinateSystem, ForceModel, Propagator, PlanetographicRegion | core (polyhedron gravity `off`) | P3 |
| Ground and formation | GroundStation, Formation | loaded | P3 |
| Maneuvers | ImpulsiveBurn, FiniteBurn | core | P3 |
| Thrust history | ThrustHistoryFile, ThrustSegment | loaded | P3 |
| Event location | ContactLocator, EclipseLocator, IntrusionLocator | loaded | P5 |
| Output | ReportFile, EphemerisFile, XYPlot, GroundTrackPlot, OrbitView, OpenFramesInterface, DynamicDataDisplay | core and loaded | P2 |
| Data input | FileInterface | loaded | P3 |
| Solvers | DifferentialCorrector (core), Yukon (loaded), FminconOptimizer (`fails`, MATLAB), SNOPT (`licence`), VF13ad (`licence`) | mixed | P5 (corrector and Yukon panels in P4) |
| Estimation | BatchEstimator, ExtendedKalmanFilter, Smoother, Simulator, ErrorModel, EstimatedParameter, ProcessNoiseModel, TrackingFileSet, AcceptFilter, RejectFilter, Antenna, Receiver, Transmitter, Transponder | loaded | P5 |
| Programming | Variable, Array, String, GMATFunction | core and loaded | P4 |
| External | MatlabFunction | `fails` (MATLAB) | P5 |

Spacecraft navigation fields used by estimation are part of Spacecraft (`SpacecraftNavigation.html`).

### 3.4 Commands (38)

| Group | Commands | Availability | Phase |
| --- | --- | --- | --- |
| Motion | Propagate, Maneuver, BeginFiniteBurn, EndFiniteBurn | core | P4 |
| File thrust | BeginFileThrust, EndFileThrust | loaded | P4 |
| Events | FindEvents | loaded | P5 |
| Solvers | Target, Optimize, Vary, Achieve, Minimize, NonlinearConstraint | core | P4 |
| Output | Report, Write, Set, Toggle, ClearPlot, MarkPoint, PenUpPenDown, UpdateDynamicData, GetEphemStates() | core and loaded | P4 |
| Control flow | Assignment, BeginMissionSequence, BeginScript, If, For, While, Stop, Breakpoint, CommandEcho, Global | core | P4 |
| Functions | CallGmatFunction (loaded), CallPythonFunction (`fails` here), CallMatlabFunction (`fails`, MATLAB) | mixed | P5 |
| Estimation | RunSimulator, RunEstimator, RunSmoother | loaded | P5 |

### 3.5 Files, data and interfaces

| Area | Supported |
| --- | --- |
| Ephemeris output | CCSDS-OEM, SPK, Code-500, STK `.e` |
| Ephemeris and orbit input (as propagator) | SPK, CCSDS-OEM, Code-500, STK, TLE (SGP4) |
| Attitude input | CCSDS-AEM, SPICE attitude and frame kernels |
| State input | TVHF ASCII (FileInterface) |
| Tracking data | GMD. Converters from UTDF and TDM to GMD are beta |
| Estimator output | Includes a JSON data file |
| Other inputs | Thrust history, SPAD solar pressure model, space weather, gravity fields, DE405, DE421, DE424, leap seconds, Earth orientation |
| Ways to run | GUI, console (`--run`, `--batch`), Python API, Java API, MATLAB via Java |
| Bundled content | 164 script files (samples, tutorials, support scripts), user guide, reference guide, math, architecture, estimation and API documents, data file manager utility |

### 3.6 Shipped but off, alpha or not included

| Item | State |
| --- | --- |
| ExternalForceModel, ExtraPropagators, PolyhedronGravity, SaveCommand plugins | Shipped, not enabled in the startup file |
| TLE writer and other items in `samples/AlphaAndBetaFeatures` | Alpha |
| Optimal control (CSALT and EMTG plugins) | Commented out in the startup file and not in this build. Needs extra setup. Phase P7 |
| Initial orbit determination | Python functions, needs a working Python interface |

### 3.7 R2026a differences to account for

From the release announcement: exponential drag at any body, a revamped 2D ground track, the MSISE-00 atmosphere model, OpenFrames as the default 3D view with OrbitView converted to it, and better intrusion location. The announcement does not list every compatibility change.

## 4. How GMAT is built

- **Engine:** a `Moderator` coordinates factories, stored configuration, script interpreters and a `Sandbox` that runs clones of the user's objects. Results flow through a `Publisher` to subscribers (files and plots).
- **Extension:** features load as plugins listed in `gmat_startup_file.txt`.
- **API:** SWIG bindings expose engine classes, plus `LoadScript`, `RunScript`, `SaveScript`, `GetRuntimeObject`, `GetRunSummary` and object help.
- **Paths:** the startup file uses paths relative to the working directory.

Source size, measured from file sizes on the `main` branch of `nasa/GMAT` (not R2025a). These are rough raw line counts that include comments and blank lines, at an assumed 38 bytes per line.

| Part | Approximate raw lines |
| --- | --- |
| Engine (base, utilities, console) | 500,000 |
| Plugins | 225,000 |
| wxWidgets GUI | 150,000 |
| Tests, prototypes, CSALT and other | 185,000 |

NASA's 2013 verification paper gives about 440,000 non-comment lines of C++ for the system at that time.

**How NASA validated it (2013):** 10 full-time people for about 18 months, roughly 12,000 nightly script tests and 3,400 GUI tests, with STK, FreeFlyer and MATLAB as independent references. Most propagation comparisons agreed to under a meter.

## 5. Existing work

| Project | What it is | Notes |
| --- | --- | --- |
| [GMAT-Qt](https://github.com/dcajacob/GMAT-Qt) | Independent fork with a Qt 6 desktop, packages for macOS, Windows, Linux | Alpha (0.1.0-alpha.5), Apache 2.0. Its own notes say equivalence with stock GMAT is not verified for all missions. `src/qtgui` is a useful reference for connecting a new GUI to the engine |
| [GMAT-mcp](https://github.com/dcajacob/GMAT-mcp) | MCP server: isolated sessions, script edits, results, trade studies | Apache 2.0, same author, targets R2026a |
| [gmat-mcp-server](https://github.com/ginomoretta-creator/gmat-mcp-server) | MCP server that writes and runs scripts through `GmatConsole`, with docs search | ISC, small |
| [gmatpy](https://github.com/dcajacob/gmatpy) | Standalone Python packaging of the engine | Apache 2.0 |
| [Nyx](https://github.com/nyx-space/nyx), [ANISE](https://github.com/nyx-space/anise) | Rust astrodynamics and SPICE alternative | Nyx is **AGPL-3.0**. ANISE and hifitime are MPL-2.0. GMAT agreement claims are the project's own |

## 6. Ways to rebuild

| | A: new Rust app, keep C++ engine | Hybrid: A, then port modules | C: full Rust engine |
| --- | --- | --- | --- |
| What is new | UI, editor, AI, packaging | Same, then engine parts one at a time | Everything |
| Parity with GMAT | Inherited from the engine | Inherited, then re-proven per module | Must be proven from zero |
| Validation cost | Test the bridge and UI | Plus parity tests per port | Very high (see section 4) |
| Main risk | Bridge for live data | Two languages for a long time | Never reaching parity |

**Decided: A.** The C++ engine stays for good and no engine port is planned. The other columns are kept as the record of what was considered.

**Speed.** Rust is not faster than C++ by itself, since both compile to native code of the same speed class.

- The median sample run was 0.8 s. 18 of 123 successful runs took over 10 s, and 3 estimation cases passed the 90 s limit (section 9).
- A warm engine process helps short runs. The console took 0.48 s in total for a mission whose run time was 0.15 s.
- Parallel engine processes should help many runs, such as parameter sweeps, but not one long run. Not measured.
- Slow estimation cases would need profiling before any performance work. No profiling was done.

Smooth UI depends on the UI framework and on keeping the engine off the UI thread, not on the engine language.

## 7. Technical direction (proposals unless marked decided)

### 7.0 One command layer

This follows from the wish that an agent can control the whole app, plus the phone remote.

- A Rust core that does not depend on the UI exposes every app action as a typed command (open mission, edit resource, run, stop, read result, change view).
- The desktop UI, the in-app agent, an MCP server and the phone remote all call these same commands.
- Permissions, undo and the audit log live in this layer, so no client can skip them.
- The engine sits behind its own interface and runs as a separate process.

A feature is finished only when it is reachable as a command, not only as a button.

### 7.1 Connecting a Rust app to the engine

| Option | State | Trade-off |
| --- | --- | --- |
| Run `GmatConsole` as a subprocess | Tested | Simplest. Results only through files and log text |
| Python API worker process | Tested on 3.12 | Good object access. Adds a Python runtime |
| Custom C++ bridge (plugin or shim) talking to Rust over IPC | Untested, needs a source build | Best control, including live data |
| Link the C++ engine into the Rust process (`cxx`) | Untested | A crash or global engine state affects the whole app |

Lean: a **separate engine process**. The engine is built around a single Moderator, a crash stays contained, and its relative paths stay isolated.

**Biggest unknown for A:** live plot data and pause or stop during a run. NASA's source has `CInterfacePlugin` and `DataCallbackPlugin` (a subscriber with a callback), but neither is in the installed plugins. This should be the first spike, and it includes proving that GMAT builds from source on this Mac.

### 7.2 Rust UI framework

| Option | Code editor | 3D view | Notes |
| --- | --- | --- | --- |
| GPUI with [GPUI Kit](https://github.com/longbridge/gpui-kit) | Strong: tree-sitter highlighting, language server support, large files | No supported cross-platform custom 3D surface. Upstream `surface()` is reported as macOS only. Forks add more | Apache 2.0. GPUI is pre-1.0 (0.3.0). Has a webview crate that could host a web 3D view (untested) |
| Tauri 2 (Rust core, web UI) | Mature web editors (Monaco, CodeMirror) | Mature web 3D (three.js, CesiumJS) | UI is web code (usually TypeScript), not native Rust. Reports of a 60 fps cap and layout stalls in the macOS web view |
| egui | Basic | Straightforward with wgpu | All Rust, simpler look, immediate mode |
| iced | Basic | Possible with wgpu | All Rust, MIT |
| Slint | Limited | Possible | GPL, royalty-free or commercial licence |

Editor and 3D ratings for egui, iced and Slint come from general knowledge and light searching, not from testing.

**Decided: GPUI with GPUI Kit.** The unproven part is the 3D orbit view. Second spike: a 3D orbit view and a real code editor in one window at the target frame rate on macOS. If the 3D spike fails, come back to the owner before changing framework; the options then are a web view inside GPUI, a separate 3D window, or Tauri. The phone app cannot reuse GPUI views, so it needs its own interface.

## 8. AI harness and coding tool (proposals)

### 8.1 Agent loop

Draft or edit a script, check that it loads, run it in an isolated engine process, read results, fix, repeat, then show the change as a diff for approval.

Candidate tools for the agent:

- search the bundled help pages and sample scripts
- read and edit scripts
- check (load and parse only)
- run with a time limit and cancel
- read reports, ephemerides, run summary and object values
- list the fields of a resource type from the engine itself
- ask the user

**Success must not rely on the exit code.** A targeter that fails to converge still exits 0, so the harness has to read solver status and check goals.

### 8.2 Coding tool

Parity with the GMAT script editor, plus syntax highlighting, completion from engine field lists, errors shown on the line, a Python editor for user functions, diff review of AI edits and version history. A highlighting grammar for GMAT script would have to be found or written.

### 8.3 How to build the harness

| Option | Note |
| --- | --- |
| Own loop in Rust with the official `anthropic` crate | SDK is beta (0.4.0) and has no tool runner or MCP helpers, so the loop is written by hand |
| Claude Agent SDK as a helper process | Brings file editing, permissions, MCP and sessions. TypeScript or Python only, so it adds a runtime |
| GMAT tools exposed as an MCP server (`rmcp` crate) | The same tools serve the in-app agent, Claude Code and other MCP clients |

Lean, now that the agent is meant to be broad (edit files, run commands, control the app): expose the command layer as an MCP server and run the **Claude Agent SDK** as a helper process, so file editing, permissions and sessions are not rebuilt by hand. Not checked yet: the SDK's licence and terms inside an open source app, sign-in with the user's own key, and packaging its runtime inside a macOS app. It also adds a non-Rust runtime to an otherwise Rust app. If any of these is a problem, the fallback is a hand-written loop in Rust.

Current models: `claude-opus-5-6` (default choice), `claude-sonnet-5-6` (cheaper), `claude-haiku-5-5` (cheapest). Whether the app must also support other providers is open.

### 8.4 Safety points for later `security.md`

- GMAT scripts can call Python and MATLAB, include other files and write output to any path. Treat agent-written and downloaded scripts as untrusted code.
- Limit write locations, ask before running script calls into external code, and keep an audit log.
- Keep API keys in the OS keychain.
- A broad agent can run shell commands. Define permission modes, a sandbox and limits on what it can reach.
- The phone remote opens the app to the network. It needs device pairing, encrypted transport, device removal and limits on which actions can be triggered remotely.

## 9. Validation plan

- Pin one GMAT version as the reference.
- Run each sample in stock GMAT and in the rebuild, then compare reports, ephemerides and run summaries with numeric tolerances. Start strict and set tolerances per case from the first runs.
- Check solver convergence separately from exit status.
- GUI parity needs a screen-by-screen checklist, captured from the running R2025a app.
- The public repository has no obvious copy of NASA's large regression suite (only top-level folders were checked), so plan on building our own cases.

### Sample run on this Mac

Each of the 164 `.script` files under `samples/` was run with `GmatConsole` with a 90 second limit. This includes include files and samples that need missing software.

Result: **123 ran without error, 38 errored, 3 timed out.** "Ran without error" does not mean converged or numerically correct.

| Folder | Did not run | Why |
| --- | --- | --- |
| Top level | 7 of 86 | Python interface not loaded (3), external force model could not be created: its plugin is not enabled and it uses Python (2), atmosphere model not available in this build: MarsGRAM2005, NRLMSISE00 (2) |
| Navigation | 3 of 24 | Over 90 seconds (estimation) |
| NeedVF13ad | 13 of 13 | Commercial optimizer |
| OptimalControl | 9 of 9 | Plugin not in this build |
| NeedSNOPT | 3 of 3 | Commercial optimizer |
| NeedMatlab | 2 of 2 | MATLAB |
| AlphaAndBetaFeatures | 2 of 2 | Error in an include file of the alpha TLE writer |
| SupportFiles | 2 of 3 | Support scripts, not all meant to run alone |
| NeedOpenFramesInterface | 0 of 22 | |

Failure causes by folder follow the folder name, except top level and alpha, where the error text was checked.

**Run times** (Apple M3, wall time including engine start-up, 123 successful runs): median 0.8 s, 70 under 1 s, 35 between 1 and 10 s, 18 over 10 s. The slowest successful runs were estimation cases, up to about 60 s.

## 10. Risks and licensing

| Risk | Note |
| --- | --- |
| Name and branding | Apache 2.0 grants no trademark rights. Use a new name, no NASA logo, keep licence and notices |
| Commercial parts | SNOPT, VF13ad and MATLAB stay user supplied |
| Third party code and data | CSPICE, SOFA, textures and models each have their own terms. Check each before redistributing |
| AGPL | Using Nyx in the app would bring AGPL obligations |
| Source build on macOS | Unproven here, and it needs third party downloads |
| macOS packaging | NASA's GUI is not notarized. Our app should be signed and notarized |
| Upstream drift | NASA keeps releasing. A thin bridge and unchanged engine keep upgrades cheap |
| Scientific trust | Mission results must be labelled as unverified until the validation plan passes |

## 11. Decisions

Decided by the owner on 2026-12-22:

| Topic | Decision |
| --- | --- |
| Engine | Keep the C++ engine for good. No rewrite |
| App language and UI | Rust, GPUI with GPUI Kit (3D view to be proven by a spike) |
| Agent | Broad. Ideally the whole app can be used or controlled by an agent |
| Phone | Simple remote control, same Wi-Fi only |
| Platform for v1 | macOS first |
| Audience | Open source. Users bring their own AI key |

Assumed for the phone, not yet confirmed: view status and results, start and stop runs, message the agent, approve actions.

Open:

1. Reference version: R2025a (installed) or R2026a (latest). Suggestion: R2026a, after confirming it runs here.
2. AI provider: Claude only or several. Matters more for an open source app.
3. Agent harness: Claude Agent SDK or own Rust loop (section 8.3).
4. Phone app technology.
5. Product name.
6. v1 scope: which phases (P1 to P7) count as v1, and whether the phone remote is in it.
7. Project licence. Suggestion: Apache 2.0, which matches GMAT and GPUI.

## 12. What your doc list needs

| Doc | Ready from this research | Needs from you |
| --- | --- | --- |
| README.md | Structure is defined by your list | Nothing |
| product-scope.md | Features, risks, benchmarks starting points, audience | The problem as you see it, open items 1 and 2 |
| project-overview.md | Short feature list | Goals, success measures, v1 scope |
| architecture.md | Engine structure, bridge options, command layer proposal. Mark the engine bridge and 3D view as unproven, to confirm in P0 | Open items 1 and 3 |
| security.md | Script execution, shell and remote access risks | Open items 2 and 3 |
| project-structure.md | Nothing yet | Architecture first |
| build-plan.md | Phases P0 to P7. The two spikes are the first tasks, and docs are updated from their results | v1 scope (open item 6) |
| code-standards.md | Nothing yet | Stack decisions |
| development.md | Local tools: Rust 1.99.1, Xcode 27, CMake, Bun, Node. Mark the engine source build as unproven, to confirm in P0 | Nothing |
| library-docs.md | GPUI, GPUI Kit, candidate crates and licences | Open item 3 |
| ui-tokens.md, ui-rules.md, ui-registry.md | GUI surfaces list | Design direction |
| mobile.md | Simple remote control on the same Wi-Fi. GMAT itself has no mobile app | Open item 4, confirm the allowed actions |
| progress-tracker.md | Current phase: research | Nothing |

The docs come before code, so they do not wait for spike results.

Suggested order: project-overview, product-scope, architecture, security, build-plan, then the rest.

## Sources

- Local install: help pages, user guide, API guide, architecture specification, V&V paper, startup file, samples
- [nasa/GMAT](https://github.com/nasa/GMAT)
- [R2026a announcement](https://sourceforge.net/p/gmat/news/2026/04/announcing-gmat-r2026a-release/)
- [GMAT-Qt](https://github.com/dcajacob/GMAT-Qt), [GMAT-mcp](https://github.com/dcajacob/GMAT-mcp), [gmatpy](https://github.com/dcajacob/gmatpy), [gmat-mcp-server listing](https://lobehub.com/mcp/ginomoretta-creator-gmat-mcp-server)
- [GPUI Kit](https://github.com/longbridge/gpui-kit), [GPUI](https://github.com/zed-industries/gpui), [GPUI external surface discussion](https://github.com/zed-industries/zed/discussions/64849)
- [Tauri frame rate report](https://github.com/tauri-apps/tauri/issues/13978)
- [Nyx Space](https://github.com/nyx-space)
- crates.io for crate versions and licences (2026-12-22)
