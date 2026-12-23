# Project overview

Status: being built. The product is named Periapsis (owner, 2026-12-23); the repository and some folders still use `gmat-rebuild` (P7-12).

## What it is

A macOS desktop app for space mission design. It runs the engine of NASA's GMAT (General Mission Analysis Tool) behind a new interface written in Rust, and adds an AI agent that can write, run, check and fix missions and operate the app. It is open source and users bring their own AI key. It is not a NASA product.

It exists because GMAT is hard to use, is harder still on a Mac where its interface is poor, and should be usable by an agent. It is meant for real mission work, so numbers must be trustworthy.

## Goals and success criteria

All four are measured at the v1.0 release. There is no fixed date.

| ID | Goal | Criterion | Measured by |
| --- | --- | --- | --- |
| G1 | Same results as GMAT | Every script in the parity set (samples and tutorials that stock GMAT R2026a runs on the reference Mac, an Apple M3) runs in the app, with each compared value inside its tolerance. Tolerances are set in P0 | Parity test suite |
| G2 | Easy for newcomers | 3 of 3 people new to GMAT finish the Simple Orbit Transfer tutorial in under 15 minutes (tester count proposed) | Timed sessions |
| G3 | Agent finishes tutorials | From a plain request and with no manual fix, the agent builds and solves 11 of the 12 tutorials (GMAT Users Guide chapters 5 to 16) on an OpenRouter and a DeepSeek model. Chapter 9 uses the private VF13ad solver and joins when a stand-in matches NASA's printed result | Scripted agent evaluation |
| G4 | Always responsive | While a mission runs, at most 1 frame in 100 is longer than 25 ms (a missed 60 Hz refresh), our drawing code takes at most 8 ms at the 99th percentile, and input is never blocked for more than 100 ms (for "60 frames per second, never freezes") | Frame timing log |

## Audience

| Who | Needs |
| --- | --- |
| Primary: engineers, analysts and students who design missions and find GMAT hard to use | Clear workflows, trustworthy numbers, speed |
| Secondary: newcomers learning mission design | A short path to a first working mission |
| Secondary: developers who extend the app | Readable code, one place to add an action |

## Principles

1. **Engine numbers only.** The agent reports only values it read from a run.
2. **Prove success.** An exit code is not success. Check solver convergence and goals.
3. **One action layer.** If a button can do it, the agent can do it.
4. **Script is the record.** Every change made in the interface can be seen as GMAT script.
5. **Familiar and clean.** GMAT users recognize the layout.
6. **User in control.** Approvals, diffs, undo and an audit log.
7. **Never freeze.** The interface does not wait on the engine or the network.
8. **Local first.** Nothing leaves the Mac except requests to the AI provider the user picked, the update check and feedback the user sends.

## Core concepts

| Term | Meaning |
| --- | --- |
| Workspace | The folder the user opened. It bounds what the agent may write |
| Mission | One GMAT script and its settings |
| Resource | An object created in a script, such as a spacecraft or force model |
| Mission sequence | The ordered GMAT commands after `BeginMissionSequence` |
| Run | One execution of a mission, with its own record |
| Outcome | The verdict on a run: `succeeded`, `not-converged`, `load-error`, `run-error`, `timed-out`, `cancelled` |
| Action | One typed operation of the app, such as `run.start`. Not a GMAT command |
| Permission mode | `plan`, `read-only`, `ask`, `auto` or `bypass` ([security.md](security.md)) |

Models in scope: Claude (default `claude-opus-5-6`), OpenAI, OpenRouter, DeepSeek and Gemini.

## v1 features

Detail: [product-scope.md](product-scope.md). Full GMAT inventory: [scope/gmat-parity.md](scope/gmat-parity.md).

F1 workspace and files. F2 script editor. F3 run and monitor. F4 results and output. F5 plots and 3D. F6 resources. F7 mission tree and script sync. F8 solvers, estimation, events and optimal control. F9 external interfaces. F10 AI agent. F11 model providers and keys. F12 automation (MCP and command line). F13 help and learning.

## v1 scope and out of scope

In v1: every GMAT feature in the parity list, and the agent.

| Out of v1 | Reason |
| --- | --- |
| Phone app and remote control | Moved to v2 by the owner |
| Extra tuning and small tweaks beyond the G4 limits | Moved to v2 by the owner |
| Windows and Linux | macOS first |
| Rewriting the GMAT engine | The engine is kept for good |
| Shipping SNOPT, VF13ad or MATLAB | Their licences. VF13ad and SNOPT scripts run on open solvers instead; MATLAB works when the user supplies it |
| MarsGRAM atmosphere | No open source found (proposed) |
| Hosted service or user accounts | Users bring their own key |

## Locked technical decisions

Changing one is a flagged event: log it in the tracker and fix every doc that assumed it.

| Decision | Choice | Reason |
| --- | --- | --- |
| Engine | NASA GMAT R2026a C++ engine, kept for good, in a separate process | Same maths as GMAT. A crash cannot take down the app |
| App | Rust with GPUI, through GPUI Kit | Smooth native interface |
| Layout | Like GMAT (Resources, Mission, Output), cleaner | GMAT users feel at home |
| Platform | macOS first | Owner's platform |
| Distribution | Open source, users bring their own key | Owner's choice |
| AI providers | Claude, OpenAI, OpenRouter, DeepSeek, Gemini | Owner's list |
| Agent | Own loop in Rust, able to use and control the whole app | Five providers rule out a single-vendor agent SDK |
| Scope | All GMAT features and the agent in v1; phone and tweaks in v2 | Owner's choice |
| Phone (v2) | Expo app on the same Wi-Fi | Owner's usual stack |
| Parts NASA does not publish | Use open code where it exists, else build our own that matches NASA's script interface | Owner's choice |
| GMAT data | Not shipped; the app uses the user's own GMAT R2026a | Owner's choice: the data files' licences are not confirmed |
| Signing | Releases are unsigned | No Apple Developer ID |
| Updates | Automatic and manual update check against GitHub releases, verified with our own key | Owner's choice |

## Doc map and reading order

[README.md](README.md) has the full table of docs. In short: this file and `product-scope.md` say what and why; `architecture.md`, `security.md` and `project-structure.md` say how; `build-plan.md` and `progress-tracker.md` say when and where we are; `code-standards.md`, `development.md` and `library-docs.md` say how to work; the three `ui-*` files and `mobile.md` cover the interface.

AI agents read in this order: `README.md`, this file, `progress-tracker.md`, then only what the task needs. Read `code-standards.md` before editing code, `security.md` before touching files, processes, keys or network, and the `ui-*` files before interface work.

## Writing style rules

- Simple English: short words, short sentences, active voice. Name the thing; give the number.
- Explain a technical term once, in the same line, or use the common word.
- No em-dashes, no emoji, no bold on every other phrase.

<!-- lint-text: off -->
| AI slop tell | Write instead |
| --- | --- |
| delve, leverage, utilize, harness, elevate, streamline | use, run, open, improve |
| seamless, robust, cutting-edge, game-changer, comprehensive solution | the concrete property ("retries 3 times") |
| "It's worth noting that", "In today's fast-paced world", "Let's dive in" | start with the point |
| "Not just X, but Y", "whether you're A or B" | state the fact once |
| Exactly three adjectives or benefits | list the true ones |
| Closing recap that repeats the section | end at the last new fact |
<!-- lint-text: on -->
