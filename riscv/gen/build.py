#!/usr/bin/env python3
"""Build the `riscv` workspace from its generators, test it, save it.

    python3 riscv/gen/build.py [--rom riscv/sw/build/snake.bin] [--no-save]

1. writes the `edit` requests into riscv/build/ (cpu.json, computer.json,
   tests.json);
2. starts the gatequest MCP server (riscv/gen/mcp.py says which binary)
   on a data folder of its own, riscv/build/data (never the player's, and
   never .gatequest, where `rom.py install` puts the copy to play with),
   makes a new workspace `riscv` there and applies them;
3. puts a program in the ROM (`--rom`, default: none, an empty ROM halts);
4. runs every stored test;
5. saves, copies the saved file to riscv/workspace/manifest.json and
   checks its layout (check_layout.py).

The programs the root's tests run are read from riscv/sw/build/ (run
riscv/sw/build.sh first); their words are stored in the tests, so the
committed workspace needs no other file.
"""

import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "riscv", "model"))
import mcp  # noqa: E402
import rv32  # noqa: E402

BUILD = os.path.join(ROOT, "riscv", "build")
SW = os.path.join(ROOT, "riscv", "sw", "build")
# The server's data folder for this build: generated output, emptied on
# every run. It is ours alone: `GATEQUEST_DATA_DIR` is not consulted, so a
# build can never touch a folder that holds somebody's saved workspaces.
DATA = os.path.join(BUILD, "data")


def image(name):
    data = open(os.path.join(SW, name + ".bin"), "rb").read()
    data += b"\0" * (-len(data) % 4)
    return data


def rom_words(data):
    return [int.from_bytes(data[i:i + 4], "little") for i in range(0, len(data), 4)]


def program_test(name, max_ticks, ticks=None):
    """A stored test of the root: run a program to its halt (or for
    `ticks` ticks) and compare what it did with the reference model: the
    console bytes, the PC, the LEDs, the tick counter, the terminal's
    characters and a sample of the screen's pixels."""
    data = image(name)
    m = rv32.Machine(data)
    while m.step() and (ticks is None or m.tick < ticks):
        pass
    assert m.tick < max_ticks and (m.halted or ticks), name
    steps = [{"load": {"part": "program/rom", "data": rom_words(data)}}]
    if m.console:
        steps += [{"record": ["console"], "when": "console_write"},
                  {"compare": {"rows": [[b] for b in m.console]}}]
    # A halted model has run the halting instruction; the circuit's tick
    # count at the moment `halted` shows is the same.
    steps.append({"until": "halted", "max_ticks": max_ticks} if m.halted else {"ticks": m.tick})
    expect = {"cpu/pc": m.pc, "devices/leds_reg": m.leds, "devices/time/count": m.tick}
    expect.update({f"terminal@{i}": c for i, c in enumerate(m.terminal) if c})
    lit = [i for i, c in enumerate(m.screen) if c]
    expect.update({f"screen@{i}": m.screen[i] for i in lit[::max(1, len(lit) // 200)]})
    steps.append({"expect": expect})
    script = {"steps": steps}
    if max_ticks > 900000:
        script["max_ticks"] = max_ticks  # a call runs at most 1 000 000 ticks otherwise
    return {"name": f"runs {name}", "script": script}


def main():
    args = sys.argv[1:]
    rom = args[args.index("--rom") + 1] if "--rom" in args else None
    os.makedirs(BUILD, exist_ok=True)
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    for gen in ("cpu", "computer"):
        with open(os.path.join(BUILD, gen + ".json"), "w") as f:
            subprocess.run([sys.executable, os.path.join(HERE, gen + ".py")], stdout=f, check=True, env=env)
    tests = [program_test("selftest", 200000), program_test("hello", 100000), program_test("hello_rs", 200000),
             program_test("mtest", 20000), program_test("primes", 60000),
             program_test("plasma", 300000, ticks=250000), program_test("tune", 1500000)]
    with open(os.path.join(BUILD, "tests.json"), "w") as f:
        json.dump({"edits": [{"circuit": "main", "ops": [{"tests": tests}]}]}, f)

    shutil.rmtree(DATA, ignore_errors=True)
    os.makedirs(DATA)
    with mcp.Server(data_dir=DATA) as gq:
        print(gq.call("workspace", action="new", name="riscv", discard=True))
        for request in ("cpu", "computer", "tests"):
            print(gq.call("edit", file=os.path.join(BUILD, request + ".json")))
        if rom:
            print(gq.call("edit", circuit="rom_port",
                          ops=[{"set": [{"part": "rom", "load": {"file": os.path.abspath(rom)}}]}]))
        try:
            print(gq.call("test"))
        except mcp.ToolError as e:
            print(e)
            return 1
        print(gq.call("view", what="stats"))
        if "--no-save" in args:
            return 0
        print(gq.call("workspace", action="save"))
        saved = os.path.join(gq.data_dir, "workspaces", "riscv", "manifest.json")
    # The workspace opens at 1 MHz, the rate its programs time themselves
    # for (docs/save-format.md, "Tick rate"); a new workspace saved through
    # the MCP server has no rate of its own.
    with open(saved) as f:
        doc = json.load(f)
    doc = {k: v for k, v in doc.items() if k != "tick_rate"}
    out = {}
    for k, v in doc.items():
        out[k] = v
        if k == "root":
            out["tick_rate"] = 1000000.0
    with open(os.path.join(ROOT, "riscv", "workspace", "manifest.json"), "w") as f:
        json.dump(out, f, indent=2, ensure_ascii=False)
    print("riscv/workspace/manifest.json:", os.path.getsize(saved), "bytes")
    return subprocess.run([sys.executable, os.path.join(HERE, "check_layout.py")]).returncode


if __name__ == "__main__":
    sys.exit(main())
