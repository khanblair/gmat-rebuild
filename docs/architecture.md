# Architecture

Status: designed, not built. Anything marked "confirm in P0" rests on research, not on a working prototype. Security detail lives in [security.md](security.md).

## Stack (locked)

| Part | Choice |
| --- | --- |
| Desktop app | Rust, GPUI through GPUI Kit |
| Engine | NASA GMAT R2026a C++ engine, built from source |
| Engine host | Small C++ program of ours that loads the engine |
| Agent | Our own loop in Rust, several providers |
| Automation | Model Context Protocol (MCP) server |
| Local data | Files and SQLite |
| Phone (v2) | Expo ([mobile.md](mobile.md)) |

## System diagram

```text
  MCP clients (Claude Code, others)              AI providers
            |  stdio, then local socket               ^  HTTPS
            v                                         |
+------------------------ Desktop app (Rust) ---------+----------------+
|   app-desktop, ui, viz          agent, providers            mcp      |
|            \                          |                     /        |
|             +----------- app-core: the action layer -------+         |
|                  permissions, undo, audit, run records               |
|                              engine-client                           |
+----------------------------------|-----------------------------------+
                      local socket (engine-protocol)
             +---------------------v----------------------+
             | Engine host (C++)                          |
             | GMAT engine and plugins                    |
             | our PlotReceiver and MessageReceiver       |
             +---------------------|----------------------+
                     mission folder and GMAT data files
```

## Processes

| Process | Job | On failure |
| --- | --- | --- |
| Desktop app | Interface, actions, agent, MCP | User restarts |
| Session host, one per open mission | Load the script, answer object and field questions, save the script | Restarted, script reloaded, user told |
| Run host, one per run | Execute one run and stream data | Not restarted; the run ends `run-error` |
| MCP bridge, started by an MCP client | Pass stdio to the app's socket | Client restarts it |

GMAT holds one engine state per process, so each host does one thing at a time. Separate run hosts keep crashes contained and allow parallel runs. After a run ends, its host stays open for command summaries (`results.command_summary`): only the newest one, for 10 idle minutes at most; a new run, a mission switch or quitting closes it.

## Modules and ownership

| Module | Owns | Exposes |
| --- | --- | --- |
| `app-desktop` | Startup, windows, menus | Nothing |
| `app-cli` | Command line runs without the window | Nothing |
| `ui` | Theme and shared components | Components |
| `viz` | 3D orbit view, ground track, XY plot | Views fed by plot events |
| `app-core` | Actions, permissions, undo, audit, runs, workspace | Action registry, events |
| `script` | Parsing GMAT script for the editor | Highlight, outline, completion |
| `engine-protocol` | Messages between app and host | Types |
| `engine-client` | Host processes | Async API |
| `agent` | Agent loop, context, tool calls | Sessions and events |
| `providers` | One adapter per AI provider | A `Provider` trait |
| `mcp` | MCP server and bridge | Tools built from the action registry |
| `engine-host` (C++) | GMAT | The protocol only |
| `engine-plugins` (C++) | Our GMAT plugins: stand-in optimizers, optimal control | Script resources |

Rule: `ui`, `agent` and `mcp` reach the engine only through `app-core` actions.

## The engine seam

GMAT's own interface connects to the engine through two abstract classes in the R2026a source: `src/base/executive/PlotReceiver.hpp` (orbit and XY plot data) and `src/gmatutil/util/MessageReceiver.hpp` (messages). Our host implements both and sends the data to the app. Pause and stop use `Moderator::ChangeRunState` and `GetUserInterrupt`. NASA's interface code in `src/gui/` shows how each screen reads and writes objects. R2026a also converts OrbitView to OpenFrames through the `OVtoOFI` plugin, which may bypass `PlotReceiver` (Q5). Confirm both in P0 (spike B).

Fallbacks: NASA's `DataCallbackPlugin` or `CInterfacePlugin`, or our own subscriber plugin. NASA source is never edited in place; an unavoidable change is a patch file in `engine-host/patches/`.

## Internal communication

| Path | How | Errors and retry |
| --- | --- | --- |
| Interface, agent, MCP to `app-core` | Async calls | Typed errors, no automatic retry |
| `app-core` to views | Event stream | A slow view drops old plot frames, never run state |
| `engine-client` to host | Unix domain socket, length-prefixed messages; plot data binary (confirm in P0) | A dead host fails waiting calls; runs are not retried |
| Agent to provider | HTTPS, streaming | Retry rate limits and server errors with backoff, 3 times (proposed). Never repeat a tool call that already ran |
| MCP client to app | MCP over stdio through the bridge | Refusals come back as tool errors |

## Key flows

### Run a mission
1. `run.start` reaches `app-core`.
2. The session host lists external calls and output paths; `app-core` asks if the rules require it.
3. A run folder is made. It keeps a copy of the script and the record with the engine version. The run host can write only its `output/` subfolder, so a script cannot change the record.
4. A run host loads the mission from its own folder, so includes and data files resolve as in GMAT, and writes output to the run folder. GMAT only warns about a missing include, so the host treats that warning as a load failure. A load failure ends the run as `load-error` with line numbers.
5. The host streams messages and plot data.
6. At the end the host reports each solver's status. `app-core` sets the outcome: a solver that did not converge gives `not-converged`, even when GMAT reports success.
7. The record is saved and views update.

### Agent turn
1. The user's message is added to the session.
2. The agent sends the system prompt, the tool list from the action registry and the history.
3. The reply streams into the panel.
4. For each tool call: check arguments against the schema, classify the risk, then allow, ask or refuse, run the action and return the result or error to the model.
5. Repeat until the model ends or a limit is hit (steps, time, tokens).
6. Show what changed, with diffs and run outcomes. If the provider fails, finished edits stay visible and can be undone.

### Edit through a form
1. The form sends `resource.set` to the session host.
2. The host sets the value on the GMAT object, which checks it.
3. `app-core` changes only the script line that assigns that field, or adds one after the last line of that resource, records an undo step and reloads the script.

GMAT's save never rewrites the user's file (checked on R2026a, P0-15). On a hand-written script it turned Keplerian elements into Cartesian ones, dropped the inline comment on a line it replaced, regrouped statements by resource type and grew 32 lines to 125. Full-line comments survived in all five test scripts. Saving through GMAT is offered only as an export.

## State machines

### Run
`queued` to `loading` to `running`, which can go to `paused` and back, then `stopping`, then `ended` with an outcome.

| Event | From | To | Side effect |
| --- | --- | --- | --- |
| start | queued | loading | Run folder and host created |
| loaded | loading | running | Plot views open |
| pause, resume | running, paused | paused, running | Engine state change |
| stop or time limit | loading, running, paused | stopping | Host asked to stop, then killed after 5 s (proposed) |
| finished, failed, host exit | any live state | ended | Outcome set, record saved |

### Agent turn
`idle`, `streaming`, `awaiting-approval`, `running-tool`, `ended` (`done`, `stopped`, `limit`, `error`). Stop cancels the reply and any run this turn started.

### Script sync (as in GMAT)
`synchronized`; a form edit gives `gui-modified`; a text edit gives `script-modified`; both give `unsynchronized`. In `unsynchronized` the user picks which side wins. No automatic merge.

## Data model

| Entity | Key fields | Rules |
| --- | --- | --- |
| Mission | path, content hash | The file is the truth |
| Run | id, mission path, script hash, engine version, state, outcome, start and end | Index by mission and start time |
| AgentSession | id, workspace, provider, model | |
| Turn | session id, seq (unique together), role, provider blocks | Append only; provider data is stored exactly as received |
| ToolCall | turn, action, arguments, risk, decision, result | |
| AuditEntry | time, actor, action, argument digest, decision, result | Append only; only the user can clear the log, from settings |
| ProviderConfig | id, kind, base URL, default model | The key is in the Keychain |

Stored times are UTC and shown in local time. Mission epochs keep GMAT's time system (A1, TAI, UTC, TT, TDB) and are never converted silently. Deleting a session or run removes it; audit entries stay.

## API

Actions are named `group.verb`. Types are defined once in `app-core` (actions, events) and `engine-protocol` (host messages). Agent tools and MCP tools are generated from `app-core`.

| Group | Actions |
| --- | --- |
| `mission` | new, open, save, check |
| `script` | read, edit, search |
| `resource` | list, get, add, set, rename, remove |
| `sequence` | list, insert, set, move, remove |
| `run` | start, pause, resume, stop, status, list |
| `results` | list, read, progress, command_summary |
| `view` | open, arrange, snapshot |
| `help` | search |
| `session` | ask_user |

The `view` group is three agent tools (`view_open`, `view_arrange`, `view_snapshot`) answered by the window, not `app-core` actions, so MCP clients do not have them. They change no file and every permission mode allows them. The window answers them; `view_open` shows plots and reports of the open run only, and `view_snapshot` returns the numbers the window draws.

Events: `run.state`, `run.message`, `run.plot_data`, `mission.changed`, `approval.requested`, `agent.delta`.

## Files on disk

| Path | Contents | Writer |
| --- | --- | --- |
| Workspace folder | `.script`, `.gmf`, user files | User, agent |
| `<workspace>/.gmat-rebuild/runs/<id>/` | Script copy, `record.json` | `app-core` |
| Same folder, `output/` | Reports, ephemerides, messages | Engine host |
| `~/Library/Application Support/gmat-rebuild/settings.toml` | Settings | App |
| Same folder, `state.db` | Sessions and run index | `app-core` |
| Same folder, `audit.jsonl` | Audit log | `app-core` |
| macOS Keychain | API keys | App |
| App bundle | Engine, plugins, GMAT data | Build |

The host sets GMAT's output path to the run folder. Backups are the user's (git recommended for missions).

The app bundle is not built yet (the release package holds `app-cli` only). `engine-host` and `openframes-save` hold an absolute library path into `build/engine`, so the bundle step must rewrite it.

## Performance budgets (proposed)

| Path | Metric | Budget | Measured by |
| --- | --- | --- | --- |
| Interface during a run | Late frames (over 25 ms); our paint time, 99th percentile | 1 in 100; 8 ms | Frame timing log (G4) |
| Input | Longest block | 100 ms | Frame timing log |
| App start | Time to usable window | 2 s | Timed cold start |
| Run start | Click to engine running | 500 ms (the console adds about 0.3 s) | Run record |
| Run time | Against `GmatConsole` | At most 10 percent slower | `scripts/measure-run` |
| Editor | Keystroke to screen, 10,000 lines | 16.7 ms | Editor benchmark |
| Plots | Points drawn at 60 frames per second | Set in spike C | Plot benchmark |

Measured on 2026-12-23 (Apple M3, release build):

| Path | Result | Limit of the measurement |
| --- | --- | --- |
| Run time | Median of 8 samples 1.0 percent faster than `GmatConsole`, worst 4.5 percent slower. Met | `app-cli`, not the window; 3 runs per tool |
| Run start | The shortest sample takes 0.13 s from start to end in `app-cli`, so the engine starts well within 500 ms from the command line | Click to engine running in the app is not measured |
| Editor, 10,000 lines | Text change for one keystroke under 2 microseconds; a line lookup near the end about 70 microseconds | Model only; layout and drawing are not timed |

Not yet measured in the app: late frames, paint time, longest input block, app start time.

## Key decisions and trade-offs

| Topic | Options | Choice | Given up |
| --- | --- | --- | --- |
| Engine | Rewrite in Rust; keep; keep then port | Keep | A memory-safe core |
| Bridge | Link into the app; separate C++ host; console; Python worker | Separate C++ host | A protocol to maintain |
| Interface | GPUI; Tauri; egui; iced; Slint | GPUI | Mature web editor and 3D libraries |
| 3D view | Metal or wgpu drawn to a pixel buffer shown with GPUI `surface()` (macOS); web view (`gpui-webview`); separate window | Decide in spike C, in that order of preference | |
| Agent | Claude Agent SDK; own loop | Own loop (five providers) | Ready-made file tools and permissions |
| Form edits | Edit text directly; edit engine objects and save | Edit text directly, with the engine checking values | A line editor of our own to write and test |
| Phone | v1; v2 | v2; keep `app-core` free of transport | Remote use in v1 |

## Automated quality checks

On every pull request: format check, lint with warnings as errors, tests, dependency check, `engine-host` build, docs lint, and a check for banned words and em-dashes in docs and interface strings. The parity suite runs nightly. The agent evaluation costs money and is started by hand. Rules are in [code-standards.md](code-standards.md); tasks are in [build-plan.md](build-plan.md).
