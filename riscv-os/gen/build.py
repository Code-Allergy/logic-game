#!/usr/bin/env python3
"""Build the `riscv-os` workspace from its generators, test it, save it.

    python3 riscv-os/gen/build.py [--no-save]

As riscv/gen/build.py does for `riscv`:

1. writes the `edit` requests into riscv-os/build/ (cpu.json,
   computer.json, tests.json);
2. starts the gatequest MCP server (riscv/gen/mcp.py says which binary) on
   a data folder of its own, riscv-os/build/data (emptied on every run),
   makes a new workspace `riscv-os` there and applies them;
3. runs every stored test;
4. saves, copies the saved file to riscv-os/workspace/manifest.json and
   checks its layout (riscv/gen/check_layout.py).

The root's tests run programs from riscv-os/tests/build/ (run
riscv-os/tests/build.sh first) and compare the end state with the
reference model (riscv-os/model/rv32os.py); their words are stored in the
tests, so the committed workspace needs no other file.
"""

import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
RV_GEN = os.path.join(ROOT, "riscv", "gen")
sys.path.insert(0, RV_GEN)
sys.path.insert(0, os.path.join(ROOT, "riscv-os", "model"))
import mcp  # noqa: E402
import rv32os  # noqa: E402

BUILD = os.path.join(ROOT, "riscv-os", "build")
TESTS = os.path.join(ROOT, "riscv-os", "tests", "build")
DATA = os.path.join(BUILD, "data")
NAME = "riscv-os"


def image(name):
    data = open(os.path.join(TESTS, name + ".bin"), "rb").read()
    return data + b"\0" * (-len(data) % 4)


def rom_words(data):
    return [int.from_bytes(data[i:i + 4], "little") for i in range(0, len(data), 4)]


def program_test(name, irq=()):
    """A stored test of the root: run a test program to its end (a jump to
    itself) and compare the machine with the reference model: the PC, the
    registers, mtime, minstret, mepc, mcause, mtval. `irq` is a list of
    (tick, level) for the external interrupt line."""
    data = image(name)
    m = rv32os.Machine(data)
    m.irq_schedule = list(irq)
    while m.step() and m.tick < 400000:
        pass
    assert m.stuck, name
    steps = [{"load": {"part": "program/rom", "data": rom_words(data)}}]
    # An input set after n ticks reaches the logic on tick n + 1: to be
    # seen on tick `tick`, as the model sees it, it is set one tick earlier.
    t = 0
    for tick, level in irq:
        steps += [{"ticks": tick - 1 - t}, {"set": {"external_irq": level}}]
        t = tick - 1
    steps.append({"ticks": m.tick - t})
    expect = {"cpu/pc": m.pc, "timer/mtime": m.tick & rv32os.M64, "cpu/csrs/count/instret": m.instret,
              "cpu/csrs/count/cycle": m.cycle, "cpu/csrs/regs/mcause_reg": m.mcause,
              "cpu/csrs/regs/mtval_reg": m.mtval, "cpu/csrs/regs/mepc_reg": m.mepc >> 2}
    expect.update({f"cpu/registers/x@{i}": m.x[i] for i in range(1, 32)})
    steps.append({"expect": expect})
    return {"name": f"runs {name}", "script": {"steps": steps}}


def main():
    args = sys.argv[1:]
    os.makedirs(BUILD, exist_ok=True)
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    for gen in ("cpu", "computer"):
        with open(os.path.join(BUILD, gen + ".json"), "w") as f:
            subprocess.run([sys.executable, os.path.join(HERE, gen + ".py")], stdout=f, check=True, env=env)
    tests = [program_test("hand-interrupts"), program_test("hand-illegal"), program_test("rv32mi-csr"),
             program_test("rv32mi-ma_fetch"), program_test("rv32mi-zicntr"), program_test("rv32um-div"),
             program_test("hand-external", irq=[(300, 1), (420, 0)])]
    with open(os.path.join(BUILD, "tests.json"), "w") as f:
        json.dump({"edits": [{"circuit": "main", "ops": [{"tests": tests}]}]}, f)

    shutil.rmtree(DATA, ignore_errors=True)
    os.makedirs(DATA)
    with mcp.Server(data_dir=DATA) as gq:
        print(gq.call("workspace", action="new", name=NAME, discard=True))
        for request in ("cpu", "computer", "tests"):
            print(gq.call("edit", file=os.path.join(BUILD, request + ".json")))
        try:
            print(gq.call("test"))
        except mcp.ToolError as e:
            print(e)
            return 1
        print(gq.call("view", what="stats"))
        if "--no-save" in args:
            return 0
        print(gq.call("workspace", action="save"))
        saved = os.path.join(gq.data_dir, "workspaces", NAME, "manifest.json")
    with open(saved) as f:
        doc = json.load(f)
    doc = {k: v for k, v in doc.items() if k != "tick_rate"}
    out = {}
    for k, v in doc.items():
        out[k] = v
        if k == "root":
            out["tick_rate"] = 1000000.0
    os.makedirs(os.path.join(ROOT, "riscv-os", "workspace"), exist_ok=True)
    target = os.path.join(ROOT, "riscv-os", "workspace", "manifest.json")
    with open(target, "w") as f:
        json.dump(out, f, indent=2, ensure_ascii=False)
    print("riscv-os/workspace/manifest.json:", os.path.getsize(saved), "bytes")
    return subprocess.run([sys.executable, os.path.join(RV_GEN, "check_layout.py"), target]).returncode


if __name__ == "__main__":
    sys.exit(main())
