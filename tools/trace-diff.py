#!/usr/bin/env python3
"""Trace parity: run InterDVD's VM and the libdvdnav oracle on the same
scenarios and diff the normalised traces.

    python tools/trace-diff.py <SOURCE> [SCENARIO.txt | DIR]... [--out DIR] [--oracle EXE]

Scenarios default to crates/dvd-core/tests/scenarios. Both sides write
<label>.jsonl into <out>/vm and <out>/oracle (default: traces/parity,
git-ignored). Normalisation is the one of `dvd_core::trace::normalise`:
`gprm` dropped, consecutive identical lines collapsed. For PGCs in random
or shuffle mode (listed by `inspect --json`) only the set of cells played
is compared, not their order.

Accepted differences are declared in the scenario file, one per line:

    # accept-diff <label-glob> <reason>

A run whose traces differ passes only if a declaration matches its label;
its reason is printed with the diff. Exit status 1 if any run differs
without a matching declaration.
"""

import argparse
import difflib
import fnmatch
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIELDS = ("domain", "vts", "pgcn", "pgn", "celln", "button", "still", "audio", "subpicture", "angle")
DEFAULT_ORACLE = ROOT / "tools" / "oracle" / "build" / "dvd-trace-oracle"


def scenario_files(paths):
    files = []
    for p in map(Path, paths):
        files.extend(sorted(p.glob("*.txt")) if p.is_dir() else [p])
    return files


def accepted(files):
    """label glob -> reason, from `# accept-diff` lines."""
    rules = []
    for f in files:
        for line in f.read_text(encoding="utf-8").splitlines():
            text = line.strip()
            if text.startswith("# accept-diff "):
                glob, _, reason = text[len("# accept-diff "):].partition(" ")
                rules.append((glob, reason.strip()))
    return rules


def normalise(path):
    lines = []
    for text in path.read_text(encoding="utf-8").splitlines():
        if not text.strip():
            continue
        obj = json.loads(text)
        line = tuple(obj[k] for k in FIELDS)
        if not lines or lines[-1] != line:
            lines.append(line)
    return lines


def random_pgcs(source, cli):
    """(domain, vts, pgcn) of PGCs in random or shuffle mode, from `inspect
    --json`. VMG menus use vts None (the trace's vts there is whichever
    title set was loaded); menu PGCs of every language unit are included."""
    out = subprocess.run(cli + ["inspect", str(source), "--json"], check=True, cwd=ROOT,
                         capture_output=True, text=True, encoding="utf-8").stdout
    disc, found = json.loads(out), set()

    def add(entries, domain, vts):
        for n, entry in enumerate(entries or [], start=1):
            if entry["pgc"]["playback_mode"]["mode"] != "sequential":
                found.add((domain, vts, n))

    for lu in (disc["vmg"].get("menus") or {}).get("language_units", []):
        add(lu["pgcs"], "vmgm", None)
    for ts in disc["title_sets"]:
        for lu in (ts.get("menus") or {}).get("language_units", []):
            add(lu["pgcs"], "vtsm", ts["number"])
        add(ts["title_pgcs"], "vtst", ts["number"])
    return found


def pgc_key(line, randoms):
    """The random-PGC key a trace line falls in, or None."""
    for key in ((line[0], line[1], line[2]), (line[0], None, line[2])):
        if key in randoms:
            return key
    return None


def unordered_view(lines, randoms):
    """Replaces each run of lines inside one random PGC by its sorted cell set."""
    view, i = [], 0
    while i < len(lines):
        key = pgc_key(lines[i], randoms)
        if key is None:
            view.append(lines[i])
            i += 1
            continue
        j = i
        while j < len(lines) and pgc_key(lines[j], randoms) == key:
            j += 1
        view.append(("random-pgc",) + key + (tuple(sorted({l[4] for l in lines[i:j]})),))
        i = j
    return view


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("source")
    ap.add_argument("scenarios", nargs="*", default=[str(ROOT / "crates/dvd-core/tests/scenarios")])
    ap.add_argument("--out", default=str(ROOT / "traces" / "parity"))
    ap.add_argument("--oracle", default=os.environ.get("IDVD_ORACLE", str(DEFAULT_ORACLE)))
    args = ap.parse_args()

    files = scenario_files(args.scenarios)
    out = Path(args.out)
    vm_dir, oracle_dir = out / "vm", out / "oracle"
    for d in (vm_dir, oracle_dir):
        d.mkdir(parents=True, exist_ok=True)
        for old in d.glob("*.jsonl"):
            old.unlink()

    cli = ["cargo", "run", "-q", "-p", "dvd-packer-cli", "--"]
    sides = (("vm", cli + ["trace", args.source, *map(str, files), "--out", str(vm_dir)]),
             ("oracle", [args.oracle, args.source, "--out", str(oracle_dir), *map(str, files)]))
    for side, command in sides:
        run = subprocess.run(command, cwd=ROOT, stdout=subprocess.DEVNULL,
                             stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
        if run.returncode != 0:
            sys.exit(f"{side} side failed:\n{run.stderr}")
        # Runs that stopped at an unmet wait (libdvdnav's log noise is dropped).
        for line in run.stderr.splitlines():
            if "ended early" in line:
                print(f"[{side}] {line}")
    randoms = random_pgcs(args.source, cli)
    rules = accepted(files)

    labels = sorted({p.stem for p in vm_dir.glob("*.jsonl")} | {p.stem for p in oracle_dir.glob("*.jsonl")})
    failures = 0
    for label in labels:
        sides = []
        for d in (vm_dir, oracle_dir):
            p = d / f"{label}.jsonl"
            sides.append(unordered_view(normalise(p), randoms) if p.exists() else None)
        vm, oracle = sides
        if vm == oracle:
            print(f"{label}: equal ({len(vm)} normalised lines)")
            continue
        reason = next((r for g, r in rules if fnmatch.fnmatchcase(label, g)), None)
        status = f"DIFFERENT, accepted: {reason}" if reason else "DIFFERENT"
        failures += reason is None
        print(f"{label}: {status}")
        render = lambda side: [json.dumps(dict(zip(FIELDS, l))) if len(l) == len(FIELDS) else str(l)
                               for l in (side or [])]
        for d in difflib.unified_diff(render(vm), render(oracle), "vm", "oracle", lineterm="", n=1):
            print("    " + d)
    print(f"{len(labels)} run(s), {failures} unexplained difference(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
