# Task P0-10b fix: stop, pause and plot writes

Worker: Codex (fix run).

## Goal

Fix the review findings on the plot streaming and pause work in `engine-host`. The first delivery builds and its tests pass, but a caller that is busy loses the end of the run.

## Files you may create or edit

- `engine-host/**` except existing files under `engine-host/patches`
- `scripts/build-engine-host`, `scripts/test-engine-host`
- `scripts/engine_host_tests/**` (new, for splitting the test script)
- `tests/fixtures/*.script`

## Read first

`.agents/tasks/P0-10b.md` (the original goal and "done when" lines still apply; its `../P0-09` and `../../third_party` paths are now `build/engine` and `third_party`), `engine-host/PROTOCOL.md`, the host sources, `docs/code-standards.md`.

## Findings

1. Stop loses the end frame. When the caller stops reading while a plot streams and then sends `stop`, `Channel::abort_pending_write` shuts the socket down, so no `end` frame arrives and the app cannot tell a stop from a crash. Reproduced 3 of 3 times: caller sleeps 10 s after `run`, sends `stop`, waits 1 s, reads; it gets 21 frames and then end of file. Fix the cause: the mission thread and the control thread must never block on the socket. One way is a bounded outgoing queue with its own writer thread. A full queue makes the engine wait (no silent loss). On `stop`, discard queued plot frames and count their points, finish any partly written frame, then send the solver results and `end`. Put a time limit on waiting for a caller that never reads again, so the host still exits.
2. Pause can block the control thread. `request_pause` calls `send_state`, which waits for the write lock while a plot write holds it. If the caller is not reading, a following `stop` is never read.
3. Race in the abort. The two pending flags can clear between the check and `shutdown`, which then closes a healthy channel.
4. Dropped points are under-counted: `HostPlotReceiver::append` returns early after `transport_failed` without counting the point.
5. Missing tests. Add: caller stops reading, then sends `stop`; the same with `pause` then `stop`. Both must get solver results where the mission has a solver, and an `end` frame with status `stopped` and the dropped count. Each test has a time limit so a hang fails instead of waiting.
6. `plot_receiver.cpp` is 518 lines and `scripts/test-engine-host` is 534. Both must be at most 500, with functions at most 60 lines.

## Done when

1. `sh scripts/build-engine-host build/engine` builds.
2. `sh scripts/test-engine-host build/engine` passes, including the earlier cases and the two new ones.
3. `sh scripts/lint-text` passes.
4. `PROTOCOL.md` says what happens to queued plot frames on `stop` and when the host gives up on a silent caller.

## Allowed shell commands

Any local command inside the project folder and temporary folders. Write only to the files listed above, `build/engine-host*` and temporary folders. Never open `.env`. Leave `build/engine/` and `third_party/` unchanged. No downloads, no installs, nothing that needs the network.

## Check commands

```bash
sh scripts/build-engine-host build/engine
sh scripts/test-engine-host build/engine
sh scripts/lint-text
```
