<img src="assets/brand/periapsis.svg" width="88" alt="">

# Periapsis

A new macOS interface for NASA's General Mission Analysis Tool (GMAT), with an AI agent that writes, runs and checks space missions.

[Website](https://khanblair.github.io/gmat-rebuild/) and [downloads](../../releases).

> **Status:** early development. Not for flight operations. The app is called Periapsis; the repository keeps the name `gmat-rebuild`.

This is an independent project. It is not affiliated with or endorsed by NASA.

## Why

GMAT is powerful but hard to learn, and it is hardest to use on a Mac. This project keeps GMAT's C++ engine, so the mathematics stays the same, and builds a new app around it.

## What version 1 will do

- Open, edit and run GMAT scripts, and say plainly when a solver did not converge
- Build missions with resource and mission trees that stay in step with the script
- Show XY plots, ground tracks and a 3D orbit view
- Solvers, estimation, event location and optimal control
- An AI agent that can use the whole app, with permissions, diffs and undo
- Use your own AI key: Claude, OpenAI, OpenRouter, DeepSeek or Gemini
- MCP server and command line runs

A phone remote is planned for version 2.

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

Detail: [docs/architecture.md](docs/architecture.md).

## Downloads

Every change merged to `main` is published on the [Releases page](../../releases) with its checksums, once its checks and build pass. Releases are for Apple Silicon Macs, need your own NASA GMAT R2026a, and are not signed or notarized: the release page says how to open the app the first time. While the version starts with 0 they are marked pre-release.

## Building from source

Setup and commands are in [docs/development.md](docs/development.md). The build steps arrive during the first phase.

## Project documents

| Document | What it covers |
| --- | --- |
| [Overview](docs/project-overview.md) | Goals, audience, scope and decisions |
| [Build plan](docs/build-plan.md) | Phases and tasks |
| [Progress](docs/progress-tracker.md) | Where the project is now |
| [Parity list](docs/scope/gmat-parity.md) | Every GMAT feature to cover |
| [Security](docs/security.md) | Threats and protections |

The code is written by AI agents and reviewed before merging. Their rules are in [AGENTS.md](AGENTS.md) and [CLAUDE.md](CLAUDE.md).

## Licence

[Apache 2.0](LICENSE). See [NOTICE](NOTICE) for the GMAT notice.
