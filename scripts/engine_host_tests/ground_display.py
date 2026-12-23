import math
import os
import tempfile


def _collect(start, wait_ready, send, frame, finish, script_name, output_name):
    sock, process, _ = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    opens = []
    frames = []
    ends = []
    load_error = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during ground/display fixture " + script_name)
        if message[0] == 3:
            load_error = message[1]
        elif message[0] == 7:
            opens.append(message[1])
        elif message[0] == 8:
            frames.append(message[1])
        elif message[0] == 9:
            ends.append(message[1])
        elif message[0] == 6:
            end = message[1]
    finish(sock, process)
    if load_error is not None:
        raise RuntimeError("ground/display fixture did not load: " + repr(load_error))
    return opens, frames, ends, end


def _collect_script(start, wait_ready, send, frame, finish, script, output_name):
    descriptor, path = tempfile.mkstemp(suffix=".script")
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as destination:
            destination.write(script)
        return _collect(start, wait_ready, send, frame, finish, path, output_name)
    finally:
        os.unlink(path)


def _finite(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def _check_ground_track(start, wait_ready, send, frame, finish):
    opens, frames, ends, end = _collect(
        start, wait_ready, send, frame, finish,
        "plot-ground-track.script", "plot-ground-track"
    )
    if end.get("status") != "completed":
        raise RuntimeError("ground track fixture ended badly: " + repr(end))
    ground_opens = [item for item in opens if item.get("kind") == "ground-track"]
    if len(ground_opens) != 1 or ground_opens[0].get("satellites") != 1:
        raise RuntimeError("ground track open is wrong: " + repr(opens))
    points = []
    for frame_payload in frames:
        if frame_payload.get("kind") == "ground-track":
            points.extend(frame_payload.get("points", []))
    if not points:
        raise RuntimeError("ground track emitted no points")
    last_epoch = None
    for point in points:
        epoch = point.get("epoch")
        if not _finite(epoch):
            raise RuntimeError("ground track epoch is not finite: " + repr(point))
        if last_epoch is not None and epoch < last_epoch:
            raise RuntimeError("ground track epochs go backwards: " + repr(points))
        last_epoch = epoch
        satellites = point.get("satellites", [])
        if len(satellites) != 1 or satellites[0].get("object_index") != 0:
            raise RuntimeError("ground track satellite list is wrong: " + repr(point))
        if point.get("satellites_truncated") is not False:
            raise RuntimeError("ground track flagged truncation for one satellite: " + repr(point))
        longitude = satellites[0].get("longitude_deg")
        latitude = satellites[0].get("latitude_deg")
        if not _finite(longitude) or not -180.0 <= longitude <= 180.0:
            raise RuntimeError("ground track longitude out of range: " + repr(point))
        if not _finite(latitude) or not -90.0 <= latitude <= 90.0:
            raise RuntimeError("ground track latitude out of range: " + repr(point))
    ground_ends = [item for item in ends if item.get("kind") == "ground-track"]
    if len(ground_ends) != 1:
        raise RuntimeError("ground track plot-end count is wrong: " + repr(ends))
    if ground_ends[0].get("dropped_points") != 0 or ground_ends[0].get("dropped_satellites") != 0:
        raise RuntimeError("ground track dropped data: " + repr(ground_ends))


def _check_ground_track_names(start, wait_ready, send, frame, finish):
    script = """Create Spacecraft First;
Create Spacecraft Second;
Create ForceModel FM;
Create Propagator Prop;
Prop.FM = FM;
Prop.MaxStep = 60;
Create GroundTrack GT;
GT.CentralBody = Earth;
GT.Add = {Second, First};
GT.DataCollectFrequency = 1;
GT.UpdatePlotFrequency = 1;
GT.ShowPlot = true;

BeginMissionSequence;
Propagate Prop(Second) {Second.ElapsedDays = 0.1};
Propagate Prop(First) {First.ElapsedDays = 0.1};
"""
    opens, frames, ends, end = _collect_script(
        start, wait_ready, send, frame, finish, script, "plot-ground-track-names"
    )
    if end.get("status") != "completed":
        raise RuntimeError("named ground track ended badly: " + repr(end))
    ground_opens = [item for item in opens if item.get("kind") == "ground-track"]
    if len(ground_opens) != 1 or ground_opens[0].get("satellites") != 2:
        raise RuntimeError("named ground track open is wrong: " + repr(opens))
    if ground_opens[0].get("objects") != ["Second", "First"]:
        raise RuntimeError("ground track names are not in data order: " + repr(ground_opens[0]))
    points = [
        point
        for payload in frames
        if payload.get("kind") == "ground-track"
        for point in payload.get("points", [])
    ]
    if not points or any(
            [item.get("object_index") for item in point.get("satellites", [])] != [0, 1]
            for point in points):
        raise RuntimeError("named ground track indexes are wrong: " + repr(points))


def _check_data_display(start, wait_ready, send, frame, finish):
    opens, frames, ends, end = _collect(
        start, wait_ready, send, frame, finish,
        "plot-data-display.script", "plot-data-display"
    )
    if end.get("status") != "completed":
        raise RuntimeError("data display fixture ended badly: " + repr(end))
    display_opens = [item for item in opens if item.get("kind") == "data-display"]
    if len(display_opens) != 1 or display_opens[0].get("max_rows") != 1 or \
            display_opens[0].get("max_cols") != 2:
        raise RuntimeError("data display open is wrong: " + repr(opens))
    snapshots = []
    for frame_payload in frames:
        if frame_payload.get("kind") != "data-display":
            continue
        if len(frame_payload.get("points", [])) != 1:
            raise RuntimeError("data display frame does not hold one snapshot: " + repr(frame_payload))
        snapshots.extend(frame_payload["points"])
    if not snapshots:
        raise RuntimeError("data display emitted no snapshots")
    for snapshot in snapshots:
        if snapshot.get("cells_truncated") is not False or snapshot.get("text_truncated") is not False:
            raise RuntimeError("data display flagged truncation: " + repr(snapshot))
    labels = {cell.get("label"): cell for cell in snapshots[-1]["cells"]}
    for name in ("Sat.SMA", "Sat.ECC"):
        cell = labels.get(name)
        if cell is None:
            raise RuntimeError("data display missing " + name + ": " + repr(labels))
        if cell.get("row") != 0 or cell.get("col") not in (0, 1):
            raise RuntimeError("data display cell position is wrong: " + repr(cell))
        if not _finite(cell.get("reading")):
            raise RuntimeError("data display reading is not a finite number: " + repr(cell))
        if len(cell.get("warn_limits", [])) != 2 or len(cell.get("crit_limits", [])) != 2:
            raise RuntimeError("data display limits have the wrong shape: " + repr(cell))
        for key in ("text_color", "background_color"):
            color = cell.get(key, [])
            if len(color) != 3 or not all(isinstance(part, int) and 0 <= part <= 255 for part in color):
                raise RuntimeError("data display color is wrong: " + repr(cell))
    display_ends = [item for item in ends if item.get("kind") == "data-display"]
    if len(display_ends) != 1:
        raise RuntimeError("data display plot-end count is wrong: " + repr(ends))
    if display_ends[0].get("dropped_points") != 0 or display_ends[0].get("dropped_cells") != 0:
        raise RuntimeError("data display dropped data: " + repr(display_ends))


def ground_display_cases(start, wait_ready, send, frame, finish):
    _check_ground_track(start, wait_ready, send, frame, finish)
    _check_ground_track_names(start, wait_ready, send, frame, finish)
    _check_data_display(start, wait_ready, send, frame, finish)
