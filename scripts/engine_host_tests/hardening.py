import os
import socket
import struct
import subprocess
import time


def no_log_after_end_case(start, wait_ready, send, frame):
    sock, process, output = start("simple.script", "no-log-after-end")
    try:
        wait_ready(sock)
        send(sock, "run")
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("no-log-after-end: host closed before end")
            if message[0] == 6:
                end = message[1]
        if end.get("status") != "completed":
            raise RuntimeError("no-log-after-end: unexpected end: " + repr(end))
        sock.sendall(struct.pack("<I", 0))
        extra = []
        while True:
            message = frame(sock)
            if message is None:
                break
            extra.append(message)
        if extra:
            raise RuntimeError("frames arrived after end: " + repr(extra))
        code = process.wait(timeout=5)
        if code == 0:
            raise RuntimeError("zero-length frame after end exited 0")
        with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
            if "Protocol error:" not in log_file.read():
                raise RuntimeError("protocol error was not logged to GmatLog.txt")
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def close_during_early_pause_case(start, wait_ready, send, frame):
    sock, process, _ = start("pause-plot-dense.script", "close-early-pause")
    try:
        wait_ready(sock)
        send(sock, "run")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError("close-early-pause: host closed before running")
            if message[0] == 4 and message[1].get("state") == "running":
                break
        send(sock, "pause")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError("close-early-pause: host closed before paused")
            if message[0] == 4 and message[1].get("state") == "paused":
                break
        sock.close()
        code = process.wait(timeout=5)
        if code != 0:
            raise RuntimeError("close-early-pause exited with " + str(code))
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def init_exception_case(host_bin, engine_dir, fixtures_dir, test_root, frame):
    blocking_file = os.path.join(test_root, "output-is-file")
    with open(blocking_file, "w", encoding="utf-8") as handle:
        handle.write("occupied\n")
    parent, child = socket.socketpair()
    process = subprocess.Popen(
        [host_bin, engine_dir, os.path.join(fixtures_dir, "simple.script"),
         str(child.fileno()), blocking_file],
        pass_fds=(child.fileno(),),
        stderr=subprocess.DEVNULL,
    )
    child.close()
    parent.settimeout(5)
    load_error = None
    end = None
    try:
        while True:
            message = frame(parent)
            if message is None:
                break
            if message[0] == 3:
                load_error = message[1]
            elif message[0] == 6:
                end = message[1]
    finally:
        parent.close()
    code = process.wait(timeout=5)
    if code != 1:
        raise RuntimeError("init exception exited with " + str(code))
    if load_error is None or not load_error.get("message"):
        raise RuntimeError("init exception lost load-error: " + repr(load_error))
    if end != {"status": "load-error", "engine_status": -1, "plot_points_dropped": 0}:
        raise RuntimeError("init exception lost end: " + repr(end))


def bad_frame_length_case(start, wait_ready, send, frame):
    sock, process, output = start("long-propagate.script", "zero-frame-during-run")
    try:
        wait_ready(sock)
        send(sock, "run")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError("zero-frame-during-run: host closed before running")
            if message[0] == 4 and message[1].get("state") == "running":
                break
        sock.sendall(struct.pack("<I", 0))
        code = process.wait(timeout=5)
        if code <= 0:
            raise RuntimeError("zero-length frame exited with " + str(code))
        with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
            log = log_file.read()
        if "Mission run completed." in log:
            raise RuntimeError("zero-length frame did not stop the run")
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def partial_frame_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("simple.script", "partial-frame")
    try:
        wait_ready(sock)
        send(sock, "run")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError("partial-frame: host closed before running")
            if message[0] == 4 and message[1].get("state") == "running":
                break
        sock.sendall(b"\x10\x00")
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("partial-frame: host closed before end")
            if message[0] == 6:
                end = message[1]
        if end.get("status") != "completed":
            raise RuntimeError("partial-frame: unexpected end: " + repr(end))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def oversized_control_case(start, wait_ready, send, frame):
    sock, process, output = start("long-propagate.script", "oversized-control")
    try:
        wait_ready(sock)
        send(sock, "run")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError("oversized-control: host closed before running")
            if message[0] == 4 and message[1].get("state") == "running":
                break
        payload = b" " * 1025
        sock.sendall(struct.pack("<I", len(payload) + 1) + bytes([16]) + payload)
        code = process.wait(timeout=5)
        if code <= 0:
            raise RuntimeError("oversized control frame exited with " + str(code))
        with open(os.path.join(output, "GmatLog.txt"), encoding="utf-8") as log_file:
            log = log_file.read()
        if "Protocol error:" not in log:
            raise RuntimeError("oversized control frame was not rejected")
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def missing_include_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("missing-include.script", "missing-include")
    try:
        wait_ready(sock)
        send(sock, "run")
        load_error = None
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("missing-include: host closed before end")
            if message[0] == 4 and message[1].get("state") == "running":
                raise RuntimeError("missing-include: run started")
            if message[0] == 3:
                load_error = message[1]
            elif message[0] == 6:
                end = message[1]
        if load_error is None or "missing-include-file.script" not in load_error.get("message", ""):
            raise RuntimeError("missing include lost file name: " + repr(load_error))
        if 5 not in load_error.get("lines", []):
            raise RuntimeError("missing include lost line number: " + repr(load_error))
        if end != {"status": "load-error", "engine_status": -1, "plot_points_dropped": 0}:
            raise RuntimeError("missing include end: " + repr(end))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def stop_before_run_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("simple.script", "stop-before-run")
    try:
        wait_ready(sock)
        send(sock, "stop")
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("stop-before-run: host closed before end")
            if message[0] == 6:
                end = message[1]
            else:
                raise RuntimeError("stop-before-run sent unexpected frame: " + repr(message))
        if end != {"status": "stopped", "engine_status": -1, "plot_points_dropped": 0}:
            raise RuntimeError("stop-before-run end: " + repr(end))
        send(sock, "run")
        send(sock, "stop")
        sock.settimeout(1)
        try:
            extra = frame(sock)
        except socket.timeout:
            extra = None
        if extra is not None:
            raise RuntimeError("frames after stop-before-run: " + repr(extra))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def deleted_plot_completed_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("deleted-plot.script", "deleted-plot-completed")
    try:
        wait_ready(sock)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        send(sock, "run")
        pauses = 0
        points = 0
        plot_end_dropped = 0
        local_end = False
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("deleted-plot-completed: host closed before end")
            if message[0] == 8 and message[1].get("name") == "LocalXY":
                points += len(message[1].get("points", []))
                if pauses == 0:
                    pauses = 1
                    time.sleep(1.0)
            elif message[0] == 9 and message[1].get("name") == "LocalXY":
                local_end = True
                plot_end_dropped += message[1].get("dropped_points", 0)
            elif message[0] == 6:
                end = message[1]
        if points == 0 or not local_end:
            raise RuntimeError("deleted-plot-completed missed LocalXY frames: " + repr(end))
        if end.get("status") != "completed":
            raise RuntimeError("deleted-plot-completed did not complete: " + repr(end))
        if end.get("plot_points_dropped") != 0 or plot_end_dropped != 0:
            raise RuntimeError("deleted-plot-completed dropped points: " + repr(end))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def deleted_plot_stop_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("deleted-plot.script", "deleted-plot-stop")
    try:
        wait_ready(sock)
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        send(sock, "run")
        saw_local = False
        while not saw_local:
            message = frame(sock)
            if message is None:
                raise RuntimeError("deleted-plot-stop: host closed before LocalXY points")
            if message[0] == 8 and message[1].get("name") == "LocalXY":
                saw_local = True
            elif message[0] == 6:
                raise RuntimeError("deleted-plot-stop: ended before LocalXY points: " + repr(message))
        time.sleep(1.0)
        send(sock, "stop")
        sock.settimeout(60)
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("deleted-plot-stop: host closed before end")
            if message[0] == 6:
                end = message[1]
        if end.get("status") != "stopped":
            raise RuntimeError("deleted-plot-stop: did not stop: " + repr(end))
        if end.get("plot_points_dropped", 0) < 1056:
            raise RuntimeError("deleted-plot-stop lost deleted plot drops: " + repr(end))
        finish(sock, process)
    finally:
        sock.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def stdin_socket_case(host_bin, engine_dir, fixtures_dir, test_root, wait_ready, send,
                      frame, finish):
    parent, child = socket.socketpair()
    output = os.path.join(test_root, "stdin-socket")
    os.mkdir(output)
    process = subprocess.Popen(
        [host_bin, engine_dir, os.path.join(fixtures_dir, "simple.script"), "0", output],
        stdin=child,
        stderr=subprocess.DEVNULL,
    )
    child.close()
    parent.settimeout(30)
    try:
        wait_ready(parent)
        send(parent, "run")
        end = None
        while end is None:
            message = frame(parent)
            if message is None:
                raise RuntimeError("stdin-socket: host closed before end")
            if message[0] == 6:
                end = message[1]
        if end.get("status") != "completed":
            raise RuntimeError("stdin-socket: unexpected end: " + repr(end))
        if not os.path.isfile(os.path.join(output, "result.txt")):
            raise RuntimeError("stdin-socket: report missing")
        finish(parent, process)
    finally:
        parent.close()
        if process.poll() is None:
            process.kill()
            process.wait()
