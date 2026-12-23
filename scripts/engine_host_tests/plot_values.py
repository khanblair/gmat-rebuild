import math
import os
import re
import tempfile


# The report prints 17 significant digits, which is enough to round-trip a
# double. The plot points and the report rows come from the same subscriber
# data, so each value should agree to within a few ulps. The relative tolerance
# matches the one main.py uses for report values. Do not loosen it to pass.
VALUE_TOLERANCE = 1.0e-12
# GMAT writes rows of this value as placeholders in report files. They are not data.
PLACEHOLDER = 2000.0
NUMBER = re.compile(r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?")
# Fewer points than this means the mission did not really run.
MINIMUM_POINTS = 2


def _xy_values(point):
    return [point["x"]] + list(point["y"])


def _orbit_values(point):
    return list(point["position"])


CASES = (
    {
        "name": "xy",
        "script": "plot-xy.script",
        "report_var": "XYReport",
        "report_file": "xy-report.txt",
        "variables": ("Sat.A1ModJulian", "Sat.Earth.Altitude"),
        "kind": "xy",
        "extract": _xy_values,
    },
    {
        "name": "orbit",
        "script": "plot-orbit.script",
        "report_var": "OrbitReport",
        "report_file": "orbit-report.txt",
        "variables": ("Sat.X", "Sat.Y", "Sat.Z"),
        "kind": "orbit-view",
        "extract": _orbit_values,
    },
)


def _subscriber_script(path, case):
    """Return the fixture with the report as a subscriber, so it gets every plotted step.

    The fixture's Report commands are removed. A Report command writes an extra row
    at the end of a segment, which would not match one plot point. A subscriber
    (an Add line) writes one row per step, the same as the plot.
    """
    with open(path, encoding="utf-8") as source:
        lines = source.read().splitlines()
    added = "{var}.WriteHeaders = false;\n{var}.Add = {{{values}}};".format(
        var=case["report_var"], values=", ".join(case["variables"]))
    result = []
    for line in lines:
        if line.startswith("Report " + case["report_var"] + " "):
            continue
        if line.strip() == "BeginMissionSequence;":
            result.append(added)
        result.append(line)
    if added not in result:
        raise RuntimeError("fixture has no BeginMissionSequence: " + path)
    return "\n".join(result) + "\n"


def _check_end(end, ends, name):
    if end.get("status") != "completed" or end.get("plot_points_dropped") != 0:
        raise RuntimeError("plot value fixture " + name + " ended badly: " + repr(end))
    if any(item.get("dropped_points") != 0 for item in ends):
        raise RuntimeError("plot value fixture " + name + " dropped points: " + repr(ends))


def _collect(host, script_text, output_name, kind):
    start, wait_ready, send, frame, finish = host
    descriptor, script_path = tempfile.mkstemp(suffix=".script")
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as destination:
            destination.write(script_text)
        sock, process, output = start(script_path, output_name)
        wait_ready(sock)
        send(sock, "run")
        points = []
        ends = []
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("host closed during plot value fixture " + output_name)
            if message[0] == 8 and message[1].get("kind") == kind:
                points.extend(message[1].get("points", []))
            elif message[0] == 9:
                ends.append(message[1])
            elif message[0] == 6:
                end = message[1]
        finish(sock, process)
    finally:
        os.unlink(script_path)
    _check_end(end, ends, output_name)
    if len(points) < MINIMUM_POINTS:
        raise RuntimeError("plot value fixture " + output_name + " emitted too few points: " + repr(points))
    return points, output


def _report_rows(path, width):
    rows = []
    with open(path, encoding="utf-8") as report:
        for line in report:
            values = [float(value) for value in NUMBER.findall(line)]
            if not values or all(value == PLACEHOLDER for value in values):
                continue
            if len(values) != width:
                raise RuntimeError("report row in " + path + " has " + str(len(values))
                                   + " values, expected " + str(width) + ": " + repr(line))
            rows.append(values)
    if not rows:
        raise RuntimeError("report has no numeric rows: " + path)
    return rows


def _close(actual, expected):
    if not isinstance(actual, (int, float)) or isinstance(actual, bool) or not math.isfinite(actual):
        return False
    scale = max(abs(actual), abs(expected), 1.0)
    return abs(actual - expected) / scale <= VALUE_TOLERANCE


def _check_points(name, points, rows, extract):
    if len(points) != len(rows):
        raise RuntimeError("plot/report point count differs for " + name + ": "
                           + repr((len(points), len(rows))))
    for index, (point, row) in enumerate(zip(points, rows)):
        actual = extract(point)
        if len(actual) != len(row) or not all(_close(a, b) for a, b in zip(actual, row)):
            raise RuntimeError("plot point " + str(index) + " differs from its report row for "
                               + name + ": " + repr((actual, row)))
    return len(points)


def _run_case(host, fixtures, case):
    script_text = _subscriber_script(os.path.join(fixtures, case["script"]), case)
    points, output = _collect(host, script_text, "plot-values-" + case["name"], case["kind"])
    rows = _report_rows(os.path.join(output, case["report_file"]), len(case["variables"]))
    return _check_points(case["script"], points, rows, case["extract"])


def plot_value_cases(host, fixtures):
    """host is (start, wait_ready, send, frame, finish), as in main.py."""
    for case in CASES:
        count = _run_case(host, fixtures, case)
        print("plot values matched: " + case["script"] + " (" + str(count) + " points)")
