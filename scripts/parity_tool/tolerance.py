from decimal import Decimal, InvalidOperation
import copy
import json
import math
from pathlib import Path

from .common import NUMBER

TYPE_NAMES = ("epoch", "position", "velocity", "mass", "angle", "dimensionless", "other")
TOP_KEYS = {"format", "rule", "measured_on", "parity_state", "types", "samples", "not_repeatable", "findings"}
SAMPLE_CAP = Decimal("1e-3")
TYPE_KEYS = {"fields", "parity_columns", "other_outputs", "abs_tol", "rel_tol", "measured", "reason"}


def _number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value) and value >= 0


def _string_list(value, label):
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise ValueError(f"{label} must be a list of strings")
    return value


def _check_type(name, spec, period):
    if not isinstance(spec, dict) or not set(spec) <= TYPE_KEYS:
        raise ValueError(f"type {name}: must be an object with known keys only")
    for key in ("abs_tol", "rel_tol"):
        if not _number(spec.get(key)):
            raise ValueError(f"type {name}: {key} must be a finite number, 0 or more")
    if not isinstance(spec.get("reason"), str) or not spec["reason"].strip():
        raise ValueError(f"type {name}: reason must be a non-empty string")
    columns = spec.get("parity_columns", [])
    if not isinstance(columns, list) or not all(
            isinstance(item, int) and not isinstance(item, bool) and 0 <= item < period for item in columns):
        raise ValueError(f"type {name}: parity_columns must be whole numbers from 0 to {period - 1}")
    if not isinstance(spec.get("other_outputs", False), bool):
        raise ValueError(f"type {name}: other_outputs must be true or false")
    _string_list(spec.get("fields", []), f"type {name}: fields")


def _check_sample(path, entry):
    if not isinstance(entry, dict) or not set(entry) <= {"rel_tol", "measured_rel", "reason"}:
        raise ValueError(f"sample {path}: must be an object with rel_tol, measured_rel and reason")
    rel, measured = entry.get("rel_tol"), entry.get("measured_rel")
    if not isinstance(rel, dict) or not rel or not set(rel) <= set(TYPE_NAMES):
        raise ValueError(f"sample {path}: rel_tol must map one or more type names to a number")
    if not isinstance(measured, dict) or set(measured) != set(rel):
        raise ValueError(f"sample {path}: measured_rel must give a value for each type in rel_tol")
    for name, value in rel.items():
        if not _number(value) or value <= 0 or Decimal(str(value)) > SAMPLE_CAP:
            raise ValueError(f"sample {path}: rel_tol for {name} must be above 0 and at most 1e-3")
    for name, value in measured.items():
        if not _number(value):
            raise ValueError(f"sample {path}: measured_rel for {name} must be a finite number, 0 or more")
    if not isinstance(entry.get("reason"), str) or not entry["reason"].strip():
        raise ValueError(f"sample {path}: reason must be a non-empty string")


def _validate(data):
    if not isinstance(data, dict) or not set(data) <= TOP_KEYS:
        raise ValueError("tolerance file must be an object with known keys only")
    state = data.get("parity_state")
    if not isinstance(state, dict) or not isinstance(state.get("file"), str) or not state["file"]:
        raise ValueError("tolerance file: parity_state.file must be a file name")
    period = state.get("period")
    if not isinstance(period, int) or isinstance(period, bool) or period < 1:
        raise ValueError("tolerance file: parity_state.period must be a whole number of 1 or more")
    types = data.get("types")
    if not isinstance(types, dict) or set(types) != set(TYPE_NAMES):
        raise ValueError("tolerance file: types must list exactly: " + ", ".join(TYPE_NAMES))
    for name in TYPE_NAMES:
        _check_type(name, types[name], period)
    samples = data.get("samples", {})
    if not isinstance(samples, dict):
        raise ValueError("tolerance file: samples must map sample names to entries")
    for path, entry in samples.items():
        _check_sample(path, entry)
    for key in ("not_repeatable", "findings"):
        table = data.get(key, {})
        if not isinstance(table, dict) or not all(isinstance(v, str) and v for v in table.values()):
            raise ValueError(f"tolerance file: {key} must map sample names to reasons")
    return state["file"], period, types


class Tolerances:
    def __init__(self, path):
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        self.file, self.period, types = _validate(data)
        self.samples = data.get("samples", {})
        self.unrepeatable = data.get("not_repeatable", {})
        self.limits, self.fields, self.columns, self.other = {}, {}, {}, None
        for name in TYPE_NAMES:
            spec = types[name]
            self.limits[name] = (Decimal(str(spec["abs_tol"])), Decimal(str(spec["rel_tol"])))
            for field in spec.get("fields", []):
                self._claim(self.fields, field, name)
            for column in spec.get("parity_columns", []):
                self._claim(self.columns, column, name)
            if spec.get("other_outputs"):
                if self.other is not None:
                    raise ValueError("tolerance file: only one type may set other_outputs")
                self.other = name

    def check_samples(self, paths):
        unknown = sorted(set(self.samples) - set(paths))
        if unknown:
            raise ValueError("tolerance file names samples not in the records: " + ", ".join(unknown))

    def is_not_repeatable(self, path):
        return path in self.unrepeatable

    def for_sample(self, path):
        # A sample entry widens the listed types of that sample only; other types keep their default.
        view = copy.copy(self)
        widen = {name: Decimal(str(value)) for name, value in self.samples.get(path, {}).get("rel_tol", {}).items()}
        view.limits = {name: (absolute, max(relative, widen.get(name, relative)))
                       for name, (absolute, relative) in self.limits.items()}
        return view

    @staticmethod
    def _claim(table, key, name):
        if key in table:
            raise ValueError(f"tolerance file: {key} is listed for both {table[key]} and {name}")
        table[key] = name

    def state_kind(self, key):
        return self.fields.get(key.split(".", 1)[1] if "." in key else key)

    def output_kind(self, name, index):
        if name.split("/")[-1] == self.file:
            return self.columns.get(index % self.period)
        return self.other

    def close(self, kind, first, second):
        if first == second:
            return True
        if kind is None or not NUMBER.fullmatch(first) or not NUMBER.fullmatch(second):
            return False
        try:
            left = Decimal(first.replace("D", "E").replace("d", "e"))
            right = Decimal(second.replace("D", "E").replace("d", "e"))
        except InvalidOperation:
            return False
        if not (left.is_finite() and right.is_finite()):
            return False
        absolute, relative = self.limits[kind]
        return abs(left - right) <= max(absolute, relative * max(abs(left), abs(right)))
