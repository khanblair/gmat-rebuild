import os
import re
import subprocess

# Tests for the OpenFrames resource types: OpenFramesInterface, OpenFramesView,
# OpenFramesVector and OpenFramesSensorMask. Sample loading uses the save
# helper, which loads a script with GMAT's parser and writes it back.

CREATE = re.compile(r"^\s*Create\s+(OpenFrames(?:Interface|View|Vector|SensorMask))\s+(\w+)", re.M)
HARD_FAILURE = re.compile(r"OpenFrames|has no parameter defined|does not take a|is not a valid value|out of range for")
NOT_PERMITTED = re.compile(r'field name "\w+" on object "(\w+)" is not permitted')
# Sample folders under third_party, relative to the third_party folder.
SAMPLE_ROOTS = [os.path.join("gmat", "application", "samples"),
                os.path.join("gmat-mac", "samples")]


def normal(value):
    text = value.strip().replace("'", "").replace('"', "")
    text = re.sub(r"\s*([\[\]{},])\s*", r"\1", text).strip()
    out = []
    for part in re.split(r"([\[\]{},])", text):
        if part in ("[", "]", "{", "}", ","):
            out.append(part)
            continue
        for token in part.split():
            out.append(canonical(token))
    return " ".join(out)


def canonical(token):
    try:
        return repr(float(token))
    except ValueError:
        return token.lower() if token.lower() in ("true", "false") else token


def objects_and_values(text):
    objects = {}
    for match in CREATE.finditer(text):
        objects[match.group(2)] = match.group(1)
    values = {}
    for line in text.splitlines():
        code = line.split("%", 1)[0].strip()
        match = re.match(r"(\w+)\.(\w+)\s*=\s*(.*?);?\s*$", code)
        if match and match.group(1) in objects:
            values[(match.group(1), match.group(2))] = normal(match.group(3))
    return objects, values


def discover(third_party):
    found = []
    for relative in SAMPLE_ROOTS:
        base = os.path.join(third_party, relative)
        if not os.path.isdir(base):
            print("OpenFrames sweep skipped, folder missing: %s" % relative)
            continue
        count = 0
        for root, _, files in os.walk(base):
            for name in sorted(files):
                if not name.endswith(".script"):
                    continue
                path = os.path.join(root, name)
                with open(path, encoding="utf-8", errors="replace") as script:
                    text = script.read()
                if CREATE.search(text):
                    found.append((path, text))
                    count += 1
        print("OpenFrames sweep of %s: %d scripts create OpenFrames types" % (relative, count))
    return sorted(found)


def run_save(tool, engine, script, test_root, label):
    output = os.path.join(test_root, label)
    os.makedirs(output)
    saved = os.path.join(output, "saved.script")
    process = subprocess.run([tool, engine, script, saved, output],
                             capture_output=True, text=True, timeout=300)
    return process.returncode, process.stdout + process.stderr, saved


def first_error(output, script, third_party):
    for line in output.splitlines():
        if "ERROR" in line:
            return line.replace(script, "").replace(third_party, "").strip()
    lines = [line for line in output.splitlines() if line.strip()]
    return lines[-1] if lines else "no output"


def names_our_types(output, objects):
    # True when an error line names an OpenFrames type or one of the objects
    # the script creates with one of the four types.
    for line in output.splitlines():
        if "ERROR" not in line:
            continue
        if "OpenFrames" in line:
            return True
        for name in objects:
            if re.search(r"\b%s\b" % re.escape(name), line):
                return True
    return False


def load_all(tool, engine, third_party, test_root):
    loaded = 0
    other = []
    hard = []
    unsaved = []
    samples = discover(third_party)
    for index, (path, text) in enumerate(samples):
        code, output, _ = run_save(tool, engine, path, test_root, "load-%03d" % index)
        name = os.path.relpath(path, third_party)
        reason = first_error(output, path, third_party)
        objects, _ = objects_and_values(text)
        if code == 0:
            loaded += 1
            continue
        if code == 3:
            # The script loaded, but GMAT's writer refused to save it. A refusal
            # about one of our four types is a gap in our code; any other
            # refusal is listed by name.
            if names_our_types(output, objects):
                hard.append((name, "save refused: " + reason))
            else:
                unsaved.append((name, reason))
            continue
        refused = NOT_PERMITTED.search(reason)
        # A refused field on one of our four types is a gap in our field lists.
        if (refused and refused.group(1) in objects) or HARD_FAILURE.search(reason):
            hard.append((name, reason))
        else:
            other.append((name, reason))
    print("OpenFrames samples found: %d, loaded: %d, loaded but not saved: %d"
          % (len(samples), loaded, len(unsaved)))
    for name, reason in other:
        print("OpenFrames sample not loaded, other reason: %s: %s" % (name, reason))
    for name, reason in unsaved:
        print("OpenFrames sample loaded but not saved, other reason: %s: %s" % (name, reason))
    if hard:
        raise RuntimeError("OpenFrames samples failed to load or save: " + repr(hard))
    return samples


def check_written(path, set_objects, set_values, written_path, what):
    with open(written_path, encoding="utf-8", errors="replace") as script:
        written = script.read()
    saved_objects, saved_values = objects_and_values(written)
    if set_objects != saved_objects:
        raise RuntimeError("%s objects differ for %s: %r vs %r"
                           % (what, path, set_objects, saved_objects))
    mismatches = []
    for key, value in sorted(set_values.items()):
        if saved_values.get(key) != value:
            mismatches.append((key, value, saved_values.get(key)))
    if mismatches:
        raise RuntimeError("%s values differ for %s: %r" % (what, path, mismatches))
    return len(set_values)


def compare_saved(tool, engine, third_party, test_root, path, label):
    with open(path, encoding="utf-8", errors="replace") as script:
        original = script.read()
    set_objects, set_values = objects_and_values(original)
    if not set_values:
        raise RuntimeError("no OpenFrames settings found in " + path)
    code, output, saved = run_save(tool, engine, path, test_root, label)
    if code != 0:
        raise RuntimeError("could not load and save %s for comparison: exit %d: %s"
                           % (path, code, output))
    count = check_written(path, set_objects, set_values, saved, "saved")
    # The saved script must load again, and its own save must keep the values.
    code, output, reloaded = run_save(tool, engine, saved, test_root, label + "-reload")
    if code != 0:
        raise RuntimeError("saved script for %s does not load again: exit %d: %s"
                           % (path, code, output))
    check_written(path, set_objects, set_values, reloaded, "reloaded")
    print("OpenFrames save check: %s, %d settings match, reload matches"
          % (os.path.basename(path), count))


def expect_saved(tool, engine, test_root, label, text, checks):
    # checks: (object, setting, expected value) read from the saved script.
    path = os.path.join(test_root, label + ".script")
    with open(path, "w", encoding="utf-8") as script:
        script.write(text)
    code, output, saved = run_save(tool, engine, path, test_root, label + "-out")
    if code != 0:
        raise RuntimeError("%s did not load and save: exit %d: %s" % (label, code, output))
    with open(saved, encoding="utf-8", errors="replace") as script:
        _, values = objects_and_values(script.read())
    for obj, setting, expected in checks:
        got = values.get((obj, setting))
        if got != normal(expected):
            raise RuntimeError("%s: %s.%s saved as %r, expected %r"
                               % (label, obj, setting, got, normal(expected)))
    print("OpenFrames saved-value check: %s, %d values" % (label, len(checks)))


def expect_load_failure(tool, engine, test_root, label, text, needle):
    path = os.path.join(test_root, label + ".script")
    with open(path, "w", encoding="utf-8") as script:
        script.write(text)
    code, output, _ = run_save(tool, engine, path, test_root, label + "-out")
    if code == 0 or needle not in output:
        raise RuntimeError("%s was not refused with %r: exit %d, %r" % (label, needle, code, output))


def run_case(start, wait_ready, send, frame, finish, script):
    sock, process, output = start(script, "openframes-run-" + os.path.basename(script))
    wait_ready(sock)
    send(sock, "run")
    points = []
    end = None
    load_error = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during OpenFrames run " + script)
        if message[0] == 3:
            load_error = message[1]
        elif message[0] == 8 and message[1].get("kind") == "orbit-view":
            points.extend(message[1].get("points", []))
        elif message[0] == 6:
            end = message[1]
    if load_error is not None or end.get("status") != "completed":
        raise RuntimeError("OpenFrames run failed: %r %r" % (load_error, end))
    with open(script, encoding="utf-8", errors="replace") as text:
        types = set(objects_and_values(text.read())[0].values())
    if "OpenFramesInterface" in types and not points:
        raise RuntimeError("OpenFramesInterface sent no plot points: " + script)
    finish(sock, process)
    return len(points)


def check_case(start, wait_ready, send, frame, finish, script):
    sock, process, _ = start(script, "openframes-check-" + os.path.basename(script))
    wait_ready(sock)
    send(sock, "check")
    result = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during OpenFrames check " + script)
        if message[0] == 10:
            result = message[1]
        elif message[0] == 6:
            end = message[1]
    if end.get("status") != "completed" or result is None:
        raise RuntimeError("OpenFrames check ended badly: %r" % (end,))
    finish(sock, process)
    return result


def openframes_cases(host, engine, fixtures, test_root, start, wait_ready, send, frame, finish):
    project = os.path.dirname(os.path.dirname(fixtures))
    third_party = os.path.join(project, "third_party")
    tool = os.path.join(os.path.dirname(host), "openframes-save")
    hohmann = os.path.join(third_party, "gmat", "application", "samples", "Ex_HohmannTransfer.script")
    electric = os.path.join(third_party, "gmat", "application", "samples", "Ex_ElectricPropulsion.script")
    electric_mac = os.path.join(third_party, "gmat-mac", "samples", "Ex_ElectricPropulsion.script")
    field_of_view = os.path.join(third_party, "gmat-mac", "samples", "NeedOpenFramesInterface",
                                 "Ex_OFI_FieldOfView.script")

    load_all(tool, engine, third_party, test_root)

    compare_saved(tool, engine, third_party, test_root, hohmann, "save-hohmann")
    compare_saved(tool, engine, third_party, test_root, electric, "save-electric")

    sensor_mask = os.path.join(test_root, "sensor-mask.script")
    with open(sensor_mask, "w", encoding="utf-8") as script:
        script.write("Create Spacecraft Sat;\n"
                     "Create OpenFramesSensorMask SatFOV;\n"
                     "SatFOV.Source = Sat;\n"
                     "SatFOV.Hardware = Ant;\n"
                     "SatFOV.Label = 'ConeFOV';\n"
                     "SatFOV.LengthType = Manual;\n"
                     "SatFOV.Length = 5000;\n")
    compare_saved(tool, engine, third_party, test_root, sensor_mask, "save-sensor-mask")

    expect_load_failure(tool, engine, test_root, "unknown-view-field",
                        "Create OpenFramesView V;\nV.NoSuchField = 1;\n", "NoSuchField")
    expect_load_failure(tool, engine, test_root, "wrong-kind-view",
                        "Create OpenFramesView V;\nV.FOVy = On;\n", "FOVy")
    expect_load_failure(tool, engine, test_root, "unknown-interface-field",
                        "Create OpenFramesInterface O;\nO.NoSuchField = 1;\n", "NoSuchField")
    expect_load_failure(tool, engine, test_root, "orbitview-only-field",
                        "Create OpenFramesInterface O;\nO.ViewPointReference = Earth;\n",
                        "ViewPointReference")
    expect_load_failure(tool, engine, test_root, "wrong-kind-interface",
                        "Create OpenFramesInterface O;\nO.Maximized = 5;\n", "Maximized")
    expect_load_failure(tool, engine, test_root, "bad-solver-iterations",
                        "Create OpenFramesInterface O;\nO.SolverIterations = Bogus;\n",
                        "SolverIterations")
    expect_load_failure(tool, engine, test_root, "unknown-vector-field",
                        "Create OpenFramesVector VecA;\nVecA.NoSuchField = 1;\n", "NoSuchField")
    expect_load_failure(tool, engine, test_root, "wrong-kind-vector",
                        "Create OpenFramesVector VecA;\nVecA.VectorColor = On;\n", "VectorColor")
    expect_load_failure(tool, engine, test_root, "unknown-sensor-mask-field",
                        "Create OpenFramesSensorMask SatFOV;\nSatFOV.NoSuchField = 1;\n",
                        "NoSuchField")
    expect_load_failure(tool, engine, test_root, "wrong-kind-sensor-mask",
                        "Create OpenFramesSensorMask SatFOV;\nSatFOV.Length = On;\n", "Length")

    # A whole list replaces the old one, longer or shorter.
    expect_load_failure(tool, engine, test_root, "element-syntax-rejected",
                        "Create OpenFramesView V;\nV.DefaultEye[0] = 5;\n", "DefaultEye")
    expect_saved(tool, engine, test_root, "shorter-list-after-longer",
                 "Create OpenFramesView V;\nV.DefaultEye = [ 0 0 30000 ];\n"
                 "V.DefaultEye = [ 5 ];\n",
                 [("V", "DefaultEye", "[ 5 ]")])
    expect_saved(tool, engine, test_root, "list-after-list",
                 "Create OpenFramesView V;\nV.DefaultCenter = [ 1 2 3 ];\n"
                 "V.DefaultCenter = [ 4 5 6 ];\n",
                 [("V", "DefaultCenter", "[ 4 5 6 ]")])
    expect_saved(tool, engine, test_root, "vector-list-after-list",
                 "Create OpenFramesVector VecB;\nVecB.VectorColor = [ 1 2 3 ];\n"
                 "VecB.VectorColor = [ 7 8 ];\n",
                 [("VecB", "VectorColor", "[ 7 8 ]")])
    expect_saved(tool, engine, test_root, "string-list-append",
                 "Create OpenFramesInterface O;\nO.View = {A, B, C};\nO.View = {D};\n",
                 [("O", "View", "{A, B, C, D}")])
    expect_saved(tool, engine, test_root, "subscriber-settings",
                 "Create OpenFramesInterface O;\nO.Size = [ 300 200 ];\n"
                 "O.UpperLeft = [ 0.1 0.2 ];\nO.RelativeZOrder = 5;\n"
                 "O.Maximized = true;\nO.SolverIterations = Current;\n",
                 [("O", "Size", "[ 300 200 ]"), ("O", "UpperLeft", "[ 0.1 0.2 ]"),
                  ("O", "RelativeZOrder", "5"), ("O", "Maximized", "true"),
                  ("O", "SolverIterations", "Current")])

    vector_text = os.path.join(test_root, "vector.script")
    with open(vector_text, "w", encoding="utf-8") as script:
        script.write("Create Spacecraft Sat;\n"
                     "Create OpenFramesVector VecA;\n"
                     "VecA.VectorColor = [ 1 0.5 0 ];\n"
                     "VecA.SourceObject = Sat;\n"
                     "VecA.VectorType = Velocity;\n"
                     "VecA.DestinationObject = Earth;\n"
                     "VecA.VectorLabel = 'vel';\n"
                     "VecA.VectorLengthType = Manual;\n")
    compare_saved(tool, engine, third_party, test_root, vector_text, "save-vector")
    compare_saved(tool, engine, third_party, test_root, electric_mac, "save-electric-mac")

    plot_points = run_case(start, wait_ready, send, frame, finish, hohmann)
    print("OpenFrames run: Ex_HohmannTransfer sent %d plot points" % plot_points)
    run_case(start, wait_ready, send, frame, finish, electric_mac)
    print("OpenFrames run: gmat-mac Ex_ElectricPropulsion (OpenFramesVector) completed")
    run_case(start, wait_ready, send, frame, finish, field_of_view)
    print("OpenFrames run: gmat-mac Ex_OFI_FieldOfView (OpenFramesSensorMask) completed")

    result = check_case(start, wait_ready, send, frame, finish, hohmann)
    print("OpenFrames check of Ex_HohmannTransfer: " + repr(result)[:4000])
    print("OpenFrames tests passed")
