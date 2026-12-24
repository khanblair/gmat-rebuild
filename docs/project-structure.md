# Project structure

The repository holds the docs, the agent files, the workspace skeleton and CI. Entries marked `(planned)` do not exist yet.

## Rules for keeping this true

- Update this file in the same change that adds, moves or deletes a file or folder.
- Every listed entry has a one-line purpose.
- Planned entries are marked `(planned)`; remove the mark when the file lands.
- If this file and the disk disagree, the disk wins and this file is fixed.

## Root

```text
gmat-rebuild/
  AGENTS.md             rules every AI agent follows
  CLAUDE.md             the lead agent's build loop; imports AGENTS.md
  .agents/              task briefs (committed) and worker logs (ignored)
  Cargo.toml            Rust workspace
  Cargo.lock            exact versions, committed
  rust-toolchain.toml   pinned Rust version
  deny.toml             dependency and licence rules
  .env.example          names of test-only variables, no values
  .gitignore            ignored files
  LICENSE, NOTICE       Apache 2.0 and notices
  README.md             public front page
  .githooks/            commit size check
  .cache/               downloads, ignored by git
  spikes/               throwaway experiments, each its own workspace
  SECURITY.md           (planned) how to report; links docs/security.md
  crates/               Rust code
  engine-host/          build notes and patches; (planned) C++ program that loads GMAT
  engine-plugins/       (planned) our GMAT plugins
  engine-optimal/       CSALT on IPOPT without SNOPT (P6-01, unfinished; not built by CI)
  third_party/gmat/     NASA source at R2026a, fetched by script, never committed or edited
  assets/               brand/ (app icon source and images), fonts/; (planned) theme file
  site/                 the GitHub Pages site
  scripts/              commit size check, text check, CI tests, packaging, fetch, engine build and smoke test; (planned) parity
  .github/workflows/    CI checks, release and Pages
  tests/                (planned) parity, agent evaluation, end to end
  mobile/               (planned, v2) phone app
  docs/                 project documents
```

## Rust crates (only app-cli exists)

```text
crates/
  app-cli/              binary: command line runs (only --version so far)
  app-desktop/          binary: startup, windows, menus
    src/main.rs         entry point
    src/panels/         resources, mission, output, agent, messages
  ui/                   theme and shared components
    src/theme.rs        loads assets/themes/app.json
    src/components/     one file per component in ui-registry.md
  viz/                  orbit view, ground track, XY plot
    src/orbit/          3D view
    src/plot/           XY and ground track
  app-core/             the action layer
    src/actions/        one file per action group; the only action types
    src/permissions.rs  risk classes and modes
    src/audit.rs        audit log
    src/runs.rs         run state, records, outcomes
    src/undo.rs         undo steps
  script/               parsing for the editor
    grammar/            GMAT script grammar
  engine-protocol/      message types shared with the host
  engine-client/        starts and watches host processes
  agent/                loop, context, limits
  providers/            trait plus one file per provider
  mcp/                  MCP server and the stdio bridge binary
```

Dependencies point one way: `app-desktop` uses `ui`, `viz`, `agent`, `mcp`, `app-core`; `app-cli`, `agent` and `mcp` use `app-core`; `app-core` uses `engine-client`, `engine-protocol`, `script`; `engine-client` uses `engine-protocol`.

## Engine host (planned)

```text
engine-host/
  CMakeLists.txt             builds against third_party/gmat
  src/main.cpp               protocol loop
  src/plot_receiver.cpp      our GMAT PlotReceiver
  src/message_receiver.cpp   our GMAT MessageReceiver
  src/handlers/              load, run, objects, save, pre-run check
  patches/                   changes to GMAT source, only if unavoidable
```

## Our GMAT plugins (planned)

```text
engine-plugins/
  standin-optimizers/   VF13ad and SNOPT script names on open solvers
  optimal-control/      optimal control resources on CSALT with IPOPT
```

## Scripts, assets and tests (planned)

```text
scripts/
  fetch-deps          download native sources and check SHA-256
  build-engine        build GMAT and engine-host
  parity              run the parity set and compare
assets/
  themes/app.json     light and dark theme (values in ui-tokens.md)
  icons/  fonts/
tests/
  parity/             case list, baselines, tolerances
  agent-eval/         tutorial prompts and outcome checks
  e2e/                app core against a real engine host
  fixtures/           small and hostile sample scripts
```

## Documents

All in `docs/`; [README.md](README.md) maps them. `scope/` holds the parity list, `research/` the first research record, `archive/` (planned) old tracker rows.

## Generated files

| Path | Made by | Committed | Edit by hand |
| --- | --- | --- | --- |
| `Cargo.lock` | Cargo | yes | no |
| `tests/parity/baselines/` | `scripts/parity` with stock GMAT | yes | no |
| `target/`, `build/` | Cargo, CMake | no | no |

## Where tests go

Unit tests sit next to the code they test. Crate tests that use only public APIs go in `crates/<name>/tests/`. Tests that start an engine host go in `tests/e2e/`. Sample files go in `tests/fixtures/`.

## Naming rules

| Thing | Rule | Example |
| --- | --- | --- |
| Crates and folders | kebab-case | `engine-client` |
| Rust and C++ files | snake_case | `plot_receiver.cpp` |
| Types | UpperCamelCase | `RunOutcome` |
| Actions | `group.verb` | `run.start` |
| Documents | kebab-case | `code-standards.md` |
| Task IDs | phase and number | `P0-03` |

## Shared and special files

- `crates/app-core/src/actions/`: the only definition of actions; agent and MCP tools come from it.
- `crates/engine-protocol/`: the only definition of host messages.
- `assets/themes/app.json`: the only home of color values in code.
- `~/Library/Application Support/gmat-rebuild/`: user settings and state, outside the repository.
