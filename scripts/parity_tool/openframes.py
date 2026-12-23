"""Removes OpenFrames display objects from a copy of a mission.

The console build has no OpenFramesInterface plugin, so a mission that creates
these objects fails to load. They draw plots and change no number, so a run
for parity can leave them out.
"""
import re

CREATE = re.compile(r"^\s*Create\s+OpenFrames(?:Interface|View|Vector|SensorMask)\b([^;%]*)", re.I)
FIELD = re.compile(r"^\s*(?:GMAT\s+)?([A-Za-z_]\w*)\.\w")
DISPLAY = re.compile(r"^(\s*)(Toggle|PenUp|PenDown|ClearPlot|MarkPoint|Global)\b(.*)$", re.I)
CONTINUED = re.compile(r"\.\.\.\s*$")
KEYWORDS = {"on", "off"}
TOKEN = re.compile(r"'[^']*'|\S+")


def object_names(text):
    names = set()
    for line in text.splitlines():
        match = CREATE.match(line)
        if match:
            names.update(re.findall(r"[A-Za-z_]\w*", match.group(1)))
    return names


def _display_line(content, names):
    """Return the line without the OpenFrames names, None to drop it, or the line itself."""
    match = DISPLAY.match(content)
    if not match:
        return content
    indent, command, rest = match.groups()
    body, percent, comment = rest.partition("%")
    body = body.rstrip()
    semicolon = body.endswith(";")
    tokens = TOKEN.findall(body[:-1] if semicolon else body)
    if not any(token in names for token in tokens):
        return content
    left = [token for token in tokens if token not in names]
    # A quoted label or On/Off does not name a plot, so the command goes when no plot name is left.
    if not any(not token.startswith("'") and token.lower() not in KEYWORDS for token in left):
        return None
    result = indent + command + " " + " ".join(left) + (";" if semicolon else "")
    return result + (" " + percent + comment if percent else "")


def _statements(lines):
    """Group lines into statements. A line ending in "..." continues on the next line."""
    group = []
    for line in lines:
        group.append(line)
        code = line.rstrip("\r\n").split("%")[0].rstrip()
        if not CONTINUED.search(code):
            yield group
            group = []
    if group:
        yield group


def _keep_line(line, names):
    content = line.rstrip("\r\n")
    ending = line[len(content):]
    if CREATE.match(content):
        return []
    match = FIELD.match(content)
    if match and match.group(1) in names:
        return []
    display = _display_line(content, names)
    return [] if display is None else [display + ending]


def _keep_statement(group, names):
    if len(group) == 1:
        return _keep_line(group[0], names)
    # A display statement split with "..." is joined, cleaned and written on one line.
    joined = " ".join(CONTINUED.sub("", line.rstrip("\r\n")).strip() for line in group)
    display = _display_line(joined, names)
    if display == joined:
        return group
    if display is None:
        return []
    last = group[-1].rstrip("\r\n")
    return [display + group[-1][len(last):]]


def strip_openframes(text):
    """Return the mission text without OpenFrames objects, and the sorted names of the objects removed.

    Text with no OpenFrames object comes back unchanged. Other lines keep their bytes.
    """
    names = object_names(text)
    if not names:
        return text, []
    return strip_names(text, names), sorted(names)


def strip_names(text, names):
    """Return the text without the given object names in creates, fields and display commands.

    Used for the mission and for the function files the engine loads with it.
    """
    kept = []
    for group in _statements(text.splitlines(keepends=True)):
        kept.extend(_keep_statement(group, names))
    return "".join(kept)
