#!/usr/bin/env python3
"""Build the whole `nes` workspace from the generators, through the MCP
server (nes/gen/README.md lists the steps this runs).

    cargo build --release --features mcp --bin gatequest-mcp
    python3 nes/gen/build_workspace.py [--data DIR]    # default .gatequest/build
    python3 nes/gen/cartridge.py strip DIR/workspaces/nes --rom nes/roms/other/nestest.nes

It writes the request files (`build.sh`), makes a new workspace `nes` in the
data folder `DIR` (which must not already hold one), applies every step in
order and saves. Needs `yosys` on `PATH` for the imports.

A from-scratch build gives a workspace equal in structure to the committed
one but with new part ids, so the committed `nes/workspace/manifest.json`
is changed in place instead: `--add-apu` takes a data folder whose `nes`
workspace was made before the APU existed (`cartridge.py install` of the
manifest as it was), imports `nes/rtl/apu_ref.v`, applies the patch
`console.py --apu-patch` writes (the APU, its Speaker and the wires they
change) and saves:

    python3 nes/gen/build_workspace.py --add-apu --data .gatequest
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "../.."))
sys.path.insert(0, os.path.join(ROOT, "nes/model"))
from apu_check import Mcp  # noqa: E402

STEPS = [
    ("edit", "cells.json"), ("edit", "probes.json"), ("import", "cpu6502_ref.v", "build"),
    ("edit", "alu.json"), ("edit", "cpu.json"), ("edit", "tb.json"), ("edit", "video.json"),
    ("import", "ppu_ref.v", "rtl"), ("import", "mmc3_ref.v", "rtl"), ("import", "dma_ref.v", "rtl"),
    ("import", "apu_ref.v", "rtl"), ("edit", "console.json"),
]


def main():
    data = ".gatequest/build"
    if "--data" in sys.argv:
        data = sys.argv[sys.argv.index("--data") + 1]
    subprocess.run(["sh", os.path.join(HERE, "build.sh")], check=True)
    srv = Mcp(data)
    if "--add-apu" in sys.argv:
        with open(os.path.join(ROOT, "nes/build/apu_patch.json"), "w") as f:
            subprocess.run([sys.executable, os.path.join(HERE, "console.py"), "--apu-patch"], check=True, stdout=f)
        print(srv.call("workspace", {"action": "open", "name": "nes"}))
        for rtl in ("dma_ref", "apu_ref"):
            print(srv.call("import_rtl", {"file": f"nes/rtl/{rtl}.v", "into": "open", "top": rtl}).splitlines()[-1])
        print(srv.call("edit", {"file": "nes/build/apu_patch.json"}).splitlines()[0])
        print(srv.call("workspace", {"action": "save"}))
        return
    print(srv.call("workspace", {"action": "new", "name": "nes"}))
    for step in STEPS:
        if step[0] == "edit":
            out = srv.call("edit", {"file": f"nes/build/{step[1]}"})
        else:
            top = step[1].rsplit(".", 1)[0]
            out = srv.call("import_rtl", {"file": f"nes/{step[2]}/{step[1]}", "into": "open", "top": top})
        print(f"{step[1]}: {out.splitlines()[-1] if out else ''}")
    print(srv.call("workspace", {"action": "save"}))


if __name__ == "__main__":
    main()
