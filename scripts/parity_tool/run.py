from collections import namedtuple
import concurrent.futures
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile

from .common import engine_version, under
from .openframes import strip_names, strip_openframes

Settings = namedtuple("Settings", "arch timeout strip_openframes")


def spacecraft_names(text):
    names = []
    for match in re.finditer(r"^\s*Create\s+Spacecraft\s+([^;%\n]+)", text, re.M | re.I):
        for name in re.findall(r"[A-Za-z_]\w*", match.group(1)):
            if name not in names:
                names.append(name)
    return names


def inject_script(text, report_path):
    names = spacecraft_names(text)
    match = re.search(r"^\s*BeginMissionSequence\s*;?(?:\s*%[^\n]*)?$", text, re.M | re.I)
    if not names or not match or "'" in report_path or "\\" in report_path:
        return None
    fields = [f"{name}.{field}" for name in names for field in (
        "A1ModJulian", "EarthMJ2000Eq.X", "EarthMJ2000Eq.Y", "EarthMJ2000Eq.Z",
        "EarthMJ2000Eq.VX", "EarthMJ2000Eq.VY", "EarthMJ2000Eq.VZ",
    )]
    setup = ("Create ReportFile ParityReport;\n"
             f"ParityReport.Filename = '{report_path}';\n"
             "ParityReport.WriteHeaders = On;\nParityReport.Precision = 17;\n")
    text = text[:match.start()] + setup + text[match.start():]
    end = re.search(r"^\s*EndMissionSequence\s*;?(?:\s*%[^\n]*)?$", text, re.M | re.I)
    point = end.start() if end else len(text)
    return text[:point].rstrip() + "\nReport ParityReport " + " ".join(fields) + ";\n" + text[point:]


def classify(code, log, timeout):
    if timeout:
        return "timeout"
    if code is not None and (code < 0 or code in {132, 134, 136, 138, 139}):
        return "crash"
    if "Interpreter Exception" in log or "Errors were found in the script named" in log:
        return "load-error"
    if "*** Mission run failed." in log:
        return "run-error"
    if code == 0 and "Mission run completed." in log:
        return "completed"
    return "run-error"


def run_console(console, script, root, arch, timeout):
    command = [str(console), "--run", str(script)]
    if arch:
        command = ["arch", "-" + arch] + command
    log = root / "parity-console.capture"
    with log.open("wb") as stream:
        process = subprocess.Popen(command, cwd=root, stdin=subprocess.DEVNULL,
                                   stdout=stream, stderr=subprocess.STDOUT, start_new_session=True)
        timed_out = False
        try:
            process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
        finally:
            if timed_out or process.poll() is None:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=2)
    return process.returncode, log.read_text(encoding="utf-8", errors="replace"), timed_out


def clone_engine(engine, root):
    try:
        subprocess.run(["cp", "-cR", str(engine), str(root)], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, subprocess.CalledProcessError):
        if root.exists():
            shutil.rmtree(root)
        shutil.copytree(engine, root, symlinks=True)


def file_state(root):
    state = {}
    for base, _, files in os.walk(root):
        for name in files:
            path = Path(base) / name
            stat = path.lstat()
            state[path.relative_to(root).as_posix()] = (stat.st_size, stat.st_mtime_ns)
    return state


def copy_changed(root, before, destination):
    for relative, state in file_state(root).items():
        if relative == "parity-console.capture":
            continue
        source = root / relative
        if state == before.get(relative) or source.is_symlink() or not source.is_file():
            continue
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)


def prepare_mission(original, strip):
    if not strip:
        return original, []
    stripped, names = strip_openframes(original.decode("utf-8", errors="surrogateescape"))
    if not names:
        return original, []
    return stripped.encode("utf-8", errors="surrogateescape"), names


def strip_function_files(root, names):
    """Remove the stripped object names from the function files of the temporary engine copy only.

    A function file can hold its own Global statement naming the same objects. Returns the changed paths.
    """
    changed = []
    folder = root / "userfunctions"
    if not folder.is_dir():
        return changed
    for path in sorted(folder.rglob("*.gmf")):
        if path.is_symlink() or not path.is_file():
            continue
        raw = path.read_bytes()
        stripped = strip_names(raw.decode("utf-8", errors="surrogateescape"), names)
        new = stripped.encode("utf-8", errors="surrogateescape")
        if new != raw:
            path.unlink()
            path.write_bytes(new)
            changed.append(path.relative_to(root).as_posix())
    return changed


def run_one(sample, engine, samples, out, settings):
    relative = sample.relative_to(samples).as_posix()
    destination = out / relative
    if destination.exists():
        shutil.rmtree(destination)
    destination.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix="parity-engine-") as temporary:
        root = Path(temporary) / "engine"
        clone_engine(engine, root)
        target_samples = root / "samples"
        if target_samples.is_symlink() or target_samples.is_file():
            target_samples.unlink()
        elif target_samples.exists():
            shutil.rmtree(target_samples)
        shutil.copytree(samples, target_samples, symlinks=True)
        mission = target_samples / relative
        original = mission.read_bytes()
        prepared, stripped = prepare_mission(original, settings.strip_openframes)
        function_files = []
        if stripped:
            mission.write_bytes(prepared)
            function_files = strip_function_files(root, stripped)
        text = prepared.decode("utf-8", errors="replace").replace("\r\n", "\n").replace("\r", "\n")
        changed = inject_script(text, str(root / "output" / "ParityState.txt"))
        if changed is not None:
            mission.write_text(changed, encoding="utf-8")
        output = root / "output"
        output.mkdir(exist_ok=True)
        for path in output.rglob("*"):
            if path.is_file() and not path.is_symlink():
                path.unlink()
        before = file_state(root)
        code, log, timed_out = run_console(root / "bin" / "GmatConsole", mission, root,
                                           settings.arch, settings.timeout)
        status = classify(code, log, timed_out)
        if changed is not None and status == "load-error":
            (destination / "injection.log").write_text(log, encoding="utf-8")
            mission.write_bytes(prepared)
            for path in output.rglob("*"):
                if path.is_file() and not path.is_symlink():
                    path.unlink()
            before = file_state(root)
            code, log, timed_out = run_console(root / "bin" / "GmatConsole", mission, root,
                                               settings.arch, settings.timeout)
            status = classify(code, log, timed_out)
            changed = None
        copy_changed(root, before, destination)
        (destination / "console.log").write_text(log, encoding="utf-8")
        final = changed is not None and status == "completed" and (destination / "output" / "ParityState.txt").is_file()
    result = {"status": status, "final_state_available": final}
    if stripped:
        result["openframes_stripped"] = stripped
    if function_files:
        result["openframes_function_files"] = function_files
    return relative, result


def check_links(root, ignored=None):
    for path in root.rglob("*"):
        if ignored is not None and path == ignored:
            continue
        if path.is_symlink() and (not path.exists() or not under(path, root)):
            raise ValueError(f"external or dangling symlink in input: {path}")


def run(args):
    engine, samples, out = args.engine.resolve(), args.samples.resolve(), args.out.resolve()
    if not (engine / "bin" / "GmatConsole").is_file() or not samples.is_dir():
        raise ValueError("engine or samples folder is missing")
    if under(out, engine) or under(out, samples):
        raise ValueError("--out must be outside engine and samples")
    if args.jobs < 1 or args.timeout <= 0:
        raise ValueError("--jobs and --timeout must be positive")
    check_links(engine, engine / "samples")
    check_links(samples)
    files = sorted(path for path in samples.rglob("*.script") if path.is_file())
    wanted = set(name for group in (args.only or []) for name in group)
    found = [path for path in files if not wanted or path.name in wanted or path.relative_to(samples).as_posix() in wanted]
    if wanted - {path.name for path in found} - {path.relative_to(samples).as_posix() for path in found}:
        raise ValueError("--only did not match all requested samples")
    if len({path.relative_to(samples).as_posix().casefold() for path in found}) != len(found):
        raise ValueError("sample paths collide on a case-insensitive filesystem")
    out.mkdir(parents=True, exist_ok=True)
    settings = Settings(args.arch, args.timeout, args.strip_openframes)
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = [pool.submit(run_one, sample, engine, samples, out, settings) for sample in found]
        results = dict(future.result() for future in futures)
    meta = {"engine_version": engine_version(engine), "architecture": args.arch or os.uname().machine,
            "results": results}
    (out / ".parity-meta.json").write_text(json.dumps(meta, sort_keys=True) + "\n")
    print(f"Ran {len(found)} samples with {min(args.jobs, len(found))} jobs")
    if args.strip_openframes:
        stripped = sum(1 for data in results.values() if "openframes_stripped" in data)
        print(f"Stripped OpenFrames objects in {stripped} samples")
