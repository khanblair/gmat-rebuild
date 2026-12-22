from decimal import Decimal, InvalidOperation
import json

from .common import NUMBER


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
    return result


def comparable_states(sample):
    result = {}
    for state in sample.get("final_state", []):
        name = state["spacecraft"]
        if name in result:
            raise ValueError(f"duplicate spacecraft: {name}")
        result[name] = state["values"]
    return result


def compare(first, second):
    left = index_samples(json.loads(first.read_text()))
    right = index_samples(json.loads(second.read_text()))
    count = 0
    for path in sorted(set(left) | set(right)):
        if path not in left or path not in right:
            print(f"{path}: missing sample")
            count += 1
            continue
        a, b = left[path], right[path]
        changes = [field for field in ("status", "solver_runs") if a.get(field) != b.get(field)]
        if comparable_states(a) != comparable_states(b):
            changes.append("final_state")
        if comparable_outputs(a) != comparable_outputs(b):
            changes.append("outputs")
        if not changes:
            continue
        absolute, relative, missing = numeric_difference(a, b)
        detail = f"max_abs={absolute}; max_rel={relative}"
        if missing:
            detail += "; unmatched/nonfinite values"
        print(f"{path}: {', '.join(changes)}; {detail}")
        count += 1
    if count:
        print(f"Total: {count} samples differ out of {len(set(left) | set(right))}")
        return 1
    print(f"No differences found in {len(left)} samples")
    return 0
