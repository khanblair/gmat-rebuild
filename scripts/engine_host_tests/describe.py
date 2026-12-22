def describe_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("check-clean.script", "describe")
    wait_ready(sock)
    send(sock, "describe")
    resources = {}
    commands = []
    summary = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during describe")
        if message[0] == 11:
            part = message[1]
            kind = part.get("kind")
            if kind == "resource-type":
                resources[part["name"]] = part
            elif kind == "commands":
                commands.extend(part.get("names", []))
            elif kind == "summary":
                summary = part
            else:
                raise RuntimeError("unknown describe part: " + repr(part))
        elif message[0] == 6:
            end = message[1]
    if end.get("status") != "completed" or end.get("engine_status") != 1:
        raise RuntimeError("describe ended badly: " + repr(end))
    if summary is None:
        raise RuntimeError("describe sent no summary")
    spacecraft = resources.get("Spacecraft")
    if spacecraft is None:
        raise RuntimeError("describe did not list Spacecraft")
    if not any(field.get("name") == "SMA" for field in spacecraft.get("fields", [])):
        raise RuntimeError("Spacecraft has no SMA field: " + repr(spacecraft))
    if "Propagate" not in commands:
        raise RuntimeError("describe did not list the Propagate command")
    finish(sock, process)
