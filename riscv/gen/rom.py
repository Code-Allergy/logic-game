#!/usr/bin/env python3
"""Put a program into the ROM of a `riscv` workspace.

    python3 riscv/gen/rom.py install [--into DIR] [--force]
    python3 riscv/gen/rom.py insert WORKSPACE program.bin
    python3 riscv/gen/rom.py insert WORKSPACE --empty

`install` copies the committed workspace (riscv/workspace) to a workspace
folder the game opens (default .gatequest/workspaces/riscv; the player's
own are in the game's data folder, see the README's "Saving").
`insert` writes a flat binary (riscv/sw/build.sh makes them) into the
`rom` part of the `rom_port` chip: 32-bit little-endian words from
address 0, at most 64 KiB. WORKSPACE is a workspace folder or its
manifest.json.
"""

import argparse
import json
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
COMMITTED = os.path.join(ROOT, "riscv", "workspace")


def manifest(path):
    return path if path.endswith(".json") else os.path.join(path, "manifest.json")


def insert(args):
    path = manifest(args.workspace)
    with open(path) as f:
        doc = json.load(f)
    if doc.get("version") != 5:
        raise SystemExit("expected a saved (version 5) workspace")
    data = b"" if args.empty else open(args.program, "rb").read()
    data += b"\0" * (-len(data) % 4)
    words = [int.from_bytes(data[i:i + 4], "little") for i in range(0, len(data), 4)]
    roms = [n for c in doc["circuits"] if c["name"] == "rom_port"
            for n in c["nodes"] if n.get("label") == "rom" and n["kind"]["type"] == "Rom"]
    if len(roms) != 1:
        raise SystemExit("the workspace has no chip `rom_port` with a ROM `rom`")
    if len(words) > 1 << roms[0]["kind"]["addr_bits"]:
        raise SystemExit(f"the program is {len(data)} bytes; the ROM holds "
                         f"{4 << roms[0]['kind']['addr_bits']}")
    roms[0]["kind"]["contents"] = words
    with open(path + ".tmp", "w") as f:
        json.dump(doc, f, indent=2)
        f.write("\n")
    os.replace(path + ".tmp", path)
    print(f"{path}: {len(words)} words in the ROM")


def install(args):
    target = manifest(args.into)
    if os.path.exists(target) and not args.force:
        raise SystemExit(f"{target} exists; pass --force to replace it (its .bak is kept)")
    os.makedirs(os.path.dirname(target), exist_ok=True)
    if os.path.exists(target):
        shutil.copy(target, target + ".bak")
    shutil.copy(manifest(COMMITTED), target)
    print(f"installed riscv/workspace in {os.path.dirname(target)}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    i = sub.add_parser("install", help="copy riscv/workspace to a workspace folder")
    i.add_argument("--into", default=os.path.join(ROOT, ".gatequest", "workspaces", "riscv"))
    i.add_argument("--force", action="store_true")
    i.set_defaults(fn=install)
    r = sub.add_parser("insert", help="put a program into a workspace's ROM")
    r.add_argument("workspace")
    r.add_argument("program", nargs="?")
    r.add_argument("--empty", action="store_true", help="empty the ROM instead")
    r.set_defaults(fn=insert)
    args = ap.parse_args()
    if args.cmd == "insert" and not args.empty and not args.program:
        ap.error("insert needs a program, or --empty")
    args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
