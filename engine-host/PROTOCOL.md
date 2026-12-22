# Engine host protocol

The host receives an already connected Unix `socketpair` file descriptor. It
does not open a socket or create a socket file. Every frame has this layout:

```text
uint32 little-endian length  (one type byte plus payload bytes)
uint8  type
bytes  payload
```

Control frames use type `16` and a UTF-8 JSON object payload of at most 1024
bytes. The supported actions are `{"action":"run"}`, `{"action":"pause"}`,
`{"action":"resume"}` and `{"action":"stop"}`. The host runs the script
supplied on its command line once. A `stop` received before `run` ends the
session at once: the host sends `end` with status `stopped` and
`engine_status` -1, and ignores any later `run`. A closed socket asks the host
to stop and then makes it exit. A frame with length 0 or a payload over 1024 bytes is a
protocol error: the host stops any active run and exits with a non-zero status.
When the socket descriptor argument is `0`, the host moves it to a
close-on-exec descriptor and attaches standard input to `/dev/null`.

GMAT only warns when an `#Include` file cannot be read and then runs without
it. The host treats that warning as a load failure: it sends `load-error` with
the include's line number and does not run. If the warning appears while the
mission runs (for example from a `GmatFunction` read at run time), the run
ends as `run-error` with `engine_status` -1 instead of `completed`.

Inside a `GmatFunction`, GMAT does not check for a stop while it runs commands.
A stop therefore takes effect only when the function returns, and a caller
needs its own stop timeout. Pause takes effect at the next plot frame the
function sends, and otherwise when GMAT next checks for it.

Host frames use JSON payloads unless noted otherwise:

| Type | Name | Payload |
| --- | --- | --- |
| 1 | `ready` | `{ "version": "R2026a" }` |
| 2 | `log` | `{ "text": "..." }` |
| 3 | `load-error` | `{ "message": "...", "lines": [12] }` |
| 4 | `run-state` | `{ "state": "loading\|running\|paused" }` |
| 5 | `solver-result` | `{ "name": "DC1", "status": "converged\|not-converged", "source": "engine-status\|engine-object\|message-history" }` |
| 6 | `end` | `{ "status": "completed\|load-error\|run-error\|stopped", "engine_status": 1, "plot_points_dropped": 0 }` |
| 7 | `plot-open` | `{ "name": "XYPlot1", "kind": "xy", "curves": ["Sat.Earth.Altitude"], "objects": [], "x_axis": "Sat.A1ModJulian", "y_axis": "Sat.Earth.Altitude" }` |
| 8 | `plot-points` | XY: `{ "name": "XYPlot1", "kind": "xy", "points": [{ "x": 21545.0, "y": [100.0] }] }`; OrbitView: `{ "name": "Orbit", "kind": "orbit-view", "points": [{ "epoch": 21545.0, "object": "Sat", "position": [7000.0, 0.0, 0.0], "velocity": [0.0, 7.5, 0.0] }] }` |
| 9 | `plot-end` | `{ "name": "XYPlot1", "kind": "xy", "dropped_points": 0 }` |

A plot number that is not finite is sent as `null`. The host batches up to 32 points in a `plot-points` frame. XY `y` values are in
curve order. OrbitView emits one point per object in each callback, with the
position and velocity supplied by GMAT. Plot frames use JSON escaping. The
frame length is bounded to 16 MiB by the host. Plot points are back-pressured through a bounded outgoing queue, so a slow
reader makes the engine wait without blocking the control reader. On `stop`,
queued plot frames are discarded and their points count toward
`plot_points_dropped` in `end`. Once `end` is queued, `stop` discards nothing.
The writer finishes a partly written frame before sending solver results and
`end`, and drains queued final frames on exit up to the 5-second deadline. If
the caller stays silent for five seconds after `stop`, the host gives up and
closes the channel.

If the reader is slow, the host may drop `log` frames. Once `end` is queued,
further `log` frames are dropped from the socket. `GmatLog.txt` in the
caller output folder keeps the full log. A failed solve marks every solver in
that run `not-converged`, since GMAT's failure messages do not identify which
solver produced them. The host also checks each solver block's own solver clone
after the run so `ShowProgress = false` blocks still report failure. Known gap:
a single solver block that runs again in a loop, fails, then converges, with
`ShowProgress = false`, is reported as `converged`. A solver block inside a
`GmatFunction` is not checked by that walk, because GMAT's function call does
not expose the function's commands as child commands, so its status comes only
from the global status and the message history. If a solver failure appears
in the log when no top-level solver is configured, the host emits a
`not-converged` result named `unknown`. The engine thread emits `run-state`
frames when each state takes effect, so no `plot-points` frame follows `paused`
until `resume` and no `run-state` frame follows `end`. While paused, the engine
waits without busy-looping until `resume` or `stop`.
