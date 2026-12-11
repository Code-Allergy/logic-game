#!/usr/bin/env python3
"""Build the `riscv-os` workspace from its generators, test it, save it.

    python3 riscv-os/gen/build.py [--rom FILE | --rom none] [--no-save]

As riscv/gen/build.py does for `riscv`:

1. writes the `edit` requests into riscv-os/build/ (cpu.json,
   computer.json, tests.json);
2. starts the gatequest MCP server (riscv/gen/mcp.py says which binary) on
   a data folder of its own, riscv-os/build/data (emptied on every run),
   makes a new workspace `riscv-os` there and applies them;
3. puts a program in the ROM: `--rom`, by default the echo program
   (riscv-os/sw/build/echo.bin, from riscv-os/sw/build.sh), so the
   workspace answers what is typed into its terminal as soon as it runs;
   `--rom none` leaves it empty;
4. runs every stored test;
5. saves, copies the saved file to riscv-os/workspace/manifest.json and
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
SW = os.path.join(ROOT, "riscv-os", "sw", "build")
DATA = os.path.join(BUILD, "data")
NAME = "riscv-os"


def image(name):
    folder = TESTS if os.path.exists(os.path.join(TESTS, name + ".bin")) else SW
    data = open(os.path.join(folder, name + ".bin"), "rb").read()
    return data + b"\0" * (-len(data) % 4)


def rom_words(data):
    return [int.from_bytes(data[i:i + 4], "little") for i in range(0, len(data), 4)]


def program_test(name, irq=(), typed=(), ticks=None):
    """A stored test of the root: run a test program to its end (a jump to
    itself), or for `ticks` ticks, and compare the machine with the
    reference model: the PC, the registers, mtime, minstret, mepc, mcause,
    mtval, and the last line the terminal shows. `irq` is a list of (tick,
    level) for the external interrupt line, `typed` of (tick, text) typed
    into the terminal: the model has the bytes in the queue from that tick
    on, and the script types them one tick earlier (what is typed or set
    after n ticks reaches the logic on tick n + 1)."""
    data = image(name)
    m = rv32os.Machine(data)
    m.irq_schedule = list(irq)
    for tick, text in typed:
        m.type_text(tick, text.encode())
    if ticks is None:
        while m.step() and m.tick < 400000:
            pass
        assert m.stuck, name
    else:
        while m.tick < ticks:
            m.step()
    steps = [{"load": {"part": "program/rom", "data": rom_words(data)}}]
    # An input set after n ticks reaches the logic on tick n + 1: to be
    # seen on tick `tick`, as the model sees it, it is set one tick earlier.
    t = 0
    events = [(tick - 1, {"set": {"external_irq": level}}) for tick, level in irq]
    events += [(tick - 1, {"type": text}) for tick, text in typed]
    for at, step in sorted(events, key=lambda e: e[0]):
        steps += [{"ticks": at - t}, step]
        t = at
    steps.append({"ticks": m.tick - t})
    expect = {"cpu/pc": m.pc, "timer/mtime": m.tick & rv32os.M64, "cpu/csrs/count/instret": m.instret,
              "cpu/csrs/count/cycle": m.cycle, "cpu/csrs/regs/mcause_reg": m.mcause,
              "cpu/csrs/regs/mtval_reg": m.mtval, "cpu/csrs/regs/mepc_reg": m.mepc >> 2}
    expect.update({f"cpu/registers/x@{i}": m.x[i] for i in range(1, 32)})
    steps.append({"expect": expect})
    if typed:
        # One answer for each line typed, and the last one whole.
        answers = m.tx.count(b"you typed: ")
        lines = sum(text.count("\r") for _, text in typed)
        assert answers == lines, f"{name}: {answers} answers to {lines} lines\n{m.tx.decode('latin-1')}"
    if m.tx:
        # The terminal shows the last line of more than a prompt that the
        # program sent (its answer).
        lines = [ln.strip() for ln in m.tx.decode("latin-1").replace("\r", "").split("\n")]
        # (Its first row: a line longer than the terminal's 80 columns
        # wraps.)
        steps.append({"expect_text": [ln for ln in lines if len(ln) > 2][-1][:80].rstrip()})
    return {"name": f"runs {name}", "script": {"steps": steps}}


def echo_race_check(data=None):
    """On the model: echo's ring loses no byte when the UART interrupt
    comes at any tick while the main loop takes a byte out of it. "A" is
    typed; then 63 "B", "Z" and Enter come in at each tick of the next
    400, one run each. The ring (64) fills with "AB...B" and Z waits in
    the UART; the line holds 64, so every run must answer "A" and 63 "B"
    exactly once. (A ring index stored before its byte was read let the
    interrupt refill the slot: the line began with "Z".)"""
    import copy
    data = image("echo") if data is None else data
    m = rv32os.Machine(data)
    while b"> " not in m.tx:
        m.step()
    start = m.tick + 10
    m.type_text(start, b"A")
    while m.tick < start:
        m.step()
    want = b"you typed: A" + b"B" * 63 + b" ("
    for d in range(400):
        run = copy.deepcopy(m)
        run.type_text(start + d, b"B" * 63 + b"Z\r")
        while run.tick < start + d + 40000 and not run.tx.endswith(b"interrupts)\r\n> "):
            run.step()
        answers = run.tx.count(b"you typed: ")
        if answers != 1 or want not in run.tx:
            raise SystemExit(f"echo lost a byte with the interrupt at tick {d} after A:\n"
                             + run.tx.decode("latin-1"))


def main():
    args = sys.argv[1:]
    rom = os.path.join(SW, "echo.bin")
    if "--rom" in args:
        rom = args[args.index("--rom") + 1]
        rom = None if rom == "none" else rom
    os.makedirs(BUILD, exist_ok=True)
    echo_race_check()
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    for gen in ("cpu", "computer"):
        with open(os.path.join(BUILD, gen + ".json"), "w") as f:
            subprocess.run([sys.executable, os.path.join(HERE, gen + ".py")], stdout=f, check=True, env=env)
    tests = [program_test("hand-interrupts"), program_test("hand-illegal"), program_test("rv32mi-csr"),
             program_test("rv32mi-ma_fetch"), program_test("rv32mi-zicntr"), program_test("rv32um-div"),
             program_test("hand-external", irq=[(300, 1), (420, 0)]),
             # The third line is longer than echo's ring (64): it waits in the
             # UART's queue, and comes in as the ring empties.
             program_test("echo", typed=[(20000, "hello world\r"), (60000, "abc\x7fd\r"),
                                         (90000, "0123456789" * 7 + "\r")], ticks=160000)]
    with open(os.path.join(BUILD, "tests.json"), "w") as f:
        json.dump({"edits": [{"circuit": "main", "ops": [{"tests": tests}]}]}, f)

    shutil.rmtree(DATA, ignore_errors=True)
    os.makedirs(DATA)
    with mcp.Server(data_dir=DATA) as gq:
        print(gq.call("workspace", action="new", name=NAME, discard=True))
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
