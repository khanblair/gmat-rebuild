<img src="assets/brand/periapsis.svg" width="88" alt="">

# Periapsis

A native macOS workbench for space mission design. It runs the engine of NASA's General Mission Analysis Tool (GMAT) R2026a, its C++ code unchanged, behind a new interface written in Rust, with an AI agent that writes, runs and checks missions.

[Website](https://khanblair.github.io/gmat-rebuild/) · [Download](../../releases) · [Documentation](docs/README.md) · [Progress](docs/progress-tracker.md)

> **Status:** early development, not for flight operations. The app is called Periapsis; the repository keeps the name `gmat-rebuild`. This is an independent project, not affiliated with or endorsed by NASA.

![The main window: resource tree, script editor, messages and agent panel](site/screenshots/script.webp)

## Contents

- [Why this exists](#why-this-exists)
- [Tour](#tour)
- [What it does](#what-it-does)
- [The agent](#the-agent)
- [Privacy and safety](#privacy-and-safety)
- [Install](#install)
- [Build from source](#build-from-source)
- [How it fits together](#how-it-fits-together)
- [How the numbers are checked](#how-the-numbers-are-checked)
- [What is not done yet](#what-is-not-done-yet)
- [Project documents](#project-documents)

## Why this exists

GMAT is a capable, open source mission analysis system from NASA Goddard Space Flight Center. It is also hard to learn, and hardest to use on a Mac. Periapsis keeps the part that matters, the engine and its mathematics, and replaces the rest: the editor, the trees, the plots, the run records and the automation around them.

## Tour

### See the orbit while the mission runs

The 3D view, ground tracks and XY plots fill in while GMAT propagates. Each plot has a data table and can be replayed.

![3D orbit view of a transfer from low Earth orbit to geostationary radius](site/screenshots/orbit.webp)

![Ground track of an inclined low Earth orbit on GMAT's Earth map](site/screenshots/ground-track.webp)

![XY plot of orbit radius against elapsed days](site/screenshots/xy-plot.webp)

### Know whether the solver converged

GMAT exits successfully even when a targeter fails. Periapsis reads the solver status and says so. A run record lists each goal, what was wanted, what was reached and by how much it missed, with the burns the solver chose.

![Run record of a converged transfer with both goals met](site/screenshots/run-record.webp)

![Run record of a targeter that did not converge after three iterations](site/screenshots/not-converged.webp)

### Script and forms stay in step

Edit the script or edit a resource in its form; the other follows. A load error is shown on the line that caused it.

![Load error marked on line 10 of the script](site/screenshots/load-error.webp)

![Form for a spacecraft with its epoch and orbit state](site/screenshots/resource-form.webp)

### An agent that asks first

Before the agent edits a file you see the change as a diff and allow or deny it. An allowed edit can be undone.

![Approval card showing a one line change to the solver iteration limit](site/screenshots/agent-approval.webp)

*Taken with a scripted test provider in place of a live model. The card and the diff are the app's own.*

![Menu of the five permission modes](site/screenshots/permission-modes.webp)

![Permission settings with saved rules per action](site/screenshots/permissions.webp)

![Provider settings for five AI providers](site/screenshots/providers.webp)

### Light and dark

![The orbit view in the light theme](site/screenshots/light.webp)

## What it does

**Missions**

- Opens, edits, saves and runs GMAT scripts, with completion and help from GMAT's own pages
- Resource and mission trees: add, clone, rename and delete resources and commands, written back to the script
- Run, pause, resume and stop; several runs are kept with their records, files, reports and logs
- Opens GMAT's sample missions as copies

**Results**

- XY plots, ground tracks, a 3D orbit view and data displays, with replay and data tables
- Report files, engine messages filtered by errors and warnings, and solver progress above the messages

**Automation**

- An AI agent that works through the same actions as the interface
- A Model Context Protocol (MCP) server, so an outside client such as a coding agent can read and run missions under the same permission rules (the bridge program is built from source)
- A command line runner, `app-cli`, for runs without a window (built from source)

**Settings**

- Theme, density, editor, agent, providers, permissions, GMAT folder and plugins, shortcuts, data and update check

## The agent

Bring your own key for Claude, OpenAI, OpenRouter, DeepSeek or Gemini. You choose how much the agent may do:

| Mode | What it may do |
| --- | --- |
| Plan | Reads, then proposes a plan. Changes nothing until you approve it. |
| Read-only | Reads scripts and results. Refuses edits and runs. |
| Ask (default) | Reads freely and asks before every edit and run. |
| Auto | Edits and runs clean missions on its own. Asks for anything that reaches outside your workspace. |
| Bypass | Does not ask. Off unless you turn it on, and marked in red while it is on. |

Every action is written to an audit log. A mission that could write outside the workspace or run other programs is found by a check before the run and always treated as external. The agent's behaviour with live providers is still being proven; it is tested against local stand-ins.

## Privacy and safety

- API keys are stored in the macOS Keychain, never in a file or a log.
- Version 1 opens no network port and sends no telemetry.
- What goes to the AI provider you choose: the conversation, and the script and result text the agent reads. The provider's terms apply.
- Every run starts in a sandbox that limits what a mission script can reach.

Detail and known limits: [docs/security.md](docs/security.md).

## Install

You need a Mac with Apple Silicon, macOS 14.5 or later, and your own copy of [NASA GMAT R2026a](https://sourceforge.net/projects/gmat/). The release does not include GMAT's data files.

1. Download the newest zip from the [Releases page](../../releases). Each release lists its SHA-256 checksum; compare it with `shasum -a 256 <file>.zip`.
2. Unzip it and move Periapsis to your Applications folder.
3. Open it once. macOS blocks it, because the app is not signed or notarized.
4. Open System Settings, Privacy & Security, and choose Open Anyway.
5. In Periapsis, open Settings, GMAT engine, and choose your GMAT folder.

While the version starts with 0, releases are marked as pre-releases.

### Keys

| Keys | Action |
| --- | --- |
| Cmd+N, Cmd+O, Cmd+S | New, open, save |
| Cmd+R, Cmd+. | Run, stop |
| Cmd+B, Cmd+Shift+A, Cmd+J | Show or hide the outline, agent panel, messages |
| Cmd+1 to Cmd+4 | Move to outline, work area, agent, messages |
| Ctrl+Tab, Cmd+W | Next tab, close tab |
| Cmd+, and F1 | Settings, help |

## Build from source

Requirements: Apple Silicon, Xcode, CMake 3.19 or later, Ninja, and Rust through `rustup` (the version is pinned in `rust-toolchain.toml`). The first engine build takes a long time and several gigabytes of disk.

```sh
git clone https://github.com/khanblair/gmat-rebuild.git
cd gmat-rebuild
sh scripts/fetch-deps                       # GMAT R2026a source and libraries, checksummed
sh scripts/build-engine                     # GMAT engine into build/engine
sh scripts/build-engine-host build/engine   # the host process around it

GMAT_HOST="$PWD/build/engine-host/engine-host" \
GMAT_ENGINE="$PWD/build/engine/gmat" \
cargo run -p app-desktop
```

Checks and everyday commands are in [docs/development.md](docs/development.md).

## How it fits together

```text
   desktop app (Rust, GPUI)      AI agent      MCP and command line
              \                     |                 /
                        one action layer
                               |
          engine host, one process per mission or run
                               |
                  GMAT R2026a engine (C++)
```

The interface, the agent and MCP clients reach the engine only through the same actions, so one set of permission rules covers them all. GMAT keeps global state, so each mission or run has its own engine process: a crash ends that run, not the app. NASA's source is not edited. Detail: [docs/architecture.md](docs/architecture.md).

## How the numbers are checked

The reference is stock GMAT R2026a. The Apple Silicon build made here is compared with stock GMAT on its 162 sample missions, within a tolerance recorded for each kind of value. The 15 samples with noisy output are not judged on numbers. See [tests/parity](tests/parity/baseline/README.md).

## What is not done yet

- Not every GMAT feature has a screen. The [parity list](docs/scope/gmat-parity.md) tracks each one.
- Optimal control is not finished.
- Orbit views do not label burns or show the Sun line.
- Releases are not signed or notarized, and the app does not install updates by itself.
- A phone remote is planned for version 2.

## Project documents

| Document | What it covers |
| --- | --- |
| [Overview](docs/project-overview.md) | Goals, audience, scope and decisions |
| [Architecture](docs/architecture.md) | Crates, processes and the engine seam |
| [Build plan](docs/build-plan.md) | Phases and tasks |
| [Progress](docs/progress-tracker.md) | Where the project is now |
| [Parity list](docs/scope/gmat-parity.md) | Every GMAT feature to cover |
| [Security](docs/security.md) | Threats and protections |
| [UI rules](docs/ui-rules.md) | How the interface behaves |

The code is written by AI agents and reviewed before merging. Their rules are in [AGENTS.md](AGENTS.md) and [CLAUDE.md](CLAUDE.md). Problems and questions go to [GitHub issues](../../issues).

## Licence

[Apache 2.0](LICENSE). See [NOTICE](NOTICE) for the GMAT notice.
