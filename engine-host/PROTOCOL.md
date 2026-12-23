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
`{"action":"resume"}`, `{"action":"check"}`, `{"action":"describe"}`,
`{"action":"stop"}`, `summary` (see Command summary below) and `sequence` (see
Mission sequence below). The host runs the script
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
| 7 | `plot-open` | `{ "name": "XYPlot1", "kind": "xy", "curves": ["Sat.Earth.Altitude"], "objects": [], "x_axis": "Sat.A1ModJulian", "y_axis": "Sat.Earth.Altitude" }`; orbit-view and ground-track opens may add `"central_body": "Earth"`, see below |
| 8 | `plot-points` | XY: `{ "name": "XYPlot1", "kind": "xy", "points": [{ "x": 21545.0, "y": [100.0] }] }`; OrbitView: `{ "name": "Orbit", "kind": "orbit-view", "points": [{ "epoch": 21545.0, "object": "Sat", "position": [7000.0, 0.0, 0.0], "velocity": [0.0, 7.5, 0.0] }] }` |
| 9 | `plot-end` | `{ "name": "XYPlot1", "kind": "xy", "dropped_points": 0 }` |
| 10 | `check-result` | The pre-run report described below. |
| 11 | `describe` | One part of the describe answer described below. |
| 12 | `summary` | One part of a command summary answer described below. |
| 13 | `sequence` | One part of a mission sequence answer described below. |
| 14 | `solver-progress` | One solver iteration or final solver status, described below. |

`central_body` (orbit-view and ground-track plot-open only, optional): the name of the body at the origin of the coordinate system the plotted points are in. For an orbit view it is the origin of the view coordinate system. For a ground track it is the GroundTrack's `CentralBody`. It is absent when the origin is not a body (a barycentre or a spacecraft), and for other kinds. Readers must accept a plot-open without it.

`view` (orbit-view plot-open only, optional): the switches and camera the script sets. `axes`, `xy_plane`, `ecliptic_plane`, `grid`, `sun_line` and `use_initial_view` are booleans, all false when a key is missing. `camera` is optional and has `eye`, `target` and `up`, each three numbers in the plot's frame. The host sends `camera` only when the view point reference, the view point vector, the view direction and the up axis all resolve to a fixed point: a vector, or the body at the origin of the plot's frame. Otherwise it is absent. Readers must accept a plot-open without `view`.

An OrbitView point may carry `reference`, with `sun` and `ecliptic_normal` as optional three-number vectors in the view frame. The host attaches it to at most the first spacecraft point of each update, at that point's A1ModJulian epoch. `sun` is the Sun position converted from GMAT's internal MJ2000Eq frame. `ecliptic_normal` is the rotated MJ2000Ec Z axis computed by GMAT's coordinate converter at the same epoch. The fields are sent only when their switches are on and the conversion succeeds. Older points without `reference` remain valid. This adds at most six numbers to one point per callback.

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

## Ground track and data display plots

Two new kinds use frames 7 to 9. The XY and OrbitView payloads above do not
change. A client matches on `kind`: `xy` and `orbit-view` as before,
`ground-track` and `data-display` as below.

The host must not be rebuilt for use until the Rust client accepts these two kinds.

**Ground track** comes from GMAT's `GroundTrack` resource (not
`GroundTrackPlot`, which is OrbitView). Call order: create the window, then
`TakeAction` (`Reinitialize` and `ClearData` are not sent; `Refresh` and
`RunComplete` flush the batch), then one update per step, then the end-of-run
`plot-end`.

* plot-open (7): `{"name":"GroundTrack1","kind":"ground-track","satellites":2,"objects":["Sat1","Sat2"]}`
  * `name` (string): the plot name.
  * `satellites` (integer): satellites in each point, as GMAT counts them when the
    first batch is sent.
  * `objects` (array): spacecraft names in `object_index` order. GMAT appends
    spacecraft to `theSats` in `SetRefObject` (`GroundTrack.cpp:1404`), emits the
    `Satellites=` action by iterating `theSats` (`GroundTrack.cpp:1540-1551`), and
    writes each point by iterating the same vector (`GroundTrack.cpp:1611-1632`).
    The host sends names only when their count matches `satellites`; otherwise it
    sends an empty array. Names are capped at 256 entries and 256 bytes each.
    The open is sent when the first batch is flushed: at 32 points, or at
    `RunComplete`, `Refresh` or the end of the run.
* plot-points (8): `{"name":"GroundTrack1","kind":"ground-track","points":[{"epoch":21545.0,"satellites":[{"object_index":0,"longitude_deg":-75.2,"latitude_deg":12.4},{"object_index":1,"longitude_deg":10.0,"latitude_deg":-3.5}],"satellites_truncated":false}]}`
  * `points` (array): one point per GMAT update, at most 32 per frame.
  * `epoch` (number, or `null` when not finite): the first data value GMAT passes
    (`dat[0]`), the same value that orbit-view sends. Its time system is not
    confirmed in the source; the default is A1 ModJulian days.
  * `satellites` (array): one entry per satellite, in GMAT's satellite order,
    at most 256.
  * `object_index` (integer): the satellite index from 0.
  * `longitude_deg` (number, -180 to 180) and `latitude_deg` (number, -90 to 90,
    planetodetic), in degrees, from `GroundTrack::CalculateLatLong`. `null` when
    not finite.
  * `satellites_truncated` (boolean): true when the point had more than 256
    satellites. The rest are not sent and are counted in `dropped_satellites`.
* plot-end (9): `{"name":"GroundTrack1","kind":"ground-track","dropped_points":0,"dropped_satellites":0}`
  * `dropped_points` (integer): points not sent, because the transport failed or
    the plot had ended.
  * `dropped_satellites` (integer): satellites past the 256 cap, over the run.

**Data display** comes from GMAT's `DynamicDataDisplay` resource. Call order:
`DeleteDynamicData` (a no-op here), create, set table size, then one update
per step. Each update is a full snapshot of the grid.

* plot-open (7): `{"name":"DDD1","kind":"data-display","max_rows":3,"max_cols":2}`
  * `max_rows` (integer, at most 256) and `max_cols` (integer, at most 64): the
    table size from `SetDynamicDataTableSize`, capped by the host. The open is
    lazy: it is sent with the first snapshot.
    Both are hints: GMAT can grow the grid later without a new size, so a cell
    can fall outside them (still within 256 rows and 64 columns).
* plot-points (8): one snapshot per frame.
  `{"name":"DDD1","kind":"data-display","points":[{"cells":[{"row":0,"col":0,"label":"Sat.SMA","value":"7000.0","reading":7000.0,"warn_limits":[null,null],"crit_limits":[6000.0,null],"text_color":[0,0,0],"background_color":[255,255,255]}],"cells_truncated":false,"text_truncated":false}]}`
  * `cells` (array): the non-empty cells only, in row then column order, at most
    1,024 per snapshot.
  * `row` (integer, from 0) and `col` (integer, from 0): the cell's table position.
  * `label` (string, at most 256 bytes): the parameter name.
  * `value` (string, at most 256 bytes): GMAT's current text for the value.
  * `reading` (number, or `null`): the whole `value` text, read as a number when
    it is finite; otherwise `null`.
  * `warn_limits` and `crit_limits` (arrays of two numbers, `[low, high]`): a
    `null` on either side means no bound on that side.
  * `text_color` and `background_color` (arrays of three integers, 0 to 255,
    `[red, green, blue]`): GMAT's RgbColor.
  * `cells_truncated` (boolean): true when cells beyond the caps were not sent.
  * `text_truncated` (boolean): true when a label or value was cut to 256 bytes.
* plot-end (9): `{"name":"DDD1","kind":"data-display","dropped_points":0,"dropped_cells":0}`
  * `dropped_cells` (integer): cells not sent because they passed a cap, over the run.

**Limits.** GMAT's `longlat` buffer is allocated with `new double[2*n]` and is not
zeroed (`GroundTrack.cpp:296`). A satellite whose `xIndex` is out of range is skipped
(`:1613`), so its slots keep old or uninitialised values. The host cannot detect
this, and fixing it is GMAT's, not this host's.

**Caps and frame size.** Ground track: 256 satellites per point, 32 points per
frame; a full frame is about 0.8 MB. Data display: 256 rows, 64 columns, 1,024
cells per snapshot, 256 bytes per label or value, one snapshot per frame. JSON
escaping can make a text field up to six times longer, so a worst-case snapshot
is about 3.5 MB. Both are well under the 16 MiB frame limit.

**Not sent:** station names, `AddStation`, grid lines, the texture
map, window position and size, colour and line-width options, and any
`SetDynamicDataTextColor` call (GMAT's `DynamicDataDisplay` does not make it).

## Pre-run check

`{"action":"check"}` is accepted once, instead of `run`. The host interprets
the mission and sends one `check-result` frame, then `end` with status
`completed` and `engine_status` 1. While it prepares the check it can send
`run-state` frames (`loading`, then possibly others) and `ready` and `log`
frames before `check-result`. A client must ignore them during a check. It never calls `RunMission`, so mission
commands and mission output files are not executed or created. A parse failure
has the same `load-error` behavior as `run`, including the missing-include
warning treatment.

The `check-result` payload is an object with these arrays:

* `python_calls` and `matlab_calls`: each call has `kind`, `name` and `where`.
  The location is the source path and line when it is visible in the source;
  calls exposed only through GMAT's command tree include the command type.
* `outputs`: each item has the GMAT field or command, the output path resolved
  through GMAT's `OUTPUT_PATH`, its location and `inside_engine` boolean.
* `files`: included and `GmatFunction` source files, with `kind`, `path`,
  `where` and `inside_engine`. Exposed non-default inputs outside the engine
  folder may also appear here.
* `risks`: external calls that can run code or reach outside the engine.
* `unknown`: an item that could not be inspected, with a reason and location.

File paths are resolved through existing symbolic links before reporting. File
inputs under the installed engine folder are omitted from the user supplied
file list. An empty engine folder path means no file is inside it. Input
file fields that GMAT stores as strings (for example `SolarSystem.SPKFilename`,
`Earth.EopFileName` and `DragForce` weather files) are checked like filename
fields, and a value equal to GMAT's default is not reported.

Before interpretation, the host follows every quoted `#Include` line and every
`FunctionPath` line in each file it reaches. It refuses the mission with
`load-error` when a reached path exists but is not a regular file, or is over
1 MiB, or when more than 1,000 files or 32 levels of nesting are reached. A
missing path is left to GMAT, which reports it as a load error. An include
given as a String variable is not followed before interpretation. A
non-regular or oversized source file is refused. The host does
not have a reliable GMAT API to map a loaded object or command to the plugin
that provided it. The check therefore cannot list every needed plugin; a
missing plugin can produce `load-error` during interpretation.

Every array is capped at 1,000 entries. `truncated` has one boolean per array.
The check cannot predict data-dependent branches, loop counts, dynamically
constructed filenames or code loaded by Python, MATLAB, plugins, or a
`GmatFunction` that GMAT does not expose after interpretation. Those cases are
reported as `unknown` when the host can identify them. The check is an
inventory, not a sandbox: every run still starts under the run-host sandbox.
On socket close, a run receives Stop and the host exits after at most five
seconds if GMAT has not returned.

## Describe

`{"action":"describe"}` is accepted once, instead of `run` or `check`. The host
lists the engine's creatable resource types, their fields and the mission
command names. It does not interpret the script, call `RunMission` or write
mission output. The host sends each answer part in its own `describe` frame:

* `{"kind":"resource-type","name":"Spacecraft","fields":[{"name":"SMA","type":"Real","read_only":null}],"fields_truncated":false,"skipped_fields":0}`
  once per creatable resource type. `read_only` is `null` when the engine
  does not answer it (Spacecraft element names such as `SMA` are one case).
  A field whose name or type the engine will not report is counted in
  `skipped_fields`, never invented. A settable field may also carry `default`:
  the value a new object holds, as text, at most 256 bytes. The key is absent
  when the engine gives no value (lists and arrays included) or a longer one.
  A settable enumeration field may also carry `choices`: the engine's own list
  of values, in its order, from GMAT's enumeration strings, for example
  `"choices":["Bilinear","Bicubic"]`. An epoch format field (`DateFormat`,
  `EpochFormat`, `InputEpochFormat`) with no enumeration strings gets the time
  representations from `TimeSystemConverter::GetValidTimeRepresentations`, the
  list GMAT's panels show. It holds at most 256 choices of at most
  256 bytes each. A list over either cap, or with an empty choice, is left out
  (the key is absent), never cut. A client that finds no key shows a text field.
* `{"kind":"commands","names":["Propagate"]}`, in blocks of at most 500 names.
* `{"kind":"summary","resource_types_truncated":false,"commands_truncated":false,"skipped_types":0}`
  once, after every other part. A resource type the engine lists but cannot
  create is counted in `skipped_types`.

Every list is capped at 1,000 entries, and the flags say when a cap was hit.
The answer ends with `end` (status `completed`, `engine_status` 1). A
`describe` frame after the summary is a protocol error for the client.

## Command summary

`{"action":"summary","coordinate_system":"EarthMJ2000Eq"}` asks for the
spacecraft state after each mission command, in the named coordinate system.
Add `"command":3` to ask for one command by its position in the sequence (the
first command is 0; the sequence includes the leading `NoOp`). The request is
accepted after a run that ended `completed`. The host does not run the mission
again: GMAT buffered each command's state during the run, and the text is built
from that buffer in the requested system. The coordinate system must exist in
the run's object list (the name is letters, digits and underscores, up to 64
characters).

The answer uses type 12 frames in mission order:

* `{"kind":"command","index":0,"type":"Propagate","summary":"...","summary_truncated":false}`
  once per command. `summary` is GMAT's own summary text, which holds the
  Cartesian and Keplerian states and the epoch. Text over 64 KiB is cut and
  flagged with `summary_truncated`. Only text is sent: no structured values.
* `{"kind":"summary-end","commands":5,"commands_truncated":false}`, once. A
  sequence longer than 1,000 commands sends the first 1,000 and sets
  `commands_truncated`. `commands` always gives the full count.

The answer ends with `end` (status `completed`, `engine_status` 1). A failed
request sends one `{"kind":"error","message":"..."}` part instead and no `end`.
The message is GMAT's text when GMAT raises one (for example a coordinate system
that the run did not define) and the host's text otherwise: a request during a
run, before a run, after a run that did not complete, a bad payload, or a
command position that does not exist. The host stays in its loop after an
error. A `summary` frame during a run gets the error at once, and the run
continues.

## Solver progress

While a `Target` or `Optimize` command runs, the host sends type 14 frames from
GMAT's solver listener callbacks. A mission with no solver sends no type 14
frames, and a solver inside a GmatFunction sends none either. `state` is
`"nominal"`, `"checking-run"` or `"finished"`. The frame payload is:

```json
{
  "name": "DC",
  "type": "DifferentialCorrector",
  "iteration": 1,
  "state": "checking-run",
  "final": false,
  "variables": [{"name": "TOI.Element1", "value": 0.5}],
  "goals": [{"name": "Sat.Earth.RMAG", "desired": 42165.0, "achieved": 42164.9, "condition": 0}],
  "objective": {"name": "Cost", "value": 1.25},
  "variables_truncated": false,
  "goals_truncated": false,
  "names_truncated": false,
  "frames_dropped": false
}
```

`objective` is omitted when the solver has no objective. Values are the values
held by GMAT at full floating point precision. Finite values are JSON numbers.
NaN, positive infinity and negative infinity are JSON strings with the exact
values `"NaN"`, `"Infinity"` and `"-Infinity"`, so the frame remains valid
JSON. `condition` is zero for an equality goal and is the GMAT inequality
condition for an optimizer constraint.

The values are the last ones GMAT reported to the listener. An external
optimizer such as Yukon also reports the points it evaluates for finite
differences. For it, `iteration` counts reported evaluations and not optimizer
steps, and a variable can be one perturbation away from the solved value. Read
solved values from the solver report or the run results.

The final frame has `final: true`, `state: "finished"` and `status` set to
`"converged"` or `"not-converged"`. The final frame is also the last iteration
frame when GMAT reports convergence at the end of that iteration. A repeated
solver block starts again at iteration 1 after each final frame. A solver
listener that receives no iteration data sends no final frame.

The host bounds each frame to 256 variables, 256 goals or constraints, and 256
bytes per name. The corresponding `*_truncated` flag is true when a bound is
hit. Each solver pass sends at most 1,000 type 14 frames. The host reserves the
last frame for the final status. When an iteration is dropped because the cap
was reached, the final frame has `frames_dropped: true`.

Type 14 is the next free frame number. A client that does not know this type
can ignore it and continue reading later frames. The existing frame types and
the end status are unchanged.

## Mission sequence

`{"action":"sequence"}` is accepted once, instead of `run`, `check` or
`describe`. The host loads the script the way a pre-run check does (the source
guard, then interpretation) and never calls `RunMission`, so no mission step runs
and no output file is written. The answer is the mission tree in the order the
GMAT mission tree shows it, with the children of each branch command nested
under it. It uses type 13 frames:

* `{"kind":"command","index":3,"parent":1,"depth":1,"type":"While","name":"","script":"While count < 2","script_truncated":false,"has_children":true,"children_truncated":false}`
  once per command. `index` counts the parts in the order sent, from 0. `parent`
  is the index of the branch command that holds the command, or `null` at the top
  level. `depth` is 0 at the top level. `script` is the command's own script text,
  not its children's. `name` is the name the mission tree shows. An unnamed command takes its
  type and a count of that type in tree order (`GMAT` shows as `Equation`,
  `BeginScript` as `ScriptEvent`), for example `While1`. An unnamed `End` takes
  `End` and the name of the branch it closes (`End While1`). An unnamed `Else`
  is `Else` and the count of its `If` (`Else1`). Names and script text are valid
  UTF-8, and no character is split at a cap.
* `{"kind":"sequence-end","commands":6,"commands_truncated":false,"depth_truncated":false}`,
  once. `commands` counts every command the host read, including those it did not
  send. The leading `NoOp` and `BeginMissionSequence` are commands too.
* `{"kind":"error","message":"..."}` in place of the answer. It is sent for a
  malformed request or a request made after a run started. No `end` follows, and
  the host stays usable.

The answer ends with `end` (status `completed`, `engine_status` 1). A script that
does not load sends `load-error` and then `end` with status `load-error`, as a
pre-run check does. After a sequence answer the host ends its session, as after
`check` and `describe`.

Caps: at most 1,000 command parts. `commands_truncated` is set when more were
read. A branch deeper than 32 levels is not read: its parent has
`children_truncated` true, and `depth_truncated` is set. Script text is cut at
64 KiB per command (`script_truncated`). A sequence of more than 100,000 commands
is refused with an error part. The `index` here is not the position that the
command summary request takes. That request counts top-level commands only.
