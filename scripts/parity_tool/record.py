import json
from pathlib import Path
import re

from .common import SOLVER_MESSAGES, check_private, digest, normalize, numeric_tokens


def first_error(log):
    for line in log.splitlines():
        if ("Interpreter Exception" in line or "Errors were found in the script named" in line
                or re.match(r"^\s*(?:\*+\s*)?(?:ERROR|Mission run failed)\b", line, re.I)):
            return normalize(line.strip())
    return None


def solver_counts(log):
    counts = {name: {"converged": 0, "not_converged": 0} for name in SOLVER_MESSAGES}
    primary = {"differential_corrector": False, "optimizer": False}
    for line in log.splitlines():
        line = line.strip()
        for name, messages in SOLVER_MESSAGES.items():
            if line == messages[0] or (name == "estimator" and line == messages[0]):
                counts[name]["converged"] += 1
            elif line.startswith(messages[1]):
                counts[name]["not_converged"] += 1
                if name in primary:
                    primary[name] = True
            elif len(messages) > 2 and line.startswith(messages[2]):
                if not primary[name]:
                    counts[name]["not_converged"] += 1
                primary[name] = False
    return counts


def final_state(path):
    if not path.is_file():
        return []
    lines = [line.strip() for line in path.read_text(errors="replace").splitlines() if line.strip()]
    states = {}
    for header, row in zip(lines[::2], lines[1::2]):
        names = re.split(r"[\s,]+", header)
        values = re.split(r"[\s,]+", row)
        if len(names) != len(values) or not numeric_tokens(row):
            continue
        for name, value in zip(names, values):
            if "." not in name:
                continue
            spacecraft = name.split(".", 1)[0]
            states.setdefault(spacecraft, {})[name] = value
    return [{"spacecraft": name, "values": states[name]} for name in sorted(states)]


def output_record(path, base):
    raw = path.read_bytes()
    item = {"name": path.relative_to(base).as_posix(), "size": len(raw)}
    if b"\0" in raw[:8192]:
        item["sha256"] = digest(raw)
        return item
    text = raw.decode("utf-8", errors="replace")
    item["sha256"] = digest(normalize(text).encode("utf-8"))
    for line in reversed(text.splitlines()):
        row = numeric_tokens(line)
        if row:
            item["last_row"] = row
            break
    return item


def one_sample(out, relative, meta):
    base = out / relative
    log = (base / "console.log").read_text(errors="replace")
    files = [output_record(path, out) for path in sorted(base.rglob("*"))
             if path.is_file() and path.name not in {"console.log", "injection.log"}]
    sample = {"path": relative, "status": meta["status"], "first_error": first_error(log),
              "solver_runs": solver_counts(log),
              "final_state": final_state(base / "output" / "ParityState.txt") if meta["final_state_available"] else [],
              "outputs": files}
    if meta.get("openframes_stripped"):
        sample["openframes_stripped"] = meta["openframes_stripped"]
    if meta.get("openframes_function_files"):
        sample["openframes_function_files"] = meta["openframes_function_files"]
    return sample


def record(out, target):
    metadata = json.loads((out / ".parity-meta.json").read_text())
    samples = [one_sample(out, relative, data) for relative, data in sorted(metadata["results"].items())]
    totals = {}
    for sample in samples:
        status = sample["status"]
        totals[status] = totals.get(status, 0) + 1
    result = {"format": 1, "engine_version": metadata["engine_version"],
              "architecture": metadata["architecture"], "solver_messages": SOLVER_MESSAGES,
              "totals": dict(sorted(totals.items())), "samples": samples}
    output = json.dumps(result, indent=2, sort_keys=True) + "\n"
    check_private(output)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(output, encoding="utf-8")
