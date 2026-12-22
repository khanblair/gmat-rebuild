import getpass
import hashlib
import os
from pathlib import Path
import platform
import re
import socket


NUMBER = re.compile(r"[+-]?(?:(?:\d+(?:\.\d*)?|\.\d+)(?:[eEdD][+-]?\d+)?|nan|inf|infinity)", re.I)
TIMESTAMP = re.compile(r"\b\d{4}[-/]\d{2}[-/]\d{2}[ T]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?\b")
PATH = re.compile(r"(?:/(?:Users|home|private|tmp|var|opt|Applications|Library|Volumes|System)/|[A-Za-z]:[\\/])[^\n\r'\";,\]\[)]*", re.I)
# GMAT report headers and saved scripts use the C library date form, with or without a comma.
CTIME = re.compile(r"\b(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun) (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) [ \d]\d"
                   r"(?:, \d{4} \d{2}:\d{2}:\d{2}| \d{2}:\d{2}:\d{2} \d{4})\b")
RUNTIME = re.compile(r"(Total Run Time:\s*)[\d.]+\s+seconds")
SOLVER_MESSAGES = {
    "differential_corrector": ["*** The Targeter converged!", "*** Targeting did not converge in ", "!!! WARNING: Targeter did NOT converge!"],
    "optimizer": ["*** The Optimizer Converged!", "*** Optimization did not converge in ", "!!! WARNING: Optimizer did NOT converge in "],
    "estimator": ["Estimation converged!", "Estimation did not converge!"],
}


def identities():
    host = socket.gethostname().split(".")[0]
    return {str(Path.home()), getpass.getuser(), host, socket.gethostname(), platform.node()}


def normalize(text):
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    text = PATH.sub("<path>", text)
    short_host = socket.gethostname().split(".")[0]
    if short_host and len(short_host) < 4:
        text = re.sub(r"(\b(?:host|hostname)\s*[:=]\s*)" + re.escape(short_host) + r"\b",
                      r"\1<private>", text, flags=re.I)
    for value in sorted(identities(), key=len, reverse=True):
        if len(value) >= 4:
            text = re.sub(r"(?<![\w])" + re.escape(value) + r"(?![\w])", "<private>", text, flags=re.I)
    text = CTIME.sub("<timestamp>", TIMESTAMP.sub("<timestamp>", text))
    return RUNTIME.sub(r"\1<duration> seconds", text)


def check_private(text):
    if PATH.search(text):
        raise ValueError("record contains a private path")
    short_host = socket.gethostname().split(".")[0]
    if short_host and len(short_host) < 4 and re.search(
            r"\b(?:host|hostname)\s*[:=]\s*" + re.escape(short_host) + r"\b", text, re.I):
        raise ValueError("record contains a host name")
    for value in identities():
        if len(value) >= 4 and re.search(r"(?<![\w])" + re.escape(value) + r"(?![\w])", text, re.I):
            raise ValueError("record contains a user or host name")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def numeric_tokens(line):
    tokens = [item for item in re.split(r"[\s,]+", line.strip()) if item]
    return tokens if tokens and all(NUMBER.fullmatch(item) for item in tokens) else None


def under(path, root):
    try:
        path.resolve().relative_to(root.resolve())
        return True
    except ValueError:
        return False


def engine_version(engine):
    for name in ("README.txt", "README.md"):
        path = engine / name
        if path.is_file():
            match = re.search(r"Version\s+(R\d{4}[a-z])", path.read_text(errors="replace"), re.I)
            if match:
                return match.group(1)
    for path in engine.rglob("Info.plist"):
        match = re.search(r"CFBundleShortVersionString</key>\s*<string>([^<]+)", path.read_text(errors="replace"))
        if match:
            return match.group(1)
    return "unknown"
