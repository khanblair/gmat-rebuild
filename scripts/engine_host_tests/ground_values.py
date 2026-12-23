import math
import os
import re
import tempfile


# ReportFile prints 17 significant digits. The remaining difference is from
# GroundTrack::CalculateLatLong and the parameter calculation taking separate
# paths through the same GMAT planetodetic algorithm, so this fixed absolute
# tolerance leaves room for their final double operations without hiding a
# real degree-scale mismatch.
VALUE_TOLERANCE_DEG = 1.0e-8
EPOCH_TOLERANCE_DAYS = 1.0e-10
REPORT_NAME = "ground-values-report.txt"
NUMBER = re.compile(r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?")


CASES = (
    ("Ex_HighFidelitySRP.script", "aSpacecraft", "Earth"),
    ("Ex_STKEphemOutput.script", "theSat", "Earth"),
    ("Ex_MarsExponentialAtmosphere.script", "MarsSat", "Mars"),
)


def _make_script(sample_path, engine, spacecraft, body):
    with open(sample_path, encoding="utf-8") as source:
        script = source.read()

    # Keep data files used by a sample pointed at the built engine after the
    # temporary copy moves out of the sample directory.
    engine_data = os.path.join(os.path.abspath(engine), "data").replace("\\", "/")
    script = script.replace("../data/", engine_data + "/")

    values = (
        spacecraft + ".A1ModJulian",
        spacecraft + "." + body + ".Latitude",
        spacecraft + "." + body + ".Longitude",
    )
    additions = """\
Create GroundTrack GroundValuesTrack;
GroundValuesTrack.CentralBody = {body};
GroundValuesTrack.Add = {{{spacecraft}}};
GroundValuesTrack.DataCollectFrequency = 1;
GroundValuesTrack.UpdatePlotFrequency = 1;
GroundValuesTrack.ShowPlot = true;

Create ReportFile GroundValuesReport;
GroundValuesReport.Filename = '{report}';
GroundValuesReport.Precision = 17;
GroundValuesReport.WriteHeaders = false;
GroundValuesReport.Add = {{{values}}};

""".format(body=body, spacecraft=spacecraft, report=REPORT_NAME, values=" ".join(values))

    marker = re.search(r"(?im)^\s*BeginMissionSequence\b[^\n]*\n", script)
    if marker is None:
        raise RuntimeError("sample has no BeginMissionSequence: " + sample_path)
    return script[:marker.start()] + additions + script[marker.start():]


def _run(start, wait_ready, send, frame, finish, script_path, output_name):
    sock, process, output = start(script_path, output_name)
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
            raise RuntimeError("host closed during ground value fixture " + script_path)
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
        raise RuntimeError("ground value fixture did not load: " + repr(load_error))
    return output, opens, frames, ends, end


def _report_rows(path):
    rows = []
    with open(path, encoding="utf-8") as report:
        for line in report:
            values = [float(value) for value in NUMBER.findall(line)]
            if len(values) >= 3:
                rows.append(values[-3:])
    if not rows:
        raise RuntimeError("ground value report has no numeric rows: " + path)
    return rows


def _angle_difference(left, right):
    difference = abs(left - right)
    return min(difference, 360.0 - difference)


def _ground_points(frames):
    points = []
    for payload in frames:
        if payload.get("kind") == "ground-track":
            points.extend(payload.get("points", []))
    return points


def _compare_case(start, wait_ready, send, frame, finish, sample_path, output_name,
                  spacecraft, body, script):
    descriptor, temporary_path = tempfile.mkstemp(suffix=".script")
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as destination:
            destination.write(script)
        output, opens, frames, ends, end = _run(
            start, wait_ready, send, frame, finish, temporary_path, output_name
        )
    finally:
        os.unlink(temporary_path)

    ground_opens = [item for item in opens if item.get("kind") == "ground-track"]
    if len(ground_opens) != 1 or ground_opens[0].get("objects") != [spacecraft]:
        raise RuntimeError("ground track open is wrong for " + sample_path + ": " + repr(opens))
    if end.get("status") != "completed":
        raise RuntimeError("ground value run ended badly for " + sample_path + ": " + repr(end))

    ground_ends = [item for item in ends if item.get("kind") == "ground-track"]
    if (len(ground_ends) != 1 or ground_ends[0].get("dropped_points") != 0 or
            ground_ends[0].get("dropped_satellites") != 0):
        raise RuntimeError("ground track dropped data for " + sample_path + ": " + repr(ends))

    points = _ground_points(frames)
    if not points:
        raise RuntimeError("ground track emitted no points for " + sample_path)
    rows = _report_rows(os.path.join(output, REPORT_NAME))
    unused_rows = list(rows)
    for point in points:
        satellites = point.get("satellites", [])
        if len(satellites) != 1 or satellites[0].get("object_index") != 0:
            raise RuntimeError("ground track satellite data is wrong for " + sample_path + ": " + repr(point))
        if point.get("satellites_truncated") is not False:
            raise RuntimeError("ground track unexpectedly truncated for " + sample_path)
        epoch = point.get("epoch")
        if not isinstance(epoch, (int, float)) or isinstance(epoch, bool) or not math.isfinite(epoch):
            raise RuntimeError("ground track epoch is not finite for " + sample_path + ": " + repr(point))

        matching = [
            (index, row)
            for index, row in enumerate(unused_rows)
            if abs(row[0] - epoch) <= EPOCH_TOLERANCE_DAYS
        ]
        if not matching:
            raise RuntimeError("no report row at ground track epoch for " + sample_path + ": " + repr(point))
        row_index, row = min(matching, key=lambda item: abs(item[1][0] - epoch))
        unused_rows.pop(row_index)
        streamed = satellites[0]
        for key in ("latitude_deg", "longitude_deg"):
            value = streamed.get(key)
            if not isinstance(value, (int, float)) or isinstance(value, bool) or not math.isfinite(value):
                raise RuntimeError("ground track value is not finite for " + sample_path + ": " + repr(point))
        if _angle_difference(streamed["latitude_deg"], row[1]) > VALUE_TOLERANCE_DEG:
            raise RuntimeError("latitude mismatch for " + sample_path + ": " + repr((point, row)))
        if _angle_difference(streamed["longitude_deg"], row[2]) > VALUE_TOLERANCE_DEG:
            raise RuntimeError("longitude mismatch for " + sample_path + ": " + repr((point, row)))

    if len(points) != len(rows):
        raise RuntimeError(
            "ground track/report row count differs for " + sample_path + ": "
            + repr((len(points), len(rows)))
        )
    print("ground values matched: " + sample_path + " (" + str(len(points)) + " points)")


def ground_values_cases(ENGINE, FIXTURES, start, wait_ready, send, frame, finish):
    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(FIXTURES)))
    sample_root = os.path.join(repo_root, "third_party", "gmat", "application", "samples")
    for index, (sample_name, spacecraft, body) in enumerate(CASES):
        sample_path = os.path.join(sample_root, sample_name)
        script = _make_script(sample_path, ENGINE, spacecraft, body)
        _compare_case(
            start, wait_ready, send, frame, finish, sample_name,
            "ground-values-" + str(index), spacecraft, body, script
        )
