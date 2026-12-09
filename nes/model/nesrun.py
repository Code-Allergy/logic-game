#!/usr/bin/env python3
"""Run an NROM test ROM on the model CPU (`cpu.py`) and the model APU
(`apu.py`), with the rest of the console stubbed: 2 KiB of RAM, 8 KiB of
PRG RAM at $6000, a PPU that is only a vertical-blank flag in $2002, and the
controller ports reading 0. It reports through blargg's protocol ($6000: $80
running, else the result; $6001-3 the signature; the text from $6004).

    python3 nes/model/nesrun.py nes/roms/apu_test/rom_singles/1-len_ctr.nes
    python3 nes/model/nesrun.py ROM --trace out.json   # the APU register writes

The model runs about 100 000 cycles a second, so a ROM that takes a few
seconds of NES time takes a minute or so here.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from apu import Apu  # noqa: E402
from cpu import Cpu  # noqa: E402

FRAME = 29781            # CPU cycles per video frame (29780.5)
VBL_LEN = 2273           # cycles the vertical-blank flag stays set


class Machine:
    def __init__(self, rom):
        prg = rom[4] * 16384
        self.prg = rom[16:16 + prg]
        self.ram = bytearray(0x800)
        self.wram = bytearray(0x2000)
        self.apu = Apu()
        # The console's power-on: the reset holds for the first CPU-clock
        # tick (the APU is reset in it), so the APU is one cycle old at the
        # CPU's cycle 0, the first of its reset sequence.
        self.apu.reset()
        self.apu.cycles = 1
        self.writes = []          # (cycle, addr, data) of writes to $4000-$4017
        self.vbl = False
        self.open_bus = 0
        self.cycle = 0
        self.record_mix = False   # keep `events`: (cycle, mixer value) changes
        self.events = []
        self._mix = 0
        self.cpu = Cpu(self.read, self.write)
        self.cpu.on_cycle = self.start_cycle
        self.cpu.reset()

    def start_cycle(self, cpu):
        # The CPU samples the interrupt line as it stood when the cycle began.
        cpu.irq = bool(self.apu.irq)
        t = self.cycle % FRAME
        if t == 0:
            self.vbl = True
        elif t == VBL_LEN:
            self.vbl = False

    def read(self, a):
        v = self.open_bus
        apu_read = None
        if a < 0x2000:
            v = self.ram[a & 0x7FF]
        elif a < 0x4000:
            if a & 7 == 2:
                v = (0x80 if self.vbl else 0) | (self.open_bus & 0x1F)
                self.vbl = False
        elif a == 0x4015:
            apu_read = a
            v = self.apu.status() | (self.open_bus & 0x20)
        elif 0x6000 <= a < 0x8000:
            v = self.wram[a - 0x6000]
        elif a >= 0x8000:
            v = self.prg[(a - 0x8000) % len(self.prg)]
        if apu_read is None:
            self.open_bus = v      # a $4015 read does not drive the data bus
        self._apu(None, apu_read)
        return v

    def write(self, a, d):
        self.open_bus = d
        w = None
        if a < 0x2000:
            self.ram[a & 0x7FF] = d
        elif 0x4000 <= a <= 0x4017 and a not in (0x4014, 0x4016):
            self.writes.append((self.cycle, a, d))
            w = (a, d)
        elif 0x6000 <= a < 0x8000:
            self.wram[a - 0x6000] = d
        self._apu(w, None)

    def _apu(self, w, r):
        self.apu.cycle(w, r)
        if self.record_mix and self.apu.out != self._mix:
            self._mix = self.apu.out
            self.events.append((self.cycle, self._mix))
        self.cycle += 1


def run(path, max_cycles=60_000_000):
    m = Machine(open(path, "rb").read())
    while m.cycle < max_cycles:
        m.cpu.step()
        if bytes(m.wram[1:4]) == b"\xDE\xB0\x61" and m.wram[0] != 0x80:
            break
    text = bytes(m.wram[4:]).split(b"\0")[0].decode("latin1")
    done = bytes(m.wram[1:4]) == b"\xDE\xB0\x61" and m.wram[0] != 0x80
    return (m.wram[0] if done else None), text, m


if __name__ == "__main__":
    path = sys.argv[1]
    st, text, m = run(path)
    print(f"{os.path.basename(path)}: status {st} after {m.cycle} cycles")
    print(text)
    if "--trace" in sys.argv:
        json.dump(m.writes, open(sys.argv[sys.argv.index("--trace") + 1], "w"))
    sys.exit(0 if st == 0 else 1)
