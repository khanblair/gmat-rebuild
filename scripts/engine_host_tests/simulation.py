def _run_mission(start, wait_ready, send, frame, finish, script_name, output_name):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    solver = []
    load_error = None
    end = None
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
    finish(sock, process)
    return output, end, load_error, solver


def simulation_cases(start, wait_ready, send, frame, finish):
    # A Simulator makes measurements and has no convergence: no solver result may be sent.
    output, end, load_error, solver = _run_mission(
        start, wait_ready, send, frame, finish, "simulator-run.script", "simulator-run")
    if load_error is not None:
        raise RuntimeError("simulation mission returned a load error: " + repr(load_error))
    if end.get("status") != "completed":
        raise RuntimeError("simulation mission did not complete: " + repr(end))
    if solver:
        raise RuntimeError("simulator was reported as a solver result: " + repr(solver))

    # A Simulator that fails must end the run as an error, not as completed.
    _, end, load_error, solver = _run_mission(
        start, wait_ready, send, frame, finish, "simulator-fails.script", "simulator-fails")
    if load_error is not None:
        raise RuntimeError("failing simulation returned a load error: " + repr(load_error))
    if end.get("status") != "run-error" or end.get("engine_status") != -2:
        raise RuntimeError("failing simulation did not end as run-error: " + repr(end))
    if any(item.get("name") == "Sim" for item in solver):
        raise RuntimeError("failing simulator was reported as a solver result: " + repr(solver))

    # The load error must start with the GMAT error text, so a client that cuts the
    # message at 200 bytes still sees the field and the file name.
    _, end, load_error, _ = _run_mission(
        start, wait_ready, send, frame, finish, "horizon-mask-load-error.script",
        "horizon-mask-load-error")
    if end.get("status") != "load-error" or load_error is None:
        raise RuntimeError("bad mask file was not a load error: " + repr((load_error, end)))
    message = load_error.get("message", "")
    if not message.startswith("**** ERROR ****"):
        raise RuntimeError("load error does not start with the error text: " + repr(message[:200]))
    head = message.encode("utf-8")[:200].decode("utf-8", errors="ignore")
    if "MaskFileName" not in head or "missing_horizon_mask_file_for_test.txt" not in head:
        raise RuntimeError("load error first 200 bytes do not name the field: " + repr(head))
    if 4 not in load_error.get("lines", []):
        raise RuntimeError("load error lost its line number: " + repr(load_error))
