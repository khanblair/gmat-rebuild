import json
import os
import re
import struct

NUMBER = re.compile(r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?")
# Same relative tolerance the host tests use for report values (see main.py).
TOLERANCE = 1e-12


def send_json(sock, obj):
    payload = json.dumps(obj).encode("utf-8")
    sock.sendall(struct.pack("<I", len(payload) + 1) + bytes([16]) + payload)


def summary_request(sock, frame, request):
    """Sends one summary request. Returns (parts, end); end is None after an error part."""
    send_json(sock, request)
    parts = []
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during summary request " + repr(request))
        if message[0] == 12:
            parts.append(message[1])
            if message[1].get("kind") == "error":
                return parts, None
        elif message[0] == 6:
            return parts, message[1]


def send_raw_json(sock, text):
    payload = text.encode("utf-8")
    sock.sendall(struct.pack("<I", len(payload) + 1) + bytes([16]) + payload)


def expect_error_raw(sock, frame, text, fragment):
    send_raw_json(sock, text)
    parts = []
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed on raw payload " + text)
        if message[0] == 12:
            parts.append(message[1])
            break
        if message[0] == 6:
            raise RuntimeError("raw payload got an end instead of an error: " + text)
    if parts[0].get("kind") != "error" or fragment not in parts[0].get("message", ""):
        raise RuntimeError("raw payload " + text + " gave " + repr(parts))


def expect_error(sock, frame, request, fragment):
    parts, end = summary_request(sock, frame, request)
    if end is not None or len(parts) != 1 or parts[0].get("kind") != "error":
        raise RuntimeError("expected one error for " + repr(request) + ": " + repr((parts, end)))
    if fragment not in parts[0].get("message", ""):
        raise RuntimeError("error text lost " + repr(fragment) + ": " + repr(parts[0]))


def close_enough(actual, expected):
    scale = max(abs(actual), abs(expected), 1.0)
    return abs(actual - expected) / scale <= TOLERANCE


CARTESIAN_LINE = re.compile(
    r"^\s*(X|Y|Z|VX|VY|VZ)\s*=\s*([-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?)", re.M)
CARTESIAN_LABELS = ["X", "Y", "Z", "VX", "VY", "VZ"]


def state_matches(text, state):
    """True when the Cartesian State block of one command's summary holds the six values, in order."""
    start = text.find("Cartesian State")
    if start < 0:
        raise RuntimeError("summary has no Cartesian State block: " + repr(text[:200]))
    found = CARTESIAN_LINE.findall(text[start:])[:6]
    if [label for label, _ in found] != CARTESIAN_LABELS:
        raise RuntimeError("Cartesian State block has the wrong labels: " + repr(found))
    return all(close_enough(float(value), expected)
               for (_, value), expected in zip(found, state))


def report_rows(output):
    rows = []
    with open(os.path.join(output, "summary-report.txt"), encoding="utf-8") as report:
        for line in report:
            values = [float(value) for value in NUMBER.findall(line)]
            # GMAT also writes a row of 2000.0 placeholders before each Report row. Skip it.
            if len(values) >= 6 and len(set(values[-6:])) > 1:
                rows.append(values[-6:])
    if len(rows) != 3:
        raise RuntimeError("summary report should have three state rows: " + repr(rows))
    return rows


def summary_case(start, wait_ready, send, frame, finish):
    sock, process, output = start("summary.script", "summary")
    wait_ready(sock)

    # Before any run: an error, and the host keeps running.
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq"},
                 "No finished run")

    send(sock, "run")
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during the summary mission")
        if message[0] == 6:
            end = message[1]
    if end.get("status") != "completed":
        raise RuntimeError("summary mission ended badly: " + repr(end))

    parts, end = summary_request(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq"})
    if end is None or end.get("status") != "completed" or end.get("engine_status") != 1:
        raise RuntimeError("summary request did not complete: " + repr((parts, end)))
    commands = [part for part in parts if part.get("kind") == "command"]
    tail = [part for part in parts if part.get("kind") == "summary-end"]
    if len(tail) != 1 or tail[0].get("commands_truncated") is not False:
        raise RuntimeError("summary list has no clean end part: " + repr(parts))
    if tail[0].get("commands") != len(commands) or len(commands) < 5:
        raise RuntimeError("summary list count is wrong: " + repr(tail))
    if [part.get("index") for part in commands] != list(range(len(commands))):
        raise RuntimeError("summary indexes are not in sequence order")

    # Report rows: after the first Propagate, after the Maneuver (post-burn), after the second Propagate.
    propagates = [part for part in commands if part.get("type") == "Propagate"]
    maneuvers = [part for part in commands if part.get("type") == "Maneuver"]
    rows = report_rows(output)
    if len(propagates) != 2 or len(maneuvers) != 1:
        raise RuntimeError("expected two Propagate and one Maneuver command: " + repr(commands))
    maneuver = maneuvers[0]
    if not state_matches(propagates[0]["summary"], rows[0]):
        raise RuntimeError("first Propagate summary lacks the report state: " + repr(rows[0]))
    if not state_matches(maneuver["summary"], rows[1]):
        raise RuntimeError("Maneuver summary lacks the post-burn report state: " + repr(rows[1]))
    if not state_matches(propagates[1]["summary"], rows[2]):
        raise RuntimeError("second Propagate summary lacks the report state: " + repr(rows[2]))

    # One command by position.
    parts, end = summary_request(sock, frame, {"action": "summary",
                                               "coordinate_system": "EarthMJ2000Eq",
                                               "command": propagates[0]["index"]})
    single = [part for part in parts if part.get("kind") == "command"]
    if end is None or len(single) != 1 or single[0].get("index") != propagates[0]["index"]:
        raise RuntimeError("single command summary is wrong: " + repr(parts))
    if single[0] != propagates[0]:
        raise RuntimeError("single command reply differs from the list entry: " + repr((single[0], propagates[0])))

    # Error cases. Each one leaves the host usable.
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "NoSuchSystem"},
                 "Unknown coordinate system")
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq",
                               "command": 999}, "No command at position 999")
    expect_error(sock, frame, {"action": "summary"}, "needs a coordinate_system")
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq",
                               "bogus": 1}, "unknown field")
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "Earth MJ2000"},
                 "malformed")
    # Bad value types and sizes: each must give an error part, not end the host.
    expect_error_raw(sock, frame, '{"action":"summary","coordinate_system":"EarthMJ2000Eq","command":"0"}',
                     "bad command value")
    expect_error_raw(sock, frame, '{"action":"summary","coordinate_system":"EarthMJ2000Eq","command":1234567890}',
                     "malformed")
    expect_error_raw(sock, frame, '{"action":"summary","coordinate_system":123}',
                     "bad coordinate_system value")
    expect_error_raw(sock, frame, '{"action":"summary","coordinate_system":"EarthMJ2000Eq","command":1,"command":2}',
                     "bad command value")
    expect_error_raw(sock, frame, '{"action":"summary","coordinate_system":""}',
                     "not valid")

    parts, end = summary_request(sock, frame, {"action": "summary",
                                               "coordinate_system": "EarthMJ2000Eq",
                                               "command": maneuver["index"]})
    if end is None or [part.get("index") for part in parts if part.get("kind") == "command"] != [maneuver["index"]]:
        raise RuntimeError("Maneuver summary by position failed: " + repr(parts))
    if end is None or end.get("status") != "completed":
        raise RuntimeError("host was not usable after the error cases: " + repr(parts))
    finish(sock, process)


def during_run_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("long-propagate.script", "summary-during-run")
    wait_ready(sock)
    send(sock, "run")
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed before the summary run started")
        if message[0] == 4 and message[1].get("state") == "running":
            break
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq"},
                 "still active")
    send(sock, "stop")
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed after stop during summary test")
        if message[0] == 6:
            end = message[1]
    if end.get("status") != "stopped":
        raise RuntimeError("stop after summary request failed: " + repr(end))
    expect_error(sock, frame, {"action": "summary", "coordinate_system": "EarthMJ2000Eq"},
                 "No finished run")
    finish(sock, process)


def summary_cases(start, wait_ready, send, frame, finish):
    summary_case(start, wait_ready, send, frame, finish)
    during_run_case(start, wait_ready, send, frame, finish)
