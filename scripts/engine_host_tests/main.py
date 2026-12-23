import json
import os
import re
import socket
import struct
import subprocess
import sys
import time
from blocked import blocked_reader_case, silent_caller_case
from checks import check_cases
from describe import describe_case
from openframes import openframes_cases
from hardening import (
    bad_frame_length_case,
    close_during_early_pause_case,
    deleted_plot_completed_case,
    deleted_plot_stop_case,
    init_exception_case,
    missing_include_case,
    no_log_after_end_case,
    oversized_control_case,
    partial_frame_case,
    stop_before_run_case,
    stdin_socket_case,
)
from summary import summary_cases
from sequence import sequence_cases
from regressions import (
    dense_pause_case,
    early_pause_case,
    hidden_targeter_case,
    pause_case,
    start_failure_case,
)
from solver_progress import solver_progress_cases
from simulation import simulation_cases
from ground_display import ground_display_cases
from ground_values import ground_values_cases
from plot_values import plot_value_cases

HOST, ENGINE, FIXTURES, TEST_ROOT = sys.argv[1:]

def frame(sock):
    header = read_exact(sock, 4)
    if not header:
        return None
    length = struct.unpack("<I", header)[0]
    data = read_exact(sock, length)
    if len(data) != length:
        raise RuntimeError("truncated host frame")
    return data[0], json.loads(data[1:].decode("utf-8"))


def read_exact(sock, size):
    result = bytearray()
    while len(result) < size:
        chunk = sock.recv(size - len(result))
        if not chunk:
            return bytes(result)
        result.extend(chunk)
    return bytes(result)


def send(sock, action):
    payload = json.dumps({"action": action}).encode("utf-8")
    sock.sendall(struct.pack("<I", len(payload) + 1) + bytes([16]) + payload)


def send_raw(sock, payload):
    data = payload.encode("utf-8")
    sock.sendall(struct.pack("<I", len(data) + 1) + bytes([16]) + data)


def start(script_name, output_name):
    parent, child = socket.socketpair()
    output = os.path.join(TEST_ROOT, output_name)
    os.mkdir(output)
    process = subprocess.Popen(
        [HOST, ENGINE, os.path.join(FIXTURES, script_name), str(child.fileno()), output],
        pass_fds=(child.fileno(),),
        stderr=subprocess.DEVNULL,
    )
    child.close()
    parent.settimeout(30)
    return parent, process, output


def wait_ready(sock):
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed before ready")
        if message[0] == 1:
            if message[1].get("version") != "R2026a":
                raise RuntimeError("unexpected engine version: " + repr(message))
            return


def finish(sock, process):
    sock.close()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired as error:
        process.kill()
        raise RuntimeError("engine host did not exit after socket close") from error
    if process.returncode != 0:
        raise RuntimeError("engine host exited with " + str(process.returncode))


def relative_equal(actual, expected):
    scale = max(abs(actual), abs(expected), 1.0)
    return abs(actual - expected) / scale <= 1e-12


def report_values(path, count):
    number = re.compile(r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?")
    with open(path, encoding="utf-8") as report:
        for line in reversed(report.readlines()):
            values = [float(value) for value in number.findall(line)]
            if len(values) >= count:
                return values[-count:]
    raise RuntimeError("report has no numeric data: " + path)


def plot_case(script_name, output_name, kind, report_name, report_count):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    points = []
    opens = []
    ends = []
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during plot fixture " + script_name)
        if message[0] == 7:
            opens.append(message[1])
        elif message[0] == 8:
            if message[1].get("kind") == kind:
                points.extend(message[1].get("points", []))
        elif message[0] == 9:
            ends.append(message[1])
        elif message[0] == 6:
            end = message[1]
    if not points or not opens or not ends:
        raise RuntimeError("plot fixture emitted incomplete frames: " + repr((opens, points, ends)))
    if end.get("status") != "completed" or end.get("plot_points_dropped") != 0:
        raise RuntimeError("plot fixture ended badly: " + repr(end))
    if any(item.get("dropped_points") != 0 for item in ends):
        raise RuntimeError("plot fixture dropped points: " + repr(ends))
    report = report_values(os.path.join(output, report_name), report_count)
    if kind == "xy":
        actual = [points[-1]["x"], points[-1]["y"][-1]]
    else:
        actual = points[-1]["position"]
    if len(actual) != len(report) or not all(relative_equal(a, b) for a, b in zip(actual, report)):
        raise RuntimeError("plot/report mismatch: " + repr((actual, report)))
    finish(sock, process)
    return len(points), output


def timed_mission(script_name, output_name):
    sock, process, _ = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    started = time.monotonic()
    points = 0
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during benchmark " + script_name)
        if message[0] == 8:
            points += len(message[1].get("points", []))
        elif message[0] == 6:
            end = message[1]
    elapsed = time.monotonic() - started
    if end.get("status") != "completed":
        raise RuntimeError("benchmark ended badly: " + repr(end))
    finish(sock, process)
    return elapsed, points


def run_case(script_name, output_name, expected_solver=None):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    end = None
    solver = []
    load_error = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during " + script_name)
        if message[0] == 3:
            load_error = message[1]
        elif message[0] == 5:
            solver.append(message[1])
        elif message[0] == 6:
            end = message[1]
    if expected_solver is not None:
        statuses = {item["name"]: item["status"] for item in solver}
        if statuses.get("DC") != expected_solver:
            raise RuntimeError("solver result for " + script_name + ": " + repr(solver))
        if not any(item.get("source") in ("engine-status", "engine-object", "message-history") for item in solver):
            raise RuntimeError("solver result did not come from GMAT: " + repr(solver))
        if end.get("status") != "completed":
            raise RuntimeError("unexpected solver end: " + repr(end))
        with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
            log = log_file.read()
        if expected_solver == "converged" and "Targeter converged!" not in log:
            raise RuntimeError("solver result disagrees with GMAT log: " + log[-1000:])
        if expected_solver == "not-converged" and "did not converge" not in log:
            raise RuntimeError("solver result disagrees with GMAT log: " + log[-1000:])
    if not os.path.isfile(os.path.join(output, "GmatLog.txt")):
        raise RuntimeError("GMAT log was not written for " + script_name)
    if script_name == "simple.script" and not os.path.isfile(os.path.join(output, "result.txt")):
        raise RuntimeError("relative report did not land in the caller output folder")
    finish(sock, process)
    return output, end, load_error, solver


_, _, load_error, _ = run_case("target-converges.script", "converges", "converged")
check_cases(start, wait_ready, send, frame, finish)
describe_case(start, wait_ready, send, frame, finish)
summary_cases(start, wait_ready, send, frame, finish)
sequence_cases(start, wait_ready, send, frame, finish, TEST_ROOT)
solver_progress_cases(start, wait_ready, send, frame, finish, TEST_ROOT)
simulation_cases(start, wait_ready, send, frame, finish)
ground_display_cases(start, wait_ready, send, frame, finish)
ground_values_cases(ENGINE, FIXTURES, start, wait_ready, send, frame, finish)
run_case("target-not-converged.script", "not-converged", "not-converged")
output, _, _, solver = run_case("repeated-target.script", "repeated-target", "not-converged")
with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
    repeated_log = log_file.read()
if "Targeter converged!" not in repeated_log or "did not converge" not in repeated_log:
    raise RuntimeError("repeated target fixture did not exercise both outcomes")
if solver != [{"name": "DC", "status": "not-converged", "source": "message-history"}]:
    raise RuntimeError("repeated target failure was lost: " + repr(solver))
if load_error is not None:
    raise RuntimeError("convergence case returned a load error")

sock, process, _ = start("load-error.script", "load-error")
wait_ready(sock)
send(sock, "run")
received_error = None
end = None
while end is None:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed during load-error fixture")
    if message[0] == 3:
        received_error = message[1]
    elif message[0] == 6:
        end = message[1]
if end.get("status") != "load-error" or received_error is None:
    raise RuntimeError("load failure was not reported: " + repr((received_error, end)))
if "MissingProp" not in received_error.get("message", "") or 5 not in received_error.get("lines", []):
    raise RuntimeError("load error lost text or line number: " + repr(received_error))
finish(sock, process)


def load_error_text(script_name, output_name):
    sock, process, _ = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    error_text = None
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during UTF-8 load error")
        if message[0] == 3:
            error_text = message[1]["message"]
        if message[0] == 6:
            if message[1]["status"] != "load-error" or error_text is None:
                raise RuntimeError("expected a load error: " + repr(message))
            break
    finish(sock, process)
    return error_text


accented = load_error_text("utf8-load-error.script", "utf8-load-error")
if "café" not in accented:
    raise RuntimeError("valid UTF-8 was changed in the load error: " + repr(accented))

with open(os.path.join(FIXTURES, "utf8-load-error.script"), "rb") as source:
    invalid_script = source.read().replace("café".encode("utf-8"), b"caf\xe9")
invalid_path = os.path.join(TEST_ROOT, "invalid-byte.script")
with open(invalid_path, "wb") as destination:
    destination.write(invalid_script)
invalid_text = load_error_text(invalid_path, "invalid-byte-load-error")
if "caf\ufffd" not in invalid_text:
    raise RuntimeError("invalid byte was not replaced in JSON: " + repr(invalid_text))

sock, process, _ = start("simple.script", "invalid-action")
wait_ready(sock)
send_raw(sock, 'junk "action":"run"')
send_raw(sock, '{"type":"control","action":"run"}')
sock.settimeout(0.2)
try:
    unexpected = frame(sock)
    if unexpected is not None and unexpected[0] == 4:
        raise RuntimeError("malformed control started a run")
except socket.timeout:
    pass
finish(sock, process)

stop_before_run_case(start, wait_ready, send, frame, finish)


def stop_case(script_name, output_name, label):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    sent = False
    stop_start = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during stop case " + label)
        if message[0] == 4 and message[1].get("state") == "running" and not sent:
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                sock.settimeout(deadline - time.monotonic())
                try:
                    premature = frame(sock)
                except socket.timeout:
                    break
                if premature is None or premature[0] == 6:
                    raise RuntimeError(label + " completed within 5 seconds without stop")
            sock.settimeout(30)
            send(sock, "stop")
            stop_start = time.monotonic()
            sent = True
        elif message[0] == 6:
            end = message[1]
    if not sent or end.get("status") != "stopped" or end.get("engine_status") != -4:
        raise RuntimeError("stop failed for " + label + ": " + repr(end))
    with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
        if "Mission run completed." in log_file.read():
            raise RuntimeError(label + " completed naturally after stop")
    elapsed_ms = (time.monotonic() - stop_start) * 1000
    if elapsed_ms > 2000:
        raise RuntimeError(label + " stop took too long: %.1f ms" % elapsed_ms)
    print("stop during " + label + ": %.1f ms" % elapsed_ms)
    finish(sock, process)


stop_case("long-propagate.script", "stop-propagate", "long Propagate")
stop_case("long-targeter.script", "stop-targeter", "targeter loop")

sock, process, _ = start("long-propagate.script", "immediate-stop")
wait_ready(sock)
send(sock, "run")
send(sock, "stop")
end = None
while end is None:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed after immediate stop")
    if message[0] == 6:
        end = message[1]
if end.get("status") != "stopped" or end.get("engine_status") not in (-1, -4):
    raise RuntimeError("immediate stop was lost: " + repr(end))
finish(sock, process)

sock, process, _ = start("simple.script", "second-run")
wait_ready(sock)
send(sock, "run")
while True:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed during first run")
    if message[0] == 6:
        break
send(sock, "run")
sock.settimeout(0.2)
try:
    message = frame(sock)
    if message is not None and message[0] == 6:
        raise RuntimeError("host accepted a second run")
except socket.timeout:
    pass
finish(sock, process)

sock, process, _ = start("long-propagate.script", "close-during-run")
wait_ready(sock)
send(sock, "run")
while True:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed before running")
    if message[0] == 4 and message[1].get("state") == "running":
        break
sock.close()
if process.wait(timeout=5) != 0:
    raise RuntimeError("host crashed when socket closed during run")

sock, process, _ = start("long-propagate.script", "invalid-frame-during-run")
wait_ready(sock)
send(sock, "run")
while True:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed before invalid frame test")
    if message[0] == 4 and message[1].get("state") == "running":
        break
sock.sendall(struct.pack("<I", 16 * 1024 * 1024 + 1))
if process.wait(timeout=5) <= 0:
    raise RuntimeError("host did not exit non-zero on invalid frame during a run")
sock.close()

sock, process, _ = start("noisy.script", "blocked-output-stop")
wait_ready(sock)
send(sock, "run")
while True:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed before noisy run")
    if message[0] == 4 and message[1].get("state") == "running":
        break
time.sleep(0.3)
send(sock, "stop")
sock.settimeout(5)
while True:
    message = frame(sock)
    if message is None:
        raise RuntimeError("host closed before blocked-output stop completed")
    if message[0] == 6:
        if message[1].get("status") != "stopped" or message[1].get("engine_status") != -4:
            raise RuntimeError("blocked-output stop failed: " + repr(message))
        break
sock.close()
if process.wait(timeout=5) != 0:
    raise RuntimeError("host crashed after blocked-output stop")


sock, process, _ = start("simple.script", "socket-close")
wait_ready(sock)
sock.close()
try:
    process.wait(timeout=5)
except subprocess.TimeoutExpired as error:
    process.kill()
    raise RuntimeError("host did not leave after socket close") from error
if process.returncode != 0:
    raise RuntimeError("socket-close host exited with " + str(process.returncode))

xy_points, _ = plot_case("plot-xy.script", "plot-xy", "xy", "xy-report.txt", 2)
orbit_points, _ = plot_case("plot-orbit.script", "plot-orbit", "orbit-view", "orbit-report.txt", 3)
plot_value_cases((start, wait_ready, send, frame, finish), FIXTURES)
pause_case(start, wait_ready, send, frame, finish)
pause_case(start, wait_ready, send, frame, finish, True)
early_pause_case(start, wait_ready, send, frame, finish)
dense_pause_case(start, wait_ready, send, frame, finish,
                 "pause-plot-dense.script", "pause-dense-plain")
dense_pause_case(start, wait_ready, send, frame, finish,
                 "target-plot.script", "pause-dense-target", True)
hidden_targeter_case(run_case)
start_failure_case(HOST, FIXTURES, TEST_ROOT, frame)
init_exception_case(HOST, ENGINE, FIXTURES, TEST_ROOT, frame)
no_log_after_end_case(start, wait_ready, send, frame)
close_during_early_pause_case(start, wait_ready, send, frame)
bad_frame_length_case(start, wait_ready, send, frame)
partial_frame_case(start, wait_ready, send, frame, finish)
oversized_control_case(start, wait_ready, send, frame)
deleted_plot_completed_case(start, wait_ready, send, frame, finish)
deleted_plot_stop_case(start, wait_ready, send, frame, finish)
missing_include_case(start, wait_ready, send, frame, finish)
stdin_socket_case(HOST, ENGINE, FIXTURES, TEST_ROOT, wait_ready, send, frame, finish)
blocked_reader_case(start, wait_ready, send, frame, finish, False)
blocked_reader_case(start, wait_ready, send, frame, finish, True)
silent_caller_case(start, wait_ready, send)

without_plot, no_plot_points = timed_mission("twenty-day.script", "twenty-day")
with_plot, plot_points = timed_mission("twenty-day-plot.script", "twenty-day-plot")
if plot_points == 0:
    raise RuntimeError("20 day plot benchmark emitted no points")
print("plot throughput: %.1f points/s" % (plot_points / with_plot))
print("20 day propagation without plot: %.3f s" % without_plot)
print("20 day propagation with plot: %.3f s" % with_plot)
print("fixture point counts: XY=%d OrbitView=%d" % (xy_points, orbit_points))
openframes_cases(HOST, ENGINE, FIXTURES, TEST_ROOT, start, wait_ready, send, frame, finish)
print("engine-host protocol tests passed")
