"""python3 -m scripts.equivalence: does the printed C do what the machine code does?"""
import argparse
import collections
import concurrent.futures
import json
import os
import re
import sys
import tempfile
from pathlib import Path

from . import compare, generate

ROOT = Path(__file__).resolve().parents[2]


def seeds(text: str) -> list[int]:
    """`3`, `1-4` or `1,5,9-12`."""
    out: list[int] = []
    for part in text.split(","):
        first, _, last = part.partition("-")
        out += range(int(first), int(last or first) + 1)
    return out


def parse(argv):
    parser = argparse.ArgumentParser(prog="python3 -m scripts.equivalence", description=(
        "Compile random C for each target, decompile it, compile the printed C for this machine, and run "
        "both on the same inputs. Only code generated here is executed."))
    parser.add_argument("--kuna", default=str(ROOT / "decompiler/target/release/kuna"))
    parser.add_argument("--option", action="append", default=[], metavar="NAME=VALUE", help="a kuna option for every run")
    parser.add_argument("--seeds", type=seeds, default=[1], help="one, a range or a list (default 1)")
    parser.add_argument("--functions", type=int, default=100, metavar="N", help="functions per seed (default 100)")
    parser.add_argument("--calls", action="store_true", help="let the functions call each other")
    parser.add_argument("--targets", default=",".join(compare.TARGETS), help="default: all with an installed compiler")
    parser.add_argument("--source", type=Path, help="check this file, written as the generator writes one, instead")
    parser.add_argument("--work", type=Path, help="keep the files here (default: a temporary directory)")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    parser.add_argument("--show", metavar="FUNCTION", help="print this function's source and its printed C")
    args = parser.parse_args(argv)
    unknown = set(args.targets.split(",")) - set(compare.TARGETS)
    if unknown:
        parser.error(f"unknown target {', '.join(sorted(unknown))}; known: {', '.join(compare.TARGETS)}")
    return args


def show(source: str, work: Path, name: str) -> None:
    original = re.search(rf"//SIG {name} .*?\n(?=//SIG|\Z)", source, re.S)
    print(original[0] if original else f"no {name} in the source")
    for listing in sorted(work.glob("*/functions.json")):
        print(f"--- {listing.parent.name}\n{json.loads(listing.read_text()).get(name, 'missing')}")


def main(argv=None) -> int:
    args = parse(argv)
    targets = {name: compare.TARGETS[name] for name in args.targets.split(",")}
    for name in [name for name, target in targets.items() if not compare.available(target)]:
        print(f"skipping {name}: no {targets.pop(name).compiler[0]}", file=sys.stderr)
    if not targets:
        print("no compiler for any target", file=sys.stderr)
        return 2
    options = [part for option in args.option for part in ("--option", *option.split("=", 1))]
    failed = False
    with tempfile.TemporaryDirectory() as scratch, concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        base = (args.work or Path(scratch)).resolve()
        jobs = {}
        for seed in [0] if args.source else args.seeds:
            source = args.source.read_text() if args.source else generate.program(seed, args.functions, args.calls)
            for name, target in targets.items():
                jobs[seed, name] = source, pool.submit(compare.check, args.kuna, source, target, base / str(seed) / name, options)
        totals, bad = collections.defaultdict(collections.Counter), collections.defaultdict(list)
        for (seed, name), (_, job) in jobs.items():
            try:
                results = job.result()
            except (RuntimeError, OSError) as error:
                print(f"seed {seed} {name}: {error}", file=sys.stderr)
                failed = True
                continue
            for function, result in results.items():
                kind = result.split()[0]
                totals[name][kind] += 1
                if kind not in ("same", "unsettled"):
                    bad[seed, function, kind].append((name, result))
        for name, counts in totals.items():
            print(f"{name:12}" + "  ".join(f"{kind} {count}" for kind, count in sorted(counts.items(), key=lambda row: row[0] != "same")))
        order = {"differs": 0, "crashed": 1}
        for (seed, function, kind), rows in sorted(bad.items(), key=lambda row: (order.get(row[0][2], 2), -len(row[1]))):
            print(f"seed {seed} {function} {' '.join(name for name, _ in rows)}: {rows[0][1]}")
        if args.show:
            for seed, source in {seed: source for (seed, _), (source, _) in jobs.items()}.items():
                show(source, base / str(seed), args.show)
    return int(failed or any(kind == "differs" for _, _, kind in bad))


if __name__ == "__main__":
    sys.exit(main())
