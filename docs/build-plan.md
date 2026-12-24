# Build plan

## How to use this plan

Work the phases in order and take the lowest open task. A task is done only when its "done when" line has been checked with evidence. Add a task here before building anything the plan does not cover. Live status is in [progress-tracker.md](progress-tracker.md).

## Milestones

No fixed dates; dates are set once the first milestones show the pace.

| Milestone | Phases | What can be shown |
| --- | --- | --- |
| M1 Proven | P0 | GMAT built on Apple Silicon, live data in a window, agent loop on five providers |
| M2 Workbench | P1 | Write and run a mission with the agent |
| M3 See it | P2 | Orbit, ground track and XY plots |
| M4 Build without script | P3, P4 | Resources and mission trees with panels |
| M5 Full GMAT | P5, P6 | Estimation, events, optimizers, interfaces, optimal control |
| M6 v1.0 | P7 | Public release |
| M7 v2.0 | P8, P9 | Phone remote and tuning |

## P0 Foundations and spikes

Goal: prove the risky parts and set up checks. Depends on: these documents.

| ID | Task | Done when |
| --- | --- | --- |
| P0-01 | Public GitHub repository, licence, workspace skeleton, ignore file, commit size hook | Empty workspace builds; first commits are on GitHub with a noreply author email; a 16-file commit is refused; both workers build a crate with one real dependency offline from a worktree |
| P0-02 | CI: format, lint, tests, dependency check | A seeded lint warning, a disallowed licence and a 16-file commit each fail CI |
| P0-03 | Code smell and dead code limits | A seeded 80-line function and an unused function each fail CI |
| P0-04 | Docs lint and AI slop check on docs, comments and interface text | A seeded em-dash and banned word each fail CI |
| P0-05 | Secret scan | A seeded fake key fails CI |
| P0-17 | `scripts/one-at-a-time`, so builds and tests never run at once | A second build waits for the first, tested; `AGENTS.md` names it |
| P0-16 | Release workflow: a version tag builds the app and publishes it with checksums | A manual dry run produces the files without publishing |
| P0-06 | Get stock GMAT R2026a, record its CPU type, re-check the parity list | Differences noted in `scope/gmat-parity.md` |
| P0-07 | Stock baseline of all R2026a samples | Parity set, outputs and counts committed |
| P0-08 | Set numeric tolerances per value type (G1) | Tolerance file committed with a reason per type |
| P0-09 | Spike A: build the R2026a engine natively, no GUI, with checksummed downloads | Our build runs the Hohmann sample within tolerance |
| P0-10 | Spike B: engine host with plot and message receivers, pause and stop | XY and OrbitView scripts stream points (OrbitView with `OVtoOFI` not loaded); pause and stop work; a failed targeter is reported |
| P0-11 | Decide on a sandbox for run hosts | Decision and test recorded in `security.md` |
| P0-12 | Spike C: 3D orbit view and code editor in one GPUI window | With 100,000 points (proposed load), at most 1 frame in 100 is longer than 25 ms and drawing code takes at most 8 ms at the 99th percentile |
| P0-13 | Spike D: agent tool loop on all five providers | A multi-turn tool loop passes on each; provider library chosen |
| P0-14 | Which scripts need a stock plugin with no public source (OpenFrames and others), and can a prebuilt one load in our build (Q5) | Answer recorded per plugin |
| P0-15 | How much does GMAT's save change a hand-written script (Q14) | Diffs of 5 samples reviewed; decision recorded |

Exit: spikes A, B and C pass, or a changed plan is agreed with the owner.

## P1 Workbench and agent

Goal: features F1 to F4 and F10 to F12. Depends on: P0.

| ID | Task | Done when |
| --- | --- | --- |
| P1-01 | Engine protocol and host supervision | Killing a host ends the run as `run-error`; app stays open; the host runs under the sandbox profile in `security.md` |
| P1-02 | Action layer: mission, script, run, results | Every action has tests; agent and MCP tools are generated from it |
| P1-03 | Run records and outcomes | A non-converging sample ends `not-converged` |
| P1-04 | Main window, panels, theme | Matches `ui-tokens.md`; every control works by keyboard |
| P1-05 | Script editor | F2 checks pass |
| P1-06 | Output tree and report viewer | Every report from a run opens |
| P1-07 | Permissions, undo, audit log | Tests cover the full mode table including `forbidden` |
| P1-08 | Providers and Keychain | Each provider passes the loop test; no key appears in logs |
| P1-09 | Agent loop and panel | Agent repairs a seeded broken script and shows a diff |
| P1-10 | Pre-run check | Hostile fixtures are classed `external` |
| P1-11 | MCP server and bridge | An MCP client runs a mission and reads results in `ask` mode |
| P1-12 | Command line runs | A mission runs with no window |
| P1-13 | Our own `OpenFramesInterface`, `OpenFramesView`, `OpenFramesVector` and `OpenFramesSensorMask` resources, so the 98 GMAT samples that create them load | Samples using each of the four load and run, and saving the script keeps their settings |
| P1-14 | Ask tool in the agent chat (`ask_user`): a question card with choices and typed answers | The agent asks, waits and uses the answer; an answer never approves an action |
| P1-15 | Thinking effort in the agent chat (default, low, medium, high) and a collapsed thinking row | The choice reaches each provider that supports it and is saved |
| P1-16 | Session allow list with remove, and saved per-action rules | A rule changes what asks; no rule loosens `external` or `forbidden`, tested |
| P1-17 | Plan mode: the agent proposes a plan before it changes anything | Nothing changes until the user approves the plan, tested |
| P1-18 | Bypass mode: nothing asks. Only the user's click turns it on, it is remembered, a warning stays visible | `forbidden` stays refused and every action is logged, tested; no file in a workspace turns it on |
| P1-19 | Shell tool for the agent | Asks every time except in bypass; refused in `plan` and `read-only`, tested |
| P1-20 | The agent and MCP clients can write `.py` files | Each write asks and shows the diff, tested |
| P1-21 | The agent and MCP clients can undo the user's edits after asking | Each such undo asks, tested |
| P1-22 | Syntax colouring in the script editor | GMAT keywords, types, strings and comments are coloured |

## P2 to P6

| Phase | Goal | Depends on |
| --- | --- | --- |
| P2 | See results as plots | P1 |
| P3 | Edit resources without writing script | P1 |
| P4 | Build the mission sequence without writing script | P3 |
| P5 | Estimation, events, optimizers and interfaces | P4 |
| P6 | Optimal control, with no private or licensed part | P5 |

| ID | Task | Done when |
| --- | --- | --- |
| P2-01 | XY plot | Plotted points equal report values |
| P2-02 | Ground track | Matches stock GMAT on 3 samples |
| P2-03 | 3D orbit view with bodies, textures, camera | F5 checks pass |
| P2-04 | Animation, dynamic data display, tiling | Each GMAT control has an equivalent |
| P2-05 | Agent view actions and snapshots | Agent opens a plot and describes only read values |
| P3-01 | Field lists and generic forms from the engine | Every field of all 59 types is reachable |
| P3-02 | Designed panels for common types | Panels pass the review checklist in `ui-rules.md` |
| P3-03 | Resource tree actions | Add, clone, rename, delete, with undo |
| P3-04 | Help panel and search (F13) | Every panel opens its help page |
| P3-05 | Setting for field script names (always or on hover); ask before dropping typed, unapplied values | Both covered by window tests |
| P4-01 | Mission tree | Nested sequences edit and round-trip to script |
| P4-02 | Command panels for all 38 commands | Each sets its fields and saves |
| P4-03 | Script sync states | No text is lost without a prompt in any transition |
| P4-04 | Command summary | Values equal stock GMAT within tolerance |
| P4-05 | Solver panels and progress | Iterations show live |
| P4-06 | Mission tree filter categories follow GMAT's groups | Groups match the GMAT source |
| P4-07 | Add a GMAT function call from the menu | Inputs and outputs are read from the function file and can be edited; the script loads |
| P5-01 | Estimation and filtering | Tutorials 13 to 16 run |
| P5-02 | Event location | Contact and eclipse tutorial runs |
| P5-03 | Python functions and setup checks | Python samples run; a missing install is named |
| P5-04 | Stand-ins for VF13ad and SNOPT on open solvers; MATLAB when supplied | The 16 samples run with constraints met; the lunar flyby burn matches NASA's printed -0.0915 km/s within tolerance; the real solver is named in the run record |
| P5-05 | Optional plugins (external force, extra propagators, polyhedron gravity, save command, C interface, and MSISE-86 from GMAT-Qt once its terms are confirmed) | Each builds, loads and has one passing sample |
| P6-01 | Write the IPOPT backend so CSALT builds without SNOPT | NASA's CSALT test problems solve |
| P6-02 | Our optimal control plugin, matching NASA's script interface | The 9 samples load and solve; constraints met; compared with values NASA publishes |
| P6-03 | Optimal control panels | Same checks as F8 |

P5-04 starting point: Yukon gave a worse lunar flyby answer than NASA's printed VF13ad one (-0.1446 against -0.0915 km/s). Its own step 5 reached -0.0878 under one more limit, so test starting guesses and tighter settings, then IPOPT, before building the stand-ins (P5-04).

v1.0 waits for P6 (owner, 2026-12-23).

## P7 Release v1.0

Goal: a public release that meets G1 to G4. Depends on: P1 to P6.

| ID | Task | Done when |
| --- | --- | --- |
| P7-01 | Full parity run (G1) | All parity cases pass; exclusions listed with reasons |
| P7-02 | Agent evaluation (G3) | All in-scope tutorials pass on an OpenRouter and a DeepSeek model (11, or 12 once P5-04 passes); other models reported |
| P7-03 | Newcomer sessions (G2) | 3 of 3 finish in under 15 minutes |
| P7-04 | Performance budgets (G4) | Every budget in `architecture.md` met or changed with a reason |
| P7-05 | Unsigned release with first-open instructions (no Apple Developer ID) | A fresh Mac opens the app by following them |
| P7-06 | Licences, notices, security checklist | Checklist in `security.md` complete |
| P7-07 | Public repository and release | Tagged release with checksums |
| P7-08 | App bundle: app, engine host, engine and plugins, no GMAT data | The bundle runs a mission on a Mac without the source tree |
| P7-09 | Find the user's GMAT R2026a data, or ask for its folder | A found, chosen, missing and wrong-version install each behave, tested |
| P7-10 | Update check, automatic (can be turned off) and manual; download, verify our signature, Restart to update | A tampered download is refused; an older app updates itself in a test |
| P7-11 | Feedback form that opens a filled email | The email carries the app and macOS versions; the address is not in tracked files |
| P7-12 | Rename the product to Periapsis: app, window, folders, Keychain service | No user-visible `gmat-rebuild` is left; the repository keeps its name |
| P7-13 | Live provider tests on OpenRouter and DeepSeek | Both pass the tool loop; spend is at most 2 US dollars |
| P7-14 | App icon, GitHub Pages site with downloads, About links | The bundle has the icon; the site is live and its download works |

## v2

Goals: P8 lets a phone watch and control runs; P9 polishes what v1 users report. Both depend on P7.

| ID | Task | Done when |
| --- | --- | --- |
| P8-01 | Pairing and encrypted listener | A paired phone connects; a removed one cannot |
| P8-02 | Phone app screens and actions | Flows in `mobile.md` work on iPhone and Android |
| P9-01 | Tuning and tweaks | List agreed with the owner after v1.0 |

## Testing approach per phase

| Phase | Tested with |
| --- | --- |
| P0 | Seeded violations for checks; spike results written down |
| P1 | Unit tests, end-to-end against a real engine host, recorded provider replies, hostile fixtures |
| P2 | Value comparison against reports; image snapshots; frame timing |
| P3, P4 | Round trip: form edit, save, load in stock GMAT, compare |
| P5, P6 | Parity cases for the new samples and tutorials |
| P7 | Full parity, agent evaluation, newcomer sessions, security checklist |
| P8 | Pairing and removal tests on real devices |
