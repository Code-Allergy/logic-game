#!/usr/bin/env python3
"""Stored tests of the `gb_apu` chip (through the bench `tb_apu`): random
register traffic, with the frame sequencer's clock pulsed at random, run
through the Python model (gb/model/apu.py) and the RTL, and compared.

    python3 gb/gen/apu_tests.py        # prints a summary

`console.py` adds `tb_apu` and these tests to the build. Each scenario is a
list of M-cycles (four ticks of the bench's own clock enable); a step is
one M-cycle with an access, or a run of idle ones, and carries what the
model says the outputs are at its end: the mix (`left`, `right`) and, for
a read, the byte read (`q`).
"""

import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "model"))
import apu  # noqa: E402

# (address, weight): what the traffic writes to.
WRITES = ([(0xFF10, 3), (0xFF11, 3), (0xFF12, 4), (0xFF13, 4), (0xFF14, 4),
           (0xFF16, 3), (0xFF17, 4), (0xFF18, 4), (0xFF19, 4),
           (0xFF1A, 3), (0xFF1B, 2), (0xFF1C, 3), (0xFF1D, 4), (0xFF1E, 4),
           (0xFF20, 3), (0xFF21, 4), (0xFF22, 4), (0xFF23, 3),
           (0xFF24, 2), (0xFF25, 3), (0xFF26, 1)]
          + [(0xFF30 + i, 1) for i in range(16)])
READS = [0xFF10 + i for i in range(0x17)] + [0xFF27, 0xFF30]


def pick(rng, table):
    total = sum(w for _, w in table)
    x = rng.randrange(total)
    for item, w in table:
        x -= w
        if x < 0:
            return item


def value(rng, addr):
    r = rng.random()
    v = rng.getrandbits(8)
    if addr in (0xFF14, 0xFF19, 0xFF1E, 0xFF23):
        v = v | 7 if rng.random() < 0.7 else v
        return v | 0x80 if r < 0.2 else v & 0x7F
    if addr in (0xFF12, 0xFF17, 0xFF21):
        return v if r < 0.7 else rng.choice((0xF0, 0xF3, 0xA9, 0x08, 0x00))
    if addr in (0xFF1A,):
        return 0x80 if r < 0.7 else 0
    if addr == 0xFF26:
        return 0x80 if r < 0.8 else 0
    if addr == 0xFF25:
        return 0xFF if r < 0.5 else v
    if addr == 0xFF13 or addr == 0xFF18 or addr == 0xFF1D:
        return v if r < 0.5 else 0xF0 | (v & 15)       # high pitches: the duty steps move often
    if addr == 0xFF1C:
        return rng.choice((0x20, 0x40, 0x60, 0x20, v))
    if addr == 0xFF22:
        return (v & 0x0F) | rng.choice((0, 0, 1, 2)) << 4
    if addr in (0xFF10,):
        return v & 0x7F if r < 0.5 else rng.choice((0x00, 0x11, 0x21, 0x19, 0x77))
    return v


def scenario(seed, cycles, calm=False):
    """The steps of one scenario, run through the model."""
    rng = random.Random(seed)
    m = apu.Apu()
    steps = [{"set": {"res": 1, "we": 0, "fs_edge": 0, "a": 0, "d": 0}, "ticks": 8},
             {"set": {"res": 0}, "ticks": 4}]
    until_edge = rng.randrange(8, 60)
    idle = 0
    mask = 0x3FF
    # Every channel playing something that moves quickly, then the traffic.
    start = [(0xFF26, 0x80), (0xFF24, 0x77), (0xFF25, 0xFF),
             (0xFF12, 0xF1), (0xFF11, 0x80), (0xFF13, 0xF8), (0xFF14, 0x87),
             (0xFF17, 0xA2), (0xFF16, 0x40), (0xFF18, 0xE0), (0xFF19, 0x87),
             (0xFF1A, 0x80), (0xFF1C, 0x20), (0xFF1D, 0xFC), (0xFF1E, 0x87),
             (0xFF21, 0xF1), (0xFF22, 0x13), (0xFF23, 0x80)]
    start += [(0xFF30 + i, rng.getrandbits(8)) for i in range(16)]
    for addr, v in start:
        m.mcycle(("w", addr, v))
        left, right = m.mix()
        steps.append({"set": {"we": 1, "a": addr & 0xFF, "d": v, "fs_edge": 0}, "ticks": 4,
                      "expect": {"left": left & mask, "right": right & mask}})

    def flush():
        nonlocal idle
        if idle:
            left, right = m.mix()
            steps.append({"set": {"we": 0, "fs_edge": 0}, "ticks": 4 * idle,
                          "expect": {"left": left & mask, "right": right & mask}})
            idle = 0

    for _ in range(cycles):
        until_edge -= 1
        edge = until_edge <= 0
        if edge:
            until_edge = rng.randrange(8, 60)
        r = rng.random()
        if not edge and r < 0.72:
            m.mcycle()
            idle += 1
            if idle >= 5:
                flush()
            continue
        flush()
        if not edge and r < 0.88:
            addr = pick(rng, WRITES)
            if calm and addr == 0xFF26:
                addr = 0xFF25
            v = value(rng, addr)
            if calm and addr in (0xFF12, 0xFF17, 0xFF21):
                v = rng.choice((0xF1, 0xF3, 0x91, 0xB9, 0x59, 0x39, 0xE9))
            if calm and addr == 0xFF1A:
                v = 0x80
            m.mcycle(("w", addr, v))
            left, right = m.mix()
            steps.append({"set": {"we": 1, "a": addr & 0xFF, "d": v, "fs_edge": 0}, "ticks": 4,
                          "expect": {"left": left & mask, "right": right & mask}})
        elif not edge:
            addr = rng.choice(READS)
            m.mcycle()
            # The bench shows `q` combinationally on the bus address: it is
            # the registers' value after this M-cycle's clocks. (Wave RAM
            # reads are the ROM tests' business.)
            if 0xFF30 <= addr <= 0xFF3F and m.ch3.on:
                addr = 0xFF27
            q = m.read(addr)
            steps.append({"set": {"we": 0, "a": addr & 0xFF, "fs_edge": 0}, "ticks": 4,
                          "expect": {"q": q}})
        else:
            m.mcycle(div_edge=True)
            left, right = m.mix()
            steps.append({"set": {"we": 0, "fs_edge": 1}, "ticks": 4,
                          "expect": {"left": left & mask, "right": right & mask}})
    flush()
    return steps


def tests():
    return [{"name": f"random traffic {seed}", "sequence": {"steps": scenario(seed, cycles, calm)}}
            for seed, cycles, calm in ((1, 2500, False), (2, 2500, False), (3, 2500, True),
                                   (4, 2500, True), (5, 2500, True), (6, 2500, False))]


if __name__ == "__main__":
    for t in tests():
        steps = t["sequence"]["steps"]
        print(t["name"], len(steps), "steps")
