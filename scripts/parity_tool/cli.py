import argparse
from pathlib import Path
import sys

from .compare import compare
from .record import record
from .run import run


def main():
    parser = argparse.ArgumentParser(prog="parity")
    commands = parser.add_subparsers(dest="command", required=True)
    run_parser = commands.add_parser("run")
    for name in ("engine", "samples", "out"):
        run_parser.add_argument("--" + name, type=Path, required=True)
    run_parser.add_argument("--arch", choices=("arm64", "x86_64"))
    run_parser.add_argument("--jobs", type=int, default=4)
    run_parser.add_argument("--timeout", type=float, default=900)
    run_parser.add_argument("--only", nargs="+", action="append")
    run_parser.add_argument("--strip-openframes", action="store_true",
                            help="remove OpenFrames display objects from a copy of each mission before the run")
    record_parser = commands.add_parser("record")
    record_parser.add_argument("--out", type=Path, required=True)
    record_parser.add_argument("--to", type=Path, required=True)
    compare_parser = commands.add_parser("compare")
    compare_parser.add_argument("first", type=Path)
    compare_parser.add_argument("second", type=Path)
    compare_parser.add_argument("--tolerances", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "run":
            run(args)
        elif args.command == "record":
            record(args.out, args.to)
        else:
            return compare(args.first, args.second, args.tolerances)
    except (OSError, ValueError, KeyError) as error:
        print(f"parity: {error}", file=sys.stderr)
        return 2
    return 0
