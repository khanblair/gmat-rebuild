import json
import os
import struct


def send_text(sock, text):
    data = text.encode("utf-8")
    sock.sendall(struct.pack("<I", len(data) + 1) + bytes([16]) + data)


def sequence_answer(sock, frame, text):
    """Sends one sequence request. Returns (parts, end); end is (end, load_error) or None after an error part."""
    send_text(sock, text)
    parts = []
    load_error = None
    while True:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during sequence request " + text)
        if message[0] == 13:
            parts.append(message[1])
            if message[1].get("kind") == "error":
                return parts, None
        elif message[0] == 3:
            load_error = message[1]
        elif message[0] == 6:
            return parts, (message[1], load_error)


def build_tree(parts):
    """Returns (roots, nodes, end). Each node is a dict with a children list."""
    nodes = []
    roots = []
    end = None
    for part in parts:
        kind = part.get("kind")
        if kind == "command":
            if part["index"] != len(nodes):
                raise RuntimeError("command index out of order: " + repr(part))
            node = dict(part)
            node["children"] = []
            nodes.append(node)
            if part["parent"] is None:
                roots.append(node)
            else:
                nodes[part["parent"]]["children"].append(node)
        elif kind == "sequence-end":
            end = part
        else:
            raise RuntimeError("unexpected sequence part: " + repr(part))
    return roots, nodes, end


def outline(nodes):
    """(depth, type, name) for each node, in mission-tree order."""
    return [(node["depth"], node["type"], node["name"]) for node in nodes]


# Names as the mission tree shows them: each type has its own count, in tree order.
NESTED_NAMES = [
    (0, "NoOp", "NoOp1"),
    (0, "BeginMissionSequence", "BeginMissionSequence1"),
    (0, "GMAT", "Equation1"),
    (0, "If", "If1"),
    (1, "GMAT", "Equation2"),
    (1, "While", "While1"),
    (2, "Target", "Target1"),
    (3, "Vary", "Vary1"),
    (3, "Maneuver", "Maneuver1"),
    (3, "Achieve", "Achieve1"),
    (3, "EndTarget", "End Target1"),
    (2, "GMAT", "Equation3"),
    (2, "EndWhile", "End While1"),
    (1, "Else", "Else1"),
    (1, "Propagate", "Propagate1"),
    (1, "EndIf", "End If1"),
]


def check_nested(parts, end):
    roots, nodes, sequence_end = build_tree(parts)
    if end is None or end.get("status") != "completed" or end.get("engine_status") != 1:
        raise RuntimeError("sequence ended badly: " + repr(end))
    if sequence_end is None or sequence_end["commands"] != len(nodes):
        raise RuntimeError("sequence-end count is wrong: " + repr((sequence_end, len(nodes))))
    if sequence_end["commands_truncated"] or sequence_end["depth_truncated"]:
        raise RuntimeError("small fixture reported truncation: " + repr(sequence_end))
    actual = outline(nodes)
    if actual != NESTED_NAMES:
        raise RuntimeError("mission tree differs: " + repr(actual))
    by_type = {}
    for node in nodes:
        by_type.setdefault(node["type"], node)
    if by_type["Target"]["script"].find("Target DC") != 0:
        raise RuntimeError("Target script text is wrong: " + repr(by_type["Target"]))
    if "EndTarget" in by_type["Target"]["script"]:
        raise RuntimeError("branch script text reached into its children")
    if by_type["If"]["children_truncated"] or not by_type["If"]["has_children"]:
        raise RuntimeError("If node has the wrong child flags: " + repr(by_type["If"]))


def check_optimize(parts, end):
    roots, nodes, sequence_end = build_tree(parts)
    if end is None or end.get("status") != "completed":
        raise RuntimeError("optimize sequence ended badly: " + repr(end))
    actual = outline(nodes)
    expected = [
        (0, "NoOp", "NoOp1"),
        (0, "BeginMissionSequence", "BeginMissionSequence1"),
        (0, "Optimize", "Optimize1"),
        (1, "Vary", "Vary X1"),
        (1, "Vary", "Vary X2"),
        (1, "GMAT", "Compute Cost (J)"),
        (1, "Minimize", "Minimize Cost J"),
        (1, "EndOptimize", "End Optimize1"),
    ]
    if actual != expected:
        raise RuntimeError("optimize tree differs: " + repr(actual))
    if sequence_end is None or sequence_end["commands"] != len(nodes):
        raise RuntimeError("optimize sequence-end count is wrong")


def check_utf8_cut(parts, end):
    roots, nodes, sequence_end = build_tree(parts)
    if end is None or end.get("status") != "completed":
        raise RuntimeError("long text sequence ended badly: " + repr(end))
    assign = [node for node in nodes if node["type"] == "GMAT"]
    if len(assign) != 1:
        raise RuntimeError("expected one assignment: " + repr(outline(nodes)))
    node = assign[0]
    if not node["script_truncated"]:
        raise RuntimeError("long script was not flagged as truncated")
    size = len(node["script"].encode("utf-8"))
    if size > 65536:
        raise RuntimeError("script text is over the cap: %d bytes" % size)
    if "\ufffd" in node["script"]:
        raise RuntimeError("a character was split at the cut")
    if not node["script"].startswith("s = '" + "a" * 4):
        raise RuntimeError("script text lost its start: " + repr(node["script"][:20]))


def sequence_cases(start, wait_ready, send, frame, finish, test_root):
    # Nested branches: Target inside While inside If with Else.
    sock, process, _ = start("sequence-nested.script", "sequence-nested")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is not None:
        raise RuntimeError("nested sequence did not answer: " + repr((parts, end)))
    check_nested(parts, end[0])
    finish(sock, process)

    # Optimize sequence loads and lists its Vary and Minimize children.
    sock, process, _ = start("sequence-optimize.script", "sequence-optimize")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is not None:
        raise RuntimeError("optimize sequence did not answer: " + repr((parts, end)))
    check_optimize(parts, end[0])
    finish(sock, process)

    # Bad payloads get an error part, and the same host then answers a valid request.
    sock, process, _ = start("sequence-nested.script", "sequence-bad-payload")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence","depth":"x"}')
    if end is not None or len(parts) != 1 or parts[0].get("kind") != "error":
        raise RuntimeError("bad sequence payload was not refused: " + repr((parts, end)))
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is not None:
        raise RuntimeError("host was not usable after a bad payload: " + repr((parts, end)))
    check_nested(parts, end[0])
    finish(sock, process)

    # A script that does not load returns GMAT's message as a load error.
    sock, process, _ = start("load-error.script", "sequence-load-error")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is None:
        raise RuntimeError("load failure was not reported: " + repr((parts, end)))
    if end[0].get("status") != "load-error":
        raise RuntimeError("unexpected end for a load failure: " + repr(end))
    if "MissingProp" not in end[1].get("message", ""):
        raise RuntimeError("load error lost GMAT's text: " + repr(end[1]))
    finish(sock, process)

    # An oversized source is refused with the same message check gives.
    big_path = os.path.join(test_root, "sequence-oversized.script")
    with open(big_path, "w", encoding="utf-8") as big:
        big.write("% " + "x" * (1024 * 1024 + 16) + "\n")
    sock, process, _ = start(big_path, "sequence-oversized")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is None:
        raise RuntimeError("oversized source was not refused: " + repr((parts, end)))
    if "non-regular or oversized source" not in end[1].get("message", ""):
        raise RuntimeError("oversized refusal has the wrong text: " + repr(end[1]))
    finish(sock, process)

    # A script text over the cap is cut and flagged. GMAT rejects non-ASCII scripts,
    # so this checks the cap only; the UTF-8 boundary cut is guarded in code.
    text = "a" * 70000
    long_path = os.path.join(test_root, "sequence-utf8.script")
    with open(long_path, "w", encoding="utf-8") as long_script:
        long_script.write("Create String s;\nBeginMissionSequence;\ns = '" + text + "';\n")
    sock, process, _ = start(long_path, "sequence-utf8")
    wait_ready(sock)
    parts, end = sequence_answer(sock, frame, '{"action":"sequence"}')
    if end is None or end[1] is not None:
        raise RuntimeError("long text sequence did not answer: " + repr((parts, end)))
    check_utf8_cut(parts, end[0])
    finish(sock, process)
