#!/usr/bin/env python3
"""Run suite configs and print a table.

    python3 gb/tests/run.py [workspace] [config or folder ...]

Defaults: the workspace `gb/build/data/workspaces/gb` (what gb/gen/build.sh
makes), every config under
gb/tests (the single-step vectors, `sm83.json`, included). The runner is
`$CARGO_TARGET_DIR/release/examples/nes_suite` (build it with
`cargo build --release --features jit --example nes_suite`), or
`$NES_SUITE`. Exit code 1 when anything failed.
"""

import glob
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
# Program suites run on the JIT unless NO_JIT is set.
JIT = [] if os.environ.get("NO_JIT") else ["--jit"]


def configs(paths):
    out = []
    for p in paths:
        if os.path.isdir(p):
            out += sorted(glob.glob(os.path.join(p, "**", "*.json"), recursive=True))
        else:
            out.append(p)
    return [c for c in out if ".report" not in c]


def main():
    args = sys.argv[1:]
    ws = "gb/build/data/workspaces/gb"
    if args and os.path.exists(os.path.join(args[0], "manifest.json")):
        ws = args.pop(0)
    exe = os.environ.get("NES_SUITE") or os.path.join(
        os.environ.get("CARGO_TARGET_DIR", "target"), "release/examples/nes_suite")
    todo = configs(args or [HERE])

    def one(config):
        jobs = [] if os.path.basename(config).startswith("sm83") else ["--jobs", "1", *JIT]
        r = subprocess.run([exe, ws, config, *jobs], capture_output=True, text=True)
        line = (r.stdout.strip().splitlines() or r.stderr.strip().splitlines() or ["?"])[0]
        return config, r.returncode, line

    # The Harte suite uses every core by itself; programs run side by side.
    harte = [c for c in todo if os.path.basename(c).startswith("sm83")]
    rest = [c for c in todo if c not in harte]
    results = [one(c) for c in harte]
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 2) as pool:
        results += list(pool.map(one, rest))
    failed = 0
    groups = {}
    for config, code, line in results:
        rel = os.path.relpath(config, HERE)
        g = os.path.dirname(rel) or "."
        ok, n = groups.get(g, (0, 0))
        groups[g] = (ok + (code == 0), n + 1)
        failed += code != 0
        print(f"{'ok  ' if code == 0 else 'FAIL'} {rel}: {line}")
    print()
    for g in sorted(groups):
        print(f"{g}: {groups[g][0]} of {groups[g][1]} passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
