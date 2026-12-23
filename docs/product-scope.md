# Product scope

The full definition of what the app does. Summary and decisions: [project-overview.md](project-overview.md). Every GMAT resource and command: [scope/gmat-parity.md](scope/gmat-parity.md). Change this file before writing code that contradicts it.

## Problem

People who design missions with GMAT fight the tool. The owner's words: it is hard to use, and on a Mac it has a bad interface. Checked on 2026-12-22 with R2025a on an Apple Silicon Mac:

- NASA labels the macOS interface Beta and does not notarize it.
- The Python interface plugin failed to load because it expects one specific Python install.
- A solver that fails to converge still exits with code 0, so scripts and tools can report success wrongly.
- There is no built-in assistant to write, check or repair a mission.

## Solution

Keep GMAT's engine so the numbers stay GMAT's. Replace the interface with a native Mac app, and give an AI agent the same actions the user has, with approvals and an audit log.

## Who it is for

| Persona | Context | Main need |
| --- | --- | --- |
| Mission analyst | Uses GMAT on real work, on a Mac | Trustworthy results, fast iteration |
| Student or newcomer | First orbit transfer | Get a working mission without reading for a day |
| Scripter | Lives in GMAT script, runs sweeps | A good editor and automation |

## Principles

Same names as the overview: engine numbers only, prove success, one action layer, script is the record, familiar and clean, user in control, never freeze, local first.

## Core concepts

| Term | Meaning |
| --- | --- |
| Workspace | The folder the user opened; the agent writes only inside it |
| Mission | One GMAT script and its settings |
| Resource | An object created in a script |
| Mission sequence | The ordered GMAT commands |
| Run | One execution of a mission, with its record |
| Outcome | The verdict on a run, from engine and solver status |
| Action | One typed app operation, used by the interface, agent and MCP |
| Permission mode | `read-only`, `ask` or `auto` |

## Quality checks for every feature

- **Behavior:** unit and end-to-end tests, and the parity cases the feature touches.
- **Code smells:** the limits and watch list in [code-standards.md](code-standards.md), checked in CI.
- **AI slop:** code tells in [code-standards.md](code-standards.md); copy and visual tells in [ui-rules.md](ui-rules.md). Agent replies follow the writing style rules.
- **Security:** permission class and audit entry for each new action ([security.md](security.md)).

## Features

Status for every feature is `Not started`. Live status is in [progress-tracker.md](progress-tracker.md).

### F1 Workspace and mission files (P1)
- What: open a folder, create, open, save and reopen recent missions, several scripts at once.
- How: the workspace is a plain folder; missions stay ordinary `.script` files that stock GMAT can open.
- Why: G1, script is the record.
- Checks: a file saved by the app loads in stock GMAT; no write outside the chosen file without asking.

### F2 Script editor (P1)
- What: highlighting, completion, errors on the line, find and replace, go to line, comment and indent, Save-Sync and Save-Sync-Run, diff view.
- How: GMAT script grammar plus field lists read from the engine.
- Why: G2, G4; parity with the GMAT editor.
- Checks: typing stays inside the G4 frame limit on a 10,000 line file; completion never offers a field the engine rejects.

### F3 Run and monitor (P1)
- What: run, pause, stop, live messages, run status and a clear outcome.
- How: flow "Run a mission" in [architecture.md](architecture.md).
- Why: G4, prove success.
- Checks: a non-converged targeter shows `not-converged`; stop works during a long run; an engine crash shows `run-error` and the app stays open.

### F4 Results and output (P1)
- What: output tree, report files, ephemeris files, command summary (P4), run records.
- How: each run writes into its own folder with the engine version and script copy.
- Why: G1, real mission work.
- Checks: every shown number traces to a file or engine value from that run.

### F5 Plots and 3D (P2)
- What: 3D orbit view, ground track, XY plots, animation controls, dynamic data display, window tiling.
- How: the engine host receives plot data from GMAT and streams it to the app.
- Why: G1, G2.
- Checks: plotted points match the report values for the same run; the G4 limits hold while streaming; lines differ by more than color.

### F6 Resources tree and panels (P3)
- What: add, clone, rename, delete and edit every resource type, with "show script".
- How: forms built from the engine's field lists, with hand-made layouts for the common types.
- Why: G2, parity.
- Checks: every field of every type is reachable; invalid values show the engine's message next to the field; no form is an unlabeled list of raw field names.

### F7 Mission tree and script sync (P4)
- What: nested command sequence, insert, edit, delete, rename, view filters, command panels, command summary, four sync states.
- How: state machine "GUI and script sync" in [architecture.md](architecture.md). No automatic merge.
- Why: parity, script is the record.
- Checks: switching between tree and script never loses text without a prompt.

### F8 Solvers, estimation, events and optimal control (P4 to P6)
- What: differential corrector and Yukon optimizer, batch estimator, Kalman filter, smoother, simulator, contact, eclipse and intrusion location, CSALT and EMTG optimal control.
- How: engine plugins, with panels in the app. NASA does not publish its SNOPT, VF13ad or optimal control plugins, so ours stand in: open solvers under the same script names, and our own optimal control plugin on CSALT. fmincon needs the user's MATLAB.
- Why: parity.
- Checks: solver progress is visible; a stand-in solver is named on screen and in the run record; a missing part gives a message that names it.

### F9 External interfaces (P5)
- What: GMAT functions, Python functions, MATLAB and the C interface. The `FileInterface` resource gets its panel in P3.
- How: plugins loaded by the engine host; the app has a Python editor for user functions and setup checks.
- Why: parity.
- Checks: setup problems are reported before a run; calls into external code ask first ([security.md](security.md)).

### F10 AI agent (P1, grows each phase)
- What: a panel where the agent explains, writes and edits scripts, runs them, reads results, fixes errors and operates the app.
- How: flow "Agent turn" in [architecture.md](architecture.md). Each phase adds its actions as agent tools.
- Why: G3, user in control.
- Checks: every edit appears as a diff and can be undone; no success claim without a checked outcome; no invented numbers; replies follow the writing style rules.

### F11 Model providers and keys (P1)
- What: add a key for Claude, OpenAI, OpenRouter, DeepSeek or Gemini, choose a model, see token use.
- How: one adapter per provider; keys in the macOS Keychain.
- Why: open source users bring their own key.
- Checks: a key never appears in a file, log or transcript; a provider error names the provider and the cause.

### F12 Automation access (P1)
- What: the app's actions for other tools through MCP (Model Context Protocol, a standard way for AI tools to call programs), and command line runs without the window.
- How: the MCP server exposes the action layer under the same permission rules.
- Why: scripter persona, one action layer.
- Checks: an MCP client cannot do more than the in-app agent can.

### F13 Help and learning (P3)
- What: context help per panel, searchable reference, sample missions and tutorials.
- How: GMAT's help pages and samples, indexed locally for the user and the agent.
- Why: G2.
- Checks: every panel opens its help page; bundled files keep their licence notices.

### F15 Updates and feedback (P7)
- What: the app checks for a new version (at start, can be turned off, and from a menu), downloads it and offers Restart. A feedback form opens a filled email.
- How: GitHub releases, a download signed with our key; the user's own mail app sends the feedback.
- Why: owner's request.
- Checks: a download that fails the signature check is not installed; nothing is sent without the user's action.

### F14 Phone remote (v2, P8)
- What, how and limits: [mobile.md](mobile.md).

## Integrations

| System | Purpose | Direction | Auth | On failure |
| --- | --- | --- | --- | --- |
| AI providers | Agent | Out, HTTPS | User's API key | Show the cause; keep the session; editing and runs still work |
| GMAT engine | Every mission | Local process | None | Restart the engine host; mark the run `run-error` |
| Python | GMAT Python functions | Local | None | Name the missing install |
| MATLAB | Optional functions and fmincon | Local, user supplied | Its own licence | Feature is disabled with a reason |
| MCP clients | Automation | Local | Local token | Refuse the call |

## Out of scope

| Item | Reason | Revisit |
| --- | --- | --- |
| Phone app and remote, extra tweaks | Owner moved them to v2 | After v1.0 |
| Windows and Linux | macOS first | After v1.0 |
| Engine rewrite | Decided: keep the C++ engine | Not planned |
| Accounts, cloud runs, hosted AI | Local first | If users ask |
| Real-time operations or flight software | GMAT is a design and analysis tool | Not planned |

## Roadmap beyond v1

v2: phone app and remote (P8), tuning and tweaks (P9). Later ideas, not planned: Windows and Linux builds, parameter sweeps across many engine hosts, shared mission review.

## Risks

Open questions live in [progress-tracker.md](progress-tracker.md) (Q1 and on). Owner of every risk below: the maintainer.

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| R1 Full GMAT parity is very large for a small team | High | High | Phases that each ship something usable; engine features work by script from P1 |
| R2 3D view is hard in GPUI | Medium | High | Spike C in P0; fallbacks in [architecture.md](architecture.md) |
| R3 GMAT does not build natively on Apple Silicon | Medium | High | Spike A first; NASA ships a Mac package named x64 only |
| R4 Source-built engine differs from NASA's results | Medium | High | Parity suite with a stock baseline |
| R5 Agent reports wrong results as right | Medium | High | Outcome checks, engine numbers only, evaluation suite |
| R6 Models differ in agent quality | High | Medium | Gate G3 on OpenRouter and DeepSeek models, report the others |
| R7 Script or prompt content makes the agent do harm | Medium | High | Permission modes and checks in [security.md](security.md) |
| R8 GPUI and GPUI Kit are young and change | Medium | Medium | Pin versions, keep our own component layer |
| R9 Parts NASA does not publish must be rebuilt, with no stock reference on this Mac | Certain | High | Open solvers, our own plugin, checks on constraints and published results |
| R10 Name or branding confused with NASA | Low | High | New name, no NASA marks |
| R11 A stand-in solver converges to a worse answer than NASA's | Seen once | High | Compare with published values; try other starting guesses, tighter settings and IPOPT; name the solver with every result |

## Benchmarks

| Reference | Number measured | Our target |
| --- | --- | --- |
| Stock GMAT R2025a, Hohmann sample, console, Apple M3 | 0.15 s run, 0.48 s wall | Run time within 10 percent of the console (proposed) |
| Stock GMAT R2025a, 123 runnable samples | Median 0.8 s, 18 over 10 s, slowest about 60 s | No freeze on any of them |
| NASA lunar flyby tutorial, step 4, orbit insertion burn | -0.0915 km/s with VF13ad (printed by NASA); -0.1446 with Yukon at mapped settings | Stand-in matches NASA within tolerance |
| NASA 2013 verification of GMAT | Most propagation comparisons with other tools under 1 m | Parity is judged against stock GMAT, not other tools |
| GMAT-Qt, GMAT-mcp (independent projects) | Not measured | Learn from them; see [research](research/gmat-research-and-scope.md) |

## Glossary

| Term | Meaning |
| --- | --- |
| GMAT | NASA's General Mission Analysis Tool |
| Stock GMAT | NASA's unchanged release, used as the reference |
| Engine host | Our C++ process that loads the GMAT engine |
| Plugin | A GMAT library loaded at start that adds resources or commands |
| Propagate | Compute the spacecraft path forward in time |
| Targeter, optimizer | Solvers that vary inputs to reach goals or a best value |
| Converge | A solver reaching its goals within tolerance |
| Ephemeris | A file of positions over time |
| Estimation | Working out an orbit from tracking measurements |
| Parity set | The scripts used to compare the app with stock GMAT |

App terms are under "Core concepts" above.
