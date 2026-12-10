#!/usr/bin/env python3
"""Run a ROM that only prints on the screen (blargg's DMA tests) on the model
and on the console, and compare what they print.

    python3 nes/model/screen_check.py ROM [--cycles N] [--workspace DIR] [--show]

The model (`nesrun.py`) runs `N` CPU cycles (default 8 million, about 1.5
seconds of NES time); the console, simulated through `target/release/
gatequest-mcp`, runs the same number of cycles and the text in its nametable
RAM (`vram`, the tiles being ASCII in blargg's character set) is compared with
the model's. The text of a test that gives a verdict ends in "Passed" or
"Failed"; the ones that print only a CRC (`dma_2007_read`, `double_2007_read`)
have to be compared with the CRC on the test's page, or between the model and
the console, as here. NROM ROMs only.
"""

import argparse
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import nesrun  # noqa: E402
from apu_check import Mcp, ROOT  # noqa: E402


def console_text(rom_path, cycles, data):
    rom = open(rom_path, "rb").read()
    prg = rom[4] * 16384
    srv = Mcp(data)
    srv.call("workspace", {"action": "open", "name": "nes"})
    steps = [{"set": {"reset": 0, "vertical": rom[6] & 1}},
             {"load": {"part": "cart/prg_rom", "file": os.path.abspath(rom_path), "skip": 16, "length": prg, "at": 0}}]
    if prg == 16384:
        steps.append({"load": {"part": "cart/prg_rom", "file": os.path.abspath(rom_path), "skip": 16, "length": prg, "at": 16384}})
    if rom[5]:
        steps.append({"load": {"part": "cart/chr", "file": os.path.abspath(rom_path), "skip": 16 + prg, "length": 8192, "at": 0}})
    steps.append({"ticks": 3 * cycles + 3})
    ram = []
    for lo in range(0, 1024, 256):
        steps.append({"read": [f"vram@{lo:#x}..{lo + 256:#x}"]})
    text = srv.call("run", {"steps": steps, "max_ticks": 3 * cycles + 100})
    # the read results are listed in the answer: one line per memory range
    words = []
    for line in text.splitlines():
        if line.strip().startswith("vram@"):
            words += [int(w, 16) for w in line.split(":", 1)[1].split()]
    return words


def rows_of(words):
    rows = []
    for y in range(30):
        row = words[y * 32:y * 32 + 32]
        rows.append("".join(chr(c) if 32 <= c < 127 else " " for c in row).rstrip())
    while rows and not rows[-1]:
        rows.pop()
    return "\n".join(rows)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rom")
    ap.add_argument("--cycles", type=int, default=8_000_000)
    ap.add_argument("--workspace", default=".gatequest")
    ap.add_argument("--show", action="store_true")
    a = ap.parse_args()
    m = nesrun.Machine(open(a.rom, "rb").read())
    while m.cycle < a.cycles:
        m.cpu.step()
    model = m.screen_text()
    words = console_text(a.rom, a.cycles, a.workspace)
    console = rows_of(words)
    if a.show or model != console:
        print("model:\n" + model + "\nconsole:\n" + console)
    if model != console:
        print("FAILED: the text differs")
        return 1
    expect = os.path.join(ROOT, "nes/tests/screen", os.path.splitext(os.path.basename(a.rom))[0] + ".txt")
    if os.path.exists(expect):
        with open(expect) as f:
            want = f.read().rstrip("\n")
        if want != console:
            print("FAILED: the console's text differs from " + expect + ":\n" + want)
            return 1
        print(f"PASSED: the console prints {expect} ({len(console.splitlines())} rows), as the model does")
    else:
        print(f"PASSED: model and console print the same ({len(model.splitlines())} rows)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
