#!/usr/bin/env python3
"""Run an NROM test ROM on the model CPU (`cpu.py`) and the model APU
(`apu.py`), with the rest of the console stubbed: 2 KiB of RAM, 8 KiB of
PRG RAM at $6000, a PPU that is only a vertical-blank flag in $2002, and the
controller ports reading 0. It reports through blargg's protocol ($6000: $80
running, else the result; $6001-3 the signature; the text from $6004).

    python3 nes/model/nesrun.py nes/roms/apu_test/rom_singles/1-len_ctr.nes
    python3 nes/model/nesrun.py ROM --trace out.json   # the APU register writes
    python3 nes/model/nesrun.py ROM --screen 8000000   # for ROMs that only print on screen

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
    """The console around the model CPU and APU: RAM, PRG, a PPU that is a
    vertical-blank flag and a nametable writer (`screen_text`), and the DMA
    unit: OAM DMA ($4014) and the DMC's sample fetches steal CPU cycles by
    the rules of the 2A03 (nesdev "DMA"): the CPU is halted at its next read
    cycle (a halt cycle that repeats the read), a DMC fetch takes a dummy
    cycle and an alignment cycle before its read (a "get" cycle, the CPU
    cycles with an even APU cycle count, i.e. odd machine cycle numbers), OAM DMA reads on get cycles and writes on
    put cycles and DMC fetches take over its get cycles. Dummy and alignment
    cycles repeat the CPU's read (side effects included) except on
    $4016/$4017, where only the halt cycle does."""

    def __init__(self, rom):
        prg = rom[4] * 16384
        self.prg = rom[16:16 + prg]
        self.ram = bytearray(0x800)
        self.wram = bytearray(0x2000)
        chr_rom = rom[16 + prg:16 + prg + 0x2000]
        self.chr = bytearray(chr_rom) if chr_rom else bytearray(0x2000)
        self.chr_ram = not chr_rom
        self.vertical = rom[6] & 1          # nametable mirroring
        self.nt = bytearray(0x800)          # nametable RAM
        self.pal = bytearray(32)
        self.oam = bytearray(256)
        self.oam_addr = 0
        self.pad_strobe = 0
        self.pad_reads = 0              # reads of $4016 since the strobe fell
        self.ppu_addr = 0
        self.ppu_latch = 0
        self.ppu_buf = 0
        self.ppu_inc = 1
        self.apu = Apu()
        # The console's power-on: the reset holds for the first CPU-clock
        # tick (the APU is reset in it), so the APU is one cycle old at the
        # CPU's cycle 0, the first of its reset sequence.
        self.apu.reset()
        self.apu.cycles = 1
        self.writes = []          # (cycle, addr, data) of writes to $4000-$4017
        self.vbl = True
        self.open_bus = 0
        self.cycle = 0            # CPU cycles completed
        self.record_mix = False   # keep `events`: (cycle, mixer value) changes
        self.events = []
        self._mix = 0
        # DMA state
        self.need_halt = False
        self.need_dummy = False
        self.dmc_running = False
        self.abort_dmc = False
        self.sprite_dma = False
        self.sprite_page = 0
        self.cpu = Cpu(self.read, self.write)
        self.cpu.reset()

    # ── one CPU cycle's bookkeeping ─────────────────────────────────────
    def _tick(self, w=None, r=None):
        # The CPU samples the interrupt line as it stood when the cycle began
        # (before the APU's update in this cycle), as the circuit does.
        self.cpu.irq = bool(self.apu.irq)
        self.apu.cycle(w, r)
        d = self.apu.dmc
        if d.want_dma:
            d.want_dma = False
            self.dmc_running = self.need_dummy = self.need_halt = True
        if d.stop_dma:
            d.stop_dma = False
            if self.dmc_running:
                if self.need_halt:
                    self.dmc_running = self.need_dummy = self.need_halt = False
                else:
                    self.abort_dmc = True
        if self.record_mix and self.apu.out != self._mix:
            self._mix = self.apu.out
            self.events.append((self.cycle, self._mix))
        self.cycle += 1
        # the next cycle's frame vertical blank
        t = self.cycle % FRAME
        if t == 0:
            self.vbl = True
        elif t == VBL_LEN:
            self.vbl = False

    # ── the PPU's memory and registers (no rendering: only what the tests read back) ──
    def _nt_index(self, a):
        a &= 0xFFF
        if self.vertical:
            return a & 0x7FF
        return (a & 0x3FF) | (a >> 1 & 0x400)

    def _vram_read(self, a):
        a &= 0x3FFF
        if a < 0x2000:
            return self.chr[a]
        if a < 0x3F00:
            return self.nt[self._nt_index(a)]
        return self.pal[(a & 0x1F) & ~0x10 if a & 3 == 0 else a & 0x1F]

    def _vram_write(self, a, d):
        a &= 0x3FFF
        if a < 0x2000:
            if self.chr_ram:
                self.chr[a] = d
        elif a < 0x3F00:
            self.nt[self._nt_index(a)] = d
        else:
            self.pal[(a & 0x1F) & ~0x10 if a & 3 == 0 else a & 0x1F] = d

    def _ppu_write(self, r, d):
        if r == 0:
            self.ppu_inc = 32 if d & 4 else 1
        elif r == 3:
            self.oam_addr = d
        elif r == 4:
            self.oam[self.oam_addr] = d
            self.oam_addr = (self.oam_addr + 1) & 255
        elif r == 6:
            if self.ppu_latch:
                self.ppu_addr = (self.ppu_addr & 0xFF00) | d
            else:
                self.ppu_addr = (d & 0x3F) << 8 | (self.ppu_addr & 0xFF)
            self.ppu_latch ^= 1
        elif r == 5:
            self.ppu_latch ^= 1
        elif r == 7:
            self._vram_write(self.ppu_addr, d)
            self.ppu_addr = (self.ppu_addr + self.ppu_inc) & 0x3FFF

    # ── the bus ─────────────────────────────────────────────────────────
    def _peek(self, a, side_effects=True):
        """The value a read of `a` returns (and the side effects of the read);
        $4015's side effect is the APU's, returned as the second item."""
        v = self.open_bus
        apu_read = None
        if a < 0x2000:
            v = self.ram[a & 0x7FF]
        elif a < 0x4000:
            r = a & 7
            if r == 2:
                v = (0x80 if self.vbl else 0) | (self.open_bus & 0x1F)
                if side_effects:
                    self.vbl = False
                    self.ppu_latch = 0
            elif r == 4:
                v = self.oam[self.oam_addr]
            elif r == 7:
                if self.ppu_addr & 0x3FFF >= 0x3F00:
                    v = self._vram_read(self.ppu_addr)
                    if side_effects:
                        self.ppu_buf = self._vram_read(self.ppu_addr - 0x1000)
                else:
                    v = self.ppu_buf
                    if side_effects:
                        self.ppu_buf = self._vram_read(self.ppu_addr)
                if side_effects:
                    self.ppu_addr = (self.ppu_addr + self.ppu_inc) & 0x3FFF
        elif a == 0x4015:
            apu_read = a
            v = self.apu.status() | (self.open_bus & 0x20)
        elif a == 0x4016:
            # a standard controller with nothing pressed: 8 zeros, then ones
            v = (self.open_bus & 0xE0) | (1 if self.pad_reads >= 8 and not self.pad_strobe else 0)
            if side_effects and not self.pad_strobe and self.pad_reads < 8:
                self.pad_reads += 1
        elif a == 0x4017:
            v = self.open_bus & 0xE0
        elif 0x6000 <= a < 0x8000:
            v = self.wram[a - 0x6000]
        elif a >= 0x8000:
            v = self.prg[(a - 0x8000) % len(self.prg)]
        return v, apu_read

    def _read_cycle(self, a):
        v, apu_read = self._peek(a)
        if apu_read is None:
            self.open_bus = v      # a $4015 read does not drive the data bus
        self._tick(None, apu_read)
        return v

    def read(self, a):
        if self.need_halt:
            self._dma(a)
        return self._read_cycle(a)

    def write(self, a, d):
        self.open_bus = d
        w = None
        if a < 0x2000:
            self.ram[a & 0x7FF] = d
        elif a < 0x4000:
            self._ppu_write(a & 7, d)
        elif a == 0x4014:
            self.sprite_dma, self.sprite_page, self.need_halt = True, d, True
        elif a == 0x4016:
            if self.pad_strobe and not d & 1:
                self.pad_reads = 0
            self.pad_strobe = d & 1
        elif 0x4000 <= a <= 0x4017:
            self.writes.append((self.cycle, a, d))
            w = (a, d)
        elif 0x6000 <= a < 0x8000:
            self.wram[a - 0x6000] = d
        self._tick(w, None)

    # ── DMA ─────────────────────────────────────────────────────────────
    def _dma(self, read_addr):
        """Run the pending DMA, at a CPU read of `read_addr` (the halt cycle)."""
        quiet = read_addr in (0x4016, 0x4017)       # NES: repeated reads leave the pad alone
        internal = read_addr & 0xFFE0 == 0x4000      # the halted read was of an internal register
        prev = read_addr
        # the DMC's own read of the same register hides the halt cycle's from the pad
        skip_first = (internal and self.dmc_running and quiet
                      and self.apu.dmc.cur_addr & 0x1F == read_addr & 0x1F)
        self.need_halt = False
        if (self.abort_dmc and quiet) or skip_first:
            self._tick()
        else:
            self._read_cycle(read_addr)
        if self.abort_dmc:
            self.dmc_running = self.abort_dmc = False
            if not self.sprite_dma:
                self.need_dummy = False
                return
        counter, src, value = 0, 0, 0

        def process():
            if self.abort_dmc:
                self.dmc_running = self.abort_dmc = self.need_dummy = self.need_halt = False
            elif self.need_halt:
                self.need_halt = False
            elif self.need_dummy:
                self.need_dummy = False

        def dummy_read():
            if quiet:
                self._tick()
            else:
                self._read_cycle(read_addr)

        while self.dmc_running or self.sprite_dma:
            get = self.apu.cycles & 1 == 0
            if get:
                if self.dmc_running and not self.need_halt and not self.need_dummy:
                    process()
                    v, r = self._dma_read(self.apu.dmc.cur_addr, internal, prev)
                    prev = r
                    if r != 0x4015:
                        self.open_bus = v       # the latch follows the DMA's bus cycles too
                    self._tick(None, 0x4015 if r == 0x4015 else None)
                    self.dmc_running = self.abort_dmc = False
                    self.apu.dmc.fetched(v)
                elif self.sprite_dma:
                    process()
                    value, r = self._dma_read(self.sprite_page << 8 | src, internal, prev)
                    prev = r
                    if r != 0x4015:
                        self.open_bus = value
                    self._tick(None, 0x4015 if r == 0x4015 else None)
                    src += 1
                    counter += 1
                else:
                    process()
                    dummy_read()
            else:
                if self.sprite_dma and counter & 1:
                    process()
                    self.open_bus = value
                    self._ppu_write(4, value)       # the write to $2004
                    self._tick()
                    counter += 1
                    if counter == 0x200:
                        self.sprite_dma = False
                else:
                    process()
                    dummy_read()

    def _dma_read(self, addr, internal, prev):
        """A read by the DMA unit. When the CPU was halted on a read of $4000-$401F
        the unit's read also reaches the internal registers at the same low
        address (a 2A03 quirk): $4015 is read (clearing the frame IRQ flag), a
        pad register is read unless the last read was of it too, and the value
        is merged with the external one. Returns (value, the internal address
        read or the address)."""
        if not internal:
            if 0x4000 <= addr <= 0x401F:
                return self.open_bus, addr
            return self._peek(addr)[0], addr
        ia = 0x4000 | addr & 0x1F
        if ia == 0x4015:
            v = self.apu.status() | (self.open_bus & 0x20)
            if ia != addr:
                self._peek(addr)
            return v, 0x4015
        if ia in (0x4016, 0x4017):
            if prev == ia:
                v = self.open_bus
            else:
                v = self._peek(ia)[0]
            if ia != addr:
                ext = self._peek(addr)[0]
                v = (ext & 0xE0) | (v & ext & 0x1F)
            return v, ia
        return self._peek(addr)[0], ia

    def screen_text(self):
        """The nametable as text, one line per row (blargg's tests print tiles
        numbered as ASCII)."""
        rows = []
        for y in range(30):
            row = bytes(self._vram_read(0x2000 + y * 32 + x) for x in range(32))
            rows.append("".join(chr(c) if 32 <= c < 127 else " " for c in row).rstrip())
        while rows and not rows[-1]:
            rows.pop()
        return "\n".join(rows)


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
    if "--screen" in sys.argv:
        # for ROMs that only print on screen: run so many cycles, show the nametable
        m = Machine(open(path, "rb").read())
        n = int(sys.argv[sys.argv.index("--screen") + 1])
        while m.cycle < n:
            m.cpu.step()
        print(m.screen_text())
        sys.exit(0)
    st, text, m = run(path)
    print(f"{os.path.basename(path)}: status {st} after {m.cycle} cycles")
    print(text)
    if "--trace" in sys.argv:
        json.dump(m.writes, open(sys.argv[sys.argv.index("--trace") + 1], "w"))
    sys.exit(0 if st == 0 else 1)
