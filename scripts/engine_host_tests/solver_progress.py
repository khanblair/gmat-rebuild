import os
import re


def _run_progress_case(start, wait_ready, send, frame, finish, script_name,
                       output_name):
    sock, process, output = start(script_name, output_name)
    wait_ready(sock)
    send(sock, "run")
    progress = []
    load_error = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during solver progress fixture " + script_name)
        if message[0] == 3:
            load_error = message[1]
        elif message[0] == 14:
            progress.append(message[1])
        elif message[0] == 6:
            end = message[1]
    finish(sock, process)
    return output, progress, load_error, end


def _number(value):
    return float(value)


def _last_report_values(path):
    number = r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?"
    variable = re.compile(r"^\s*(\S+)\s*=\s*(" + number + r")")
    goal = re.compile(
        r"^\s*(\S+)\s+Desired:\s*(" + number + r")\s+Achieved:\s*(" + number + r")"
    )
    variables = {}
    goals = {}
    with open(path, encoding="utf-8") as report:
        for line in report:
            match = variable.search(line)
            if match:
                variables[match.group(1)] = _number(match.group(2))
            match = goal.search(line)
            if match:
                goals[match.group(1)] = (_number(match.group(2)), _number(match.group(3)))
    return variables, goals


def _close(actual, expected):
    scale = max(abs(actual), abs(expected), 1.0)
    return abs(actual - expected) / scale <= 1e-12


def _check_target_report(output, progress):
    final = progress[-1]
    report = os.path.join(output, "DifferentialCorrectorDC.data")
    variables, goals = _last_report_values(report)
    actual_variables = {item["name"]: item["value"] for item in final["variables"]}
    actual_goals = {
        item["name"]: (item["desired"], item["achieved"])
        for item in final["goals"]
    }
    for name, value in variables.items():
        if name not in actual_variables or not _close(actual_variables[name], value):
            raise RuntimeError("solver variable/report mismatch: " + repr((name, value, final)))
    for name, values in goals.items():
        if name not in actual_goals or not all(_close(a, b) for a, b in zip(actual_goals[name], values)):
            raise RuntimeError("solver goal/report mismatch: " + repr((name, values, final)))


def solver_progress_cases(start, wait_ready, send, frame, finish, test_root):
    output, progress, load_error, end = _run_progress_case(
        start, wait_ready, send, frame, finish,
        "target-converges.script", "solver-progress-converges"
    )
    if load_error is not None or end.get("status") != "completed":
        raise RuntimeError("converging progress fixture ended badly: " + repr((load_error, end)))
    if not progress or progress[-1].get("status") != "converged" or not progress[-1].get("final"):
        raise RuntimeError("converging targeter lost final progress: " + repr(progress))
    if sum(item.get("final", False) for item in progress) != 1:
        raise RuntimeError("converging targeter emitted duplicate final progress: " + repr(progress))
    if any(item.get("name") != "DC" for item in progress):
        raise RuntimeError("targeter progress has the wrong solver: " + repr(progress))
    if [item["iteration"] for item in progress] != list(range(1, len(progress) + 1)):
        raise RuntimeError("targeter progress iterations are not consecutive: " + repr(progress))
    _check_target_report(output, progress)

    _, not_converged, load_error, end = _run_progress_case(
        start, wait_ready, send, frame, finish,
        "target-not-converged.script", "solver-progress-not-converged"
    )
    if load_error is not None or end.get("status") != "completed":
        raise RuntimeError("non-converging progress fixture ended badly: " + repr((load_error, end)))
    if not not_converged or not_converged[-1].get("status") != "not-converged":
        raise RuntimeError("non-converging targeter lost final progress: " + repr(not_converged))
    if sum(item.get("final", False) for item in not_converged) != 1:
        raise RuntimeError("non-converging targeter emitted duplicate final progress: " + repr(not_converged))

    _, repeated, load_error, end = _run_progress_case(
        start, wait_ready, send, frame, finish,
        "solver-progress-loop.script", "solver-progress-loop"
    )
    if load_error is not None or end.get("status") != "completed":
        raise RuntimeError("loop progress fixture ended badly: " + repr((load_error, end)))
    finals = [item for item in repeated if item.get("final")]
    if len(finals) != 2 or len(repeated) != 2 or any(item["iteration"] != 1 for item in finals):
        raise RuntimeError("loop did not reset solver progress for each pass: " + repr(repeated))

    _, no_solver, load_error, end = _run_progress_case(
        start, wait_ready, send, frame, finish,
        "simple.script", "solver-progress-none"
    )
    if load_error is not None or end.get("status") != "completed" or no_solver:
        raise RuntimeError("mission without solver emitted progress: " + repr((no_solver, end)))

    output, optimizer, load_error, end = _run_progress_case(
        start, wait_ready, send, frame, finish,
        "solver-progress-optimize.script", "solver-progress-optimizer"
    )
    if load_error is not None and "Yukon" in load_error.get("message", ""):
        print("SKIPPED optimizer progress check: this engine has no Yukon plugin")
        return
    if load_error is not None or end.get("status") != "completed":
        raise RuntimeError("optimizer progress fixture ended badly: " + repr((load_error, end)))
    if not optimizer or optimizer[-1].get("name") != "Yukon1" or not optimizer[-1].get("final"):
        raise RuntimeError("optimizer progress was not emitted: " + repr(optimizer))
    if sum(item.get("final", False) for item in optimizer) != 1:
        raise RuntimeError("optimizer emitted duplicate final progress: " + repr(optimizer))
    report_variables, _ = _last_report_values(
        os.path.join(output, "YukonYukon1.data")
    )
    final_variables = {item["name"]: item["value"] for item in optimizer[-1]["variables"]}
    for name, value in report_variables.items():
        if name not in final_variables:
            raise RuntimeError("optimizer missing report variable: " + repr((name, optimizer[-1])))
        actual = final_variables[name]
        # Yukon may publish its last 1e-7 perturbation in the listener while
        # its report records the nominal value from the same evaluation.
        if not (_close(actual, value) or _close(actual - 1e-7, value)):
            raise RuntimeError("optimizer variable/report mismatch: " + repr((name, value, optimizer[-1])))
