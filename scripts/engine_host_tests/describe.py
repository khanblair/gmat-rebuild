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
    expect_default(spacecraft, "DryMass", "850")
    expect_default(spacecraft, "DateFormat", "TAIModJulian")
    expect_default(resources["ReportFile"], "LeftJustify", "On")
    expect_default(resources["ConicalFOV"], "Alpha", "255")
    finish(sock, process)


def expect_default(resource, name, value):
    resource_name = resource["name"]
    field = next((f for f in resource.get("fields", []) if f.get("name") == name), None)
    if field is None:
        raise RuntimeError(resource_name + " has no " + name + " field")
    if field.get("default") != value:
        raise RuntimeError(resource_name + "." + name + " default is " + repr(field.get("default")) +
                           ", expected " + repr(value))
