import os
import shutil
import tempfile
import time


def check_case(start, wait_ready, send, frame, finish, script_name, output_name):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "check")
    result = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during check " + script_name)
        if message[0] == 10:
            result = message[1]
        elif message[0] == 6:
            end = message[1]
    if result is None:
        raise RuntimeError("check result missing for " + script_name)
    if end.get("status") != "completed" or end.get("engine_status") != 1:
        raise RuntimeError("check ended badly: " + repr(end))
    finish(sock, process)
    return output, result


def check_cases(start, wait_ready, send, frame, finish):
    clean_output, clean_check = check_case(
        start, wait_ready, send, frame, finish, "check-clean.script", "check-clean")
    if any(clean_check.get(name) for name in
           ("python_calls", "matlab_calls", "outputs", "files", "risks", "unknown")):
        raise RuntimeError("clean check was not empty: " + repr(clean_check))
    if os.path.exists(os.path.join(clean_output, "inside-function.txt")):
        raise RuntimeError("clean check created a mission output")

    _, plot_check = check_case(
        start, wait_ready, send, frame, finish, "check-plots.script", "check-plots")
    if any(plot_check.get(name) for name in
           ("python_calls", "matlab_calls", "outputs", "files", "risks", "unknown")):
        raise RuntimeError("plot check was not empty: " + repr(plot_check))

    include_output, include_check = check_case(
        start, wait_ready, send, frame, finish, "check-include.script", "check-include")
    include_paths = [item.get("path") for item in include_check.get("files", [])]
    if not any(path and path.endswith("check-include-file.script") for path in include_paths):
        raise RuntimeError("check missed included file: " + repr(include_check))
    if os.path.exists(os.path.join(include_output, "result.txt")):
        raise RuntimeError("include check created a mission output")

    _, string_check = check_case(
        start, wait_ready, send, frame, finish,
        "check-string-include.script", "check-string-include")
    if not any(item.get("path", "").endswith("check-include-file.script")
               for item in string_check.get("files", [])):
        raise RuntimeError("String include was hidden: " + repr(string_check))

    function_output, function_check = check_case(
        start, wait_ready, send, frame, finish, "check-function.script", "check-function")
    function_paths = [item.get("path") for item in function_check.get("files", [])]
    if not any(path and path.endswith("CheckOutput.gmf") for path in function_paths):
        raise RuntimeError("check missed GmatFunction file: " + repr(function_check))
    if os.path.exists(os.path.join(function_output, "inside-function.txt")):
        raise RuntimeError("GmatFunction check created a mission output")

    _, split_check = check_case(
        start, wait_ready, send, frame, finish,
        "check-split-function.script", "check-split-function")
    if not any(item.get("path", "").endswith("CheckOutput.gmf")
               for item in split_check.get("files", [])):
        raise RuntimeError("cross-file function was hidden: " + repr(split_check))

    paths_output, paths_check = check_case(
        start, wait_ready, send, frame, finish, "check-paths.script", "check-paths")
    paths = {item.get("field"): item.get("path")
             for item in paths_check.get("outputs", [])}
    if paths.get("AbsoluteReport.Filename") != "/private/tmp/gmat-rebuild-check-absolute.txt":
        raise RuntimeError("check did not resolve absolute output: " + repr(paths_check))
    if not paths.get("ParentReport.Filename", "").endswith("/gmat-rebuild-check-parent.txt"):
        raise RuntimeError("check did not resolve parent output: " + repr(paths_check))
    if os.path.exists(os.path.join(paths_output, "gmat-rebuild-check-parent.txt")):
        raise RuntimeError("path check created a mission output")

    sock, process, linked_output = start("check-symlink.script", "check-symlink")
    wait_ready(sock)
    os.symlink(os.path.dirname(linked_output), os.path.join(linked_output, "link"))
    send(sock, "check")
    linked_result = None
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("symlink check closed before end")
        if message[0] == 10:
            linked_result = message[1]
        if message[0] == 6:
            break
    expected = os.path.realpath(os.path.join(linked_output, "link",
                                             "check-symlink-output.txt"))
    if linked_result is None or not any(
        item.get("path") == expected for item in linked_result.get("outputs", [])):
        raise RuntimeError("symlink output was not resolved: " + repr(linked_result))
    if os.path.exists(expected):
        raise RuntimeError("symlink check created a mission output")
    finish(sock, process)

    sock, process, _ = start("check-device.script", "check-device.script-check")
    wait_ready(sock)
    send(sock, "check")
    load_error = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during check-device.script")
        if message[0] == 3:
            load_error = message[1]
        elif message[0] == 6:
            end = message[1]
    if end.get("status") != "load-error" or load_error is None:
        raise RuntimeError("unsafe source was not rejected: " + repr(end))
    finish(sock, process)

    # The Python fixture must load, so that the check runs and lists the call.
    _, python_check, python_load_error, python_end = run_check(
        start, wait_ready, send, frame, finish, "check-python.script", "check-python")
    if python_end.get("status") != "completed" or python_load_error is not None:
        raise RuntimeError("Python fixture did not load: " + repr((python_load_error, python_end)))
    if not any(item.get("name") == "hostile.run"
               for item in (python_check or {}).get("python_calls", [])):
        raise RuntimeError("Python.module.function call was not listed: " + repr(python_check))

    # A FunctionPath that is not at the start of a line must be listed, as the guard reads it.
    _, comment_check, comment_error, comment_end = run_check(
        start, wait_ready, send, frame, finish,
        "check-function-in-comment.script", "check-function-in-comment")
    if comment_end.get("status") != "completed" or comment_error is not None:
        raise RuntimeError("FunctionPath comment fixture did not load: " + repr(comment_end))
    if not any(item.get("path", "").endswith("CheckOutput.gmf")
               for item in (comment_check or {}).get("files", [])):
        raise RuntimeError("FunctionPath not at line start was hidden: " + repr(comment_check))

    # ForceModel.External needs the External Force Model plugin. Without it the
    # mission must end load-error. With it, the external call must be listed.
    _, external_check, external_error, external_end = run_check(
        start, wait_ready, send, frame, finish,
        "check-external-force.script", "check-external-force")
    if external_end.get("status") == "completed" and external_error is None:
        if not any(item.get("name") == "GetDerivatives"
                   for item in (external_check or {}).get("python_calls", [])):
            raise RuntimeError("external force model call was not listed: " + repr(external_check))
        if any(item.get("reason") == "ExternalForceModel requires Python plugin"
               for item in (external_check or {}).get("unknown", [])):
            raise RuntimeError("loaded external force model was reported unknown: " +
                               repr(external_check))
    elif external_end.get("status") != "load-error" or external_error is None:
        raise RuntimeError("external force model fixture ended badly: " + repr(external_end))

    # A mission with a ForceModel must not be unknown for a field the script never sets,
    # and a report it writes is an output, not an input.
    simple_output, simple_check, simple_error, simple_end = run_check(
        start, wait_ready, send, frame, finish, "simple.script", "check-simple")
    if simple_end.get("status") != "completed" or simple_error is not None:
        raise RuntimeError("simple fixture did not load: " + repr(simple_end))
    if any(item.get("reason") == "file path was not exposed"
           for item in (simple_check or {}).get("unknown", [])):
        raise RuntimeError("unset ForceModel field was reported unknown: " + repr(simple_check))
    report_path = os.path.realpath(os.path.join(simple_output, "result.txt"))
    if not any(item.get("field") == "Result.Filename" and item.get("path") == report_path
               for item in simple_check.get("outputs", [])):
        raise RuntimeError("report was not listed as an output: " + repr(simple_check))
    if any(item.get("path") == report_path for item in simple_check.get("files", [])):
        raise RuntimeError("report was listed as an input file: " + repr(simple_check))

    # Every listed input must exist, and a gravity file GMAT finds in its own data folder
    # must not be listed as a file in the mission folder.
    for item in (simple_check or {}).get("files", []):
        if not os.path.exists(item.get("path", "")):
            raise RuntimeError("simple.script listed a file that does not exist: " + repr(item))
        if item.get("path", "").endswith("tests/fixtures/JGM2.cof"):
            raise RuntimeError("simple.script looked for JGM2.cof in the mission folder: " + repr(item))

    # A gravity file next to the mission is the one GMAT reads, so it must be listed.
    _, local_check, local_error, local_end = run_check(
        start, wait_ready, send, frame, finish,
        "check-gravity-local.script", "check-gravity-local")
    if local_end.get("status") != "completed" or local_error is not None:
        raise RuntimeError("local gravity fixture did not load: " + repr(local_end))
    if not any(item.get("path", "").endswith("/tests/fixtures/LocalGravity.cof")
               and item.get("inside_engine") is False
               for item in (local_check or {}).get("files", [])):
        raise RuntimeError("gravity file next to the mission was not listed: " + repr(local_check))

    # A solver's report file is an output too.
    target_output, target_check, target_error, target_end = run_check(
        start, wait_ready, send, frame, finish, "target-converges.script", "check-target")
    if target_end.get("status") != "completed" or target_error is not None:
        raise RuntimeError("target fixture did not load: " + repr(target_end))
    if any(item.get("reason") == "file path was not exposed"
           for item in (target_check or {}).get("unknown", [])):
        raise RuntimeError("unset ForceModel field was reported unknown: " + repr(target_check))
    solver_outputs = [item.get("path") for item in target_check.get("outputs", [])
                      if item.get("field") == "DC.ReportFile"]
    if not solver_outputs:
        raise RuntimeError("solver report was not listed as an output: " + repr(target_check))
    if any(item.get("path") in solver_outputs for item in target_check.get("files", [])):
        raise RuntimeError("solver report was listed as an input file: " + repr(target_check))
    for item in target_check.get("files", []):
        if not os.path.exists(item.get("path", "")):
            raise RuntimeError("target-converges.script listed a file that does not exist: " + repr(item))
        if item.get("path", "").endswith("tests/fixtures/JGM2.cof"):
            raise RuntimeError("target-converges.script looked for JGM2.cof in the mission folder: " + repr(item))

    # An #Include that does not start its line must be listed, as the guard reads it.
    _, include_comment_check, include_comment_error, include_comment_end = run_check(
        start, wait_ready, send, frame, finish,
        "check-include-in-comment.script", "check-include-in-comment")
    if include_comment_end.get("status") != "completed" or include_comment_error is not None:
        raise RuntimeError("include comment fixture did not load: " + repr(include_comment_end))
    if not any(item.get("path", "").endswith("check-include-file.script")
               for item in (include_comment_check or {}).get("files", [])):
        raise RuntimeError("#Include not at line start was hidden: " + repr(include_comment_check))

    # Nesting deeper than the shared limit (32) must be reported as unknown.
    _, deep_check, deep_error, deep_end = run_check(
        start, wait_ready, send, frame, finish, "check-deep-commands.script", "check-deep-commands")
    if deep_end.get("status") != "completed" or deep_error is not None:
        raise RuntimeError("deep-nesting fixture did not load: " + repr(deep_end))
    if not any("nesting exceeds" in item.get("reason", "")
               for item in (deep_check or {}).get("unknown", [])):
        raise RuntimeError("deep command nesting was not reported unknown: " + repr(deep_check))

    check_guarded_includes(start, wait_ready, send, frame, finish)
    check_outside_inputs(start, wait_ready, send, frame, finish)


def run_check(start, wait_ready, send, frame, finish, script, output_name):
    """Run one check and return what the host sent, without judging it."""
    sock, process, output = start(script, output_name)
    result = None
    load_error = None
    end = None
    try:
        wait_ready(sock)
        send(sock, "check")
        while end is None:
            message = frame(sock)
            if message is None:
                raise RuntimeError("host closed during check " + output_name)
            if message[0] == 10:
                result = message[1]
            elif message[0] == 3:
                load_error = message[1]
            elif message[0] == 6:
                end = message[1]
    except Exception:
        # A hung host must not keep running after the test has failed.
        process.kill()
        raise
    finish(sock, process)
    return output, result, load_error, end


def check_guarded_includes(start, wait_ready, send, frame, finish):
    """Includes that GMAT would open must be refused before interpretation."""
    fifo_dir = tempfile.mkdtemp(prefix="check-fifo-")
    try:
        fifo_path = os.path.join(fifo_dir, "fifo.script")
        os.mkfifo(fifo_path)
        fifo_mission = os.path.join(fifo_dir, "fifo-mission.script")
        with open(fifo_mission, "w") as mission:
            mission.write("#Include '" + fifo_path + "'\n\nBeginMissionSequence;\n")
        cases = (
            ("check-dev-zero-include.script", "check-dev-zero-include"),
            ("check-device-include.script", "check-device-include"),
            (fifo_mission, "check-fifo-include"),
        )
        for script, output_name in cases:
            started = time.monotonic()
            _, _, load_error, end = run_check(
                start, wait_ready, send, frame, finish, script, output_name)
            elapsed = time.monotonic() - started
            if end.get("status") != "load-error" or load_error is None:
                raise RuntimeError(script + " was not refused: " + repr(end))
            if elapsed > 20:
                raise RuntimeError(script + " took too long to refuse: %.1f s" % elapsed)
    finally:
        shutil.rmtree(fifo_dir, ignore_errors=True)


def check_outside_inputs(start, wait_ready, send, frame, finish):
    """A kernel or EOP file outside the engine folder must never look clean."""
    cases = (
        ("check-spk-outside.script", "check-spk-outside", "check-outside-kernel.bsp"),
        ("check-eop-outside.script", "check-eop-outside", "check-outside-eop.txt"),
    )
    for script, output_name, file_name in cases:
        _, result, load_error, end = run_check(
            start, wait_ready, send, frame, finish, script, output_name)
        if end.get("status") == "load-error" and load_error is not None:
            continue
        listed = [item for item in (result or {}).get("files", [])
                  if item.get("path", "").endswith(file_name)
                  and item.get("inside_engine") is False]
        if end.get("status") != "completed" or not listed:
            raise RuntimeError(script + " hid an outside input: " + repr(result))
