import os
import socket
import subprocess


def assert_silent_while_paused(sock, frame, label):
    sock.settimeout(1)
    try:
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError(label + ": host closed while paused")
            if message[0] == 8:
                raise RuntimeError(label + ": plot points arrived while paused")
            if message[0] == 6:
                raise RuntimeError(label + ": run ended while paused: " + repr(message))
    except socket.timeout:
        pass
    sock.settimeout(30)


def assert_no_state_after_end(sock, frame, label):
    sock.settimeout(0.1)
    try:
        while True:
            message = frame(sock)
            if message is None:
                break
            if message[0] == 4:
                raise RuntimeError(label + ": run-state arrived after end: " + repr(message))
    except socket.timeout:
        pass
    sock.settimeout(30)


def pause_case(start, wait_ready, send, frame, finish, stop_while_paused=False):
    name = "pause-stop" if stop_while_paused else "pause-resume"
    sock, process, output = start("pause-plot.script", name)
    wait_ready(sock)
    send(sock, "run")
    saw_points = False
    running = False
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed before pause")
        if message[0] == 8:
            saw_points = True
        if message[0] == 4 and message[1].get("state") == "running":
            running = True
        if running and saw_points:
            break
    send(sock, "pause")
    paused = False
    while not paused:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed while pausing")
        if message[0] == 4 and message[1].get("state") == "paused":
            paused = True
        elif message[0] == 6:
            raise RuntimeError("run ended before pause: " + repr(message))
    assert_silent_while_paused(sock, frame, name)
    if stop_while_paused:
        send(sock, "stop")
        expected = "stopped"
    else:
        send(sock, "resume")
        expected = "completed"
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed after pause action")
        if message[0] == 6:
            end = message[1]
    if end.get("status") != expected:
        raise RuntimeError("pause action ended badly: " + repr(end))
    assert_no_state_after_end(sock, frame, name)
    finish(sock, process)
    return output


def early_pause_case(start, wait_ready, send, frame, finish):
    for index in range(3):
        name = "early-pause-" + str(index)
        sock, process, _ = start("pause-plot-dense.script", name)
        wait_ready(sock)
        send(sock, "run")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError(name + ": host closed before running")
            if message[0] == 4 and message[1].get("state") == "running":
                break
            if message[0] == 6:
                raise RuntimeError(name + ": run ended before running: " + repr(message))
        send(sock, "pause")
        while True:
            message = frame(sock)
            if message is None:
                raise RuntimeError(name + ": host closed while pausing")
            if message[0] == 4 and message[1].get("state") == "paused":
                break
            if message[0] == 6:
                raise RuntimeError(name + ": run ended before pause: " + repr(message))
        assert_silent_while_paused(sock, frame, name)
        if index == 0:
            send(sock, "resume")
            resumed = False
            saw_points = False
            while not (resumed and saw_points):
                message = frame(sock)
                if message is None:
                    raise RuntimeError(name + ": host closed after resume")
                if message[0] == 4 and message[1].get("state") == "running":
                    resumed = True
                elif message[0] == 8 and resumed:
                    saw_points = True
                elif message[0] == 6:
                    raise RuntimeError(name + ": run ended unexpectedly: " + repr(message))
        send(sock, "stop")
        end = None
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError(name + ": host closed after stop")
            if message[0] == 6:
                end = message[1]
        if end.get("status") != "stopped":
            raise RuntimeError(name + ": unexpected end: " + repr(end))
        assert_no_state_after_end(sock, frame, name)
        finish(sock, process)


def dense_pause_case(start, wait_ready, send, frame, finish, script_name, output_name,
                     expect_solver=False):
    sock, process, _ = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    running = False
    saw_points = False
    while not (running and saw_points):
        message = frame(sock)
        if message is None:
            raise RuntimeError(output_name + ": host closed before points")
        if message[0] == 4 and message[1].get("state") == "running":
            running = True
        elif message[0] == 8:
            saw_points = True
        elif message[0] == 6:
            raise RuntimeError(output_name + ": run ended before pause: " + repr(message))
    send(sock, "pause")
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError(output_name + ": host closed while pausing")
        if message[0] == 4 and message[1].get("state") == "paused":
            break
        if message[0] == 6:
            raise RuntimeError(output_name + ": run ended before paused: " + repr(message))
    assert_silent_while_paused(sock, frame, output_name)
    send(sock, "resume")
    resumed = False
    resumed_points = False
    while not (resumed and resumed_points):
        message = frame(sock)
        if message is None:
            raise RuntimeError(output_name + ": host closed after resume")
        if message[0] == 4 and message[1].get("state") == "running":
            resumed = True
        elif message[0] == 8 and resumed:
            resumed_points = True
        elif message[0] == 6:
            raise RuntimeError(output_name + ": run ended before resumed points: " + repr(message))
    send(sock, "stop")
    solver = []
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError(output_name + ": host closed after stop")
        if message[0] == 5:
            solver.append(message[1])
        elif message[0] == 6:
            end = message[1]
    if end.get("status") != "stopped":
        raise RuntimeError(output_name + ": unexpected end: " + repr(end))
    if expect_solver and not any(item.get("name") == "DC" for item in solver):
        raise RuntimeError(output_name + ": missing solver result: " + repr(solver))
    assert_no_state_after_end(sock, frame, output_name)
    finish(sock, process)


def hidden_targeter_case(run_case):
    output, end, _, solver = run_case(
        "repeated-target-hidden.script", "repeated-target-hidden"
    )
    if end.get("status") != "completed":
        raise RuntimeError("hidden targeter unexpected end: " + repr(end))
    if solver != [{"name": "DC", "status": "not-converged", "source": "engine-object"}]:
        raise RuntimeError("hidden targeter failure was lost: " + repr(solver))
    progress_files = [
        name for name in os.listdir(output)
        if name.endswith(".data") or name.startswith("DC")
    ]
    if progress_files:
        raise RuntimeError("hidden targeter created solver progress file: " + repr(progress_files))


def start_failure_case(host_bin, fixtures_dir, test_root, frame):
    missing_engine = os.path.join(test_root, "missing-engine")
    for index in range(5):
        parent, child = socket.socketpair()
        output = os.path.join(test_root, "start-failure-" + str(index))
        os.mkdir(output)
        process = subprocess.Popen(
            [host_bin, missing_engine, os.path.join(fixtures_dir, "simple.script"),
             str(child.fileno()), output],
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
                    if end is not None:
                        raise RuntimeError("load-error arrived after end")
                    load_error = message[1]
                elif message[0] == 6:
                    end = message[1]
        finally:
            parent.close()
        code = process.wait(timeout=5)
        if code != 1:
            raise RuntimeError("start failure exited with " + str(code))
        if load_error is None or "initialization failed" not in load_error.get("message", ""):
            raise RuntimeError("start failure lost load-error: " + repr(load_error))
        if end != {"status": "load-error", "engine_status": -1, "plot_points_dropped": 0}:
            raise RuntimeError("start failure lost end: " + repr(end))
