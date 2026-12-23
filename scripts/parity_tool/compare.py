from decimal import Decimal, InvalidOperation
import json

from .common import NUMBER
from .tolerance import Tolerances

# A change in these fields is a difference even for a sample that is not repeatable.
HARD_FIELDS = {"status", "solver_runs", "first_error"}


def index_samples(record):
    result = {}
    for sample in record["samples"]:
        path = sample["path"]
        if path in result:
            raise ValueError(f"duplicate sample path: {path}")
        result[path] = sample
    return result


def measurements(sample):
    result = {}
    for state in sample.get("final_state", []):
        for name, value in state["values"].items():
            result[("state", state["spacecraft"], name)] = value
    for output in sample.get("outputs", []):
        for index, value in enumerate(output.get("last_row", [])):
            result[("output", output["name"], index)] = value
    return result


def numeric_difference(first, second):
    left, right = measurements(first), measurements(second)
    absolute = relative = Decimal(0)
    missing = False
    for key in set(left) | set(right):
        if key not in left or key not in right:
            missing = True
            continue
        a, b = left[key], right[key]
        if not NUMBER.fullmatch(str(a)) or not NUMBER.fullmatch(str(b)):
            if a != b:
                missing = True
            continue
        try:
            a, b = Decimal(str(a).replace("D", "E").replace("d", "e")), Decimal(str(b).replace("D", "E").replace("d", "e"))
            if not a.is_finite() or not b.is_finite():
                if a != b:
                    missing = True
                continue
            delta = abs(a - b)
            absolute = max(absolute, delta)
            relative = max(relative, delta / max(abs(a), abs(b), Decimal("1e-300")))
        except (InvalidOperation, OverflowError):
            missing = True
    return absolute, relative, missing


def comparable_outputs(sample):
    result = {}
    for output in sample.get("outputs", []):
        name = output["name"]
        if name in result:
            raise ValueError(f"duplicate output name: {name}")
        result[name] = output["sha256"]
    # Python writes bytecode caches beside a sample's own modules. GMAT does not produce them.
    return {name: digest for name, digest in result.items() if "__pycache__" not in name.split("/")}


def comparable_states(sample):
    result = {}
    for state in sample.get("final_state", []):
        name = state["spacecraft"]
        if name in result:
            raise ValueError(f"duplicate spacecraft: {name}")
        result[name] = state["values"]
    return result


def last_rows(sample):
    return {output["name"]: output["last_row"] for output in sample.get("outputs", []) if "last_row" in output}


def states_match(a, b, tolerances):
    left, right = comparable_states(a), comparable_states(b)
    if left.keys() != right.keys():
        return False
    for name in left:
        if left[name].keys() != right[name].keys():
            return False
        for key, value in left[name].items():
            if not tolerances.close(tolerances.state_kind(key), value, right[name][key]):
                return False
    return True


def unnumbered_checksums(sample):
    # Files with no numeric last row are compared by checksum. GmatLog.txt is covered by status, first error and solver counts.
    return {name: digest for name, digest in comparable_outputs(sample).items()
            if name not in last_rows(sample) and name.split("/")[-1] != "GmatLog.txt"}


def outputs_match(a, b, tolerances):
    # Numeric files are judged by their numbers alone: a checksum change with equal numbers is not a difference.
    if comparable_outputs(a).keys() != comparable_outputs(b).keys():
        return False
    if unnumbered_checksums(a) != unnumbered_checksums(b):
        return False
    left, right = last_rows(a), last_rows(b)
    if left.keys() != right.keys():
        return False
    for name, row in left.items():
        if len(row) != len(right[name]):
            return False
        for index, value in enumerate(row):
            if not tolerances.close(tolerances.output_kind(name, index), value, right[name][index]):
                return False
    return True


def changed_fields(a, b, tolerances):
    if tolerances is None:
        changes = [field for field in ("status", "solver_runs") if a.get(field) != b.get(field)]
        if comparable_states(a) != comparable_states(b):
            changes.append("final_state")
        if comparable_outputs(a) != comparable_outputs(b):
            changes.append("outputs")
        return changes
    changes = [field for field in ("status", "solver_runs", "first_error") if a.get(field) != b.get(field)]
    if not states_match(a, b, tolerances):
        changes.append("final_state")
    if not outputs_match(a, b, tolerances):
        changes.append("outputs")
    return changes


def exact_numbers(a, b):
    return comparable_states(a) == comparable_states(b) and last_rows(a) == last_rows(b)


def stripped_count(samples):
    return sum(1 for sample in samples.values() if sample.get("openframes_stripped"))


def report_difference(path, a, b, changes):
    absolute, relative, missing = numeric_difference(a, b)
    detail = f"max_abs={absolute}; max_rel={relative}"
    if missing:
        detail += "; unmatched/nonfinite values"
    print(f"{path}: {', '.join(changes)}; {detail}")


def compare(first, second, tolerance_file=None):
    tolerances = Tolerances(tolerance_file) if tolerance_file else None
    left = index_samples(json.loads(first.read_text()))
    right = index_samples(json.loads(second.read_text()))
    if tolerances is not None:
        tolerances.check_samples(set(left) | set(right))
    paths = sorted(set(left) | set(right))
    count = passed = 0
    not_judged = []
    for path in paths:
        if path not in left or path not in right:
            print(f"{path}: missing sample")
            count += 1
            continue
        a, b = left[path], right[path]
        view = tolerances.for_sample(path) if tolerances is not None else None
        changes = changed_fields(a, b, view)
        if not changes:
            if tolerances is not None and not exact_numbers(a, b):
                passed += 1
            continue
        if tolerances is not None and tolerances.is_not_repeatable(path) and not (set(changes) & HARD_FIELDS):
            not_judged.append((path, changes))
            continue
        report_difference(path, a, b, changes)
        count += 1
    if not_judged:
        print("not repeatable, numbers not judged:")
        for path, changes in not_judged:
            print(f"  {path}: {', '.join(changes)}")
    if count:
        print(f"Total: {count} samples differ out of {len(paths)}")
    else:
        print(f"No differences found in {len(left)} samples")
    if tolerances is not None:
        print(f"Passed only by tolerance: {passed} samples")
        print(f"Not repeatable, numbers not judged: {len(not_judged)} samples")
    print(f"Samples run with OpenFrames objects stripped: first {stripped_count(left)}, "
          f"second {stripped_count(right)}")
    return 1 if count else 0
