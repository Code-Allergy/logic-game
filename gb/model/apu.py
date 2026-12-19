#!/usr/bin/env python3
"""A reference model of the Game Boy's (DMG) sound hardware, the model the
RTL of `gb_apu` (gb/rtl/gb.v) is checked against (gb/gen/apu_tests.py).

    python3 gb/model/apu.py        # a short self-check

It is written to be read next to the Verilog: the same registers, the same
order of events. One call of `Apu.mcycle` is one M-cycle (four dots): the
CPU's access and the channels' clocks. The wave channel steps twice per
M-cycle (every two dots), so `mcycle` does two half cycles (`half`), and
its output can change between M-cycles' ends.

Sources: the Pan Docs sound chapter, the gbdev wiki "Gameboy sound
hardware", blargg's `dmg_sound` (the behaviours its twelve programs test),
and what SameBoy does where those leave a choice. DMG only: the length
counters survive a power-off and are writable while off, wave RAM is
reachable while the wave channel plays only on the dot it reads it, and
the retrigger of a playing wave channel corrupts wave RAM.

Output: `left`, `right`, the mix of the four channels' DACs as signed
integers, in units of 1/15 of a DAC's swing times the master volume
(1..8): a channel at full scale with volume 7 gives 15 * 8 = 120, four of
them 480. A channel whose DAC is off adds nothing; one whose DAC is on
but whose channel is off sits at -15 (the DAC's lowest level).
"""

import sys

DUTY = (0b00000001, 0b10000001, 0b10000111, 0b01111110)
# What reads of $FF10..$FF26 are ORed with, by address - $FF10.
READ_MASK = (0x80, 0x3F, 0x00, 0xFF, 0xBF,
             0xFF, 0x3F, 0x00, 0xFF, 0xBF,
             0x7F, 0xFF, 0x9F, 0xFF, 0xBF,
             0xFF, 0xFF, 0x00, 0x00, 0xBF,
             0x00, 0x00, 0x70)
NOISE_DIVISOR = (2, 4, 8, 12, 16, 20, 24, 28)    # M-cycles (r = 0 is half of 1)

# How the wave channel's timing is set. Both are what blargg's wave tests
# (09, 10, 12) fix: the delay in half cycles between a trigger and the
# first sample, and whether an access is let through when the sample was
# read on this half cycle (the one the access falls on).
WAVE_TRIGGER_DELAY = 3
# After power-on of the APU the frame sequencer's next step is 0.
FS_START = 0


def fs_edge(cnt, w_div):
    """The frame sequencer's clock in one M-cycle: DIV's bit 4 (bit 10 of
    the 14-bit M-cycle counter `cnt`) falling. The M-cycle is "tick, then
    the CPU's access" (gb_timer): the tick takes the counter to `cnt + 1`,
    a write to DIV then clears it, so the write is an edge only if the tick
    left bit 10 up."""
    after_tick = (cnt + 1) & 0x3FFF
    by_tick = (cnt >> 10 & 1) and not after_tick >> 10 & 1
    by_write = w_div and after_tick >> 10 & 1
    return int(bool(by_tick or by_write))


class Div:
    """gb_timer's M-cycle counter, as far as the frame sequencer sees it."""

    def __init__(self):
        self.cnt = 0

    def step(self, w_div=False):
        edge = fs_edge(self.cnt, w_div)
        self.cnt = 0 if w_div else (self.cnt + 1) & 0x3FFF
        return edge


class Pulse:
    def __init__(self, sweep):
        self.sweep = sweep
        self.reset_regs()
        self.length = 0               # kept across a power-off (DMG)
        self.on = False

    def reset_regs(self):
        self.nr0 = self.nr1 = self.nr2 = self.nr3 = self.nr4 = 0
        self.on = False
        self.timer = 0
        self.pos = 0
        self.vol = 0
        self.env_timer = 0
        self.shadow = 0
        self.sw_timer = 0
        self.sw_on = False
        self.neg_used = False

    @property
    def freq(self):
        return self.nr3 | (self.nr4 & 7) << 8

    @property
    def dac(self):
        return self.nr2 & 0xF8 != 0

    @property
    def len_en(self):
        return self.nr4 & 0x40 != 0

    def out(self):
        return self.vol if self.on and DUTY[self.nr1 >> 6] >> (7 - self.pos) & 1 else 0

    def step(self):
        if self.on:
            self.timer -= 1
            if self.timer <= 0:
                self.timer = 2048 - self.freq
                self.pos = (self.pos + 1) & 7

    def clock_length(self):
        if self.len_en and self.length > 0:
            self.length -= 1
            if self.length == 0:
                self.on = False

    def clock_env(self):
        if self.nr2 & 7 == 0 or not self.on:
            return
        self.env_timer -= 1
        if self.env_timer <= 0:
            self.env_timer = self.nr2 & 7 or 8
            if self.nr2 & 8 and self.vol < 15:
                self.vol += 1
            elif not self.nr2 & 8 and self.vol > 0:
                self.vol -= 1

    def calc(self):
        """The next frequency of the sweep; ends the channel on overflow."""
        shift = self.nr0 & 7
        delta = self.shadow >> shift
        if self.nr0 & 8:
            self.neg_used = True
            new = self.shadow - delta
        else:
            new = self.shadow + delta
        if new > 2047:
            self.on = False
        return new

    def clock_sweep(self):
        if not self.sw_on:
            return
        self.sw_timer -= 1
        if self.sw_timer <= 0:
            period = self.nr0 >> 4 & 7
            self.sw_timer = period or 8
            if period:
                new = self.calc()
                if new <= 2047 and self.nr0 & 7:
                    self.shadow = new
                    self.nr3 = new & 0xFF
                    self.nr4 = self.nr4 & ~7 | new >> 8
                    self.calc()

    def trigger(self, next_odd):
        if self.length == 0:
            self.length = 64
            if self.len_en and next_odd:
                self.length = 63
        was_on = self.on
        self.on = self.dac
        self.timer = 2048 - self.freq
        if not was_on:
            self.pos = 0
        self.vol = self.nr2 >> 4
        self.env_timer = self.nr2 & 7 or 8
        if self.sweep:
            self.shadow = self.freq
            period, shift = self.nr0 >> 4 & 7, self.nr0 & 7
            self.sw_timer = period or 8
            self.sw_on = bool(period or shift)
            self.neg_used = False
            if shift:
                self.calc()


class Wave:
    def __init__(self):
        self.ram = [0] * 16
        self.reset_regs()
        self.length = 0

    def reset_regs(self):
        self.nr0 = self.nr1 = self.nr2 = self.nr3 = self.nr4 = 0
        self.on = False
        self.timer = 0
        self.pos = 0
        self.buf = 0
        self.just_read = False

    @property
    def freq(self):
        return self.nr3 | (self.nr4 & 7) << 8

    @property
    def dac(self):
        return self.nr0 & 0x80 != 0

    @property
    def len_en(self):
        return self.nr4 & 0x40 != 0

    def out(self):
        if not self.on:
            return 0
        return self.buf >> (0, 0, 1, 2)[self.nr2 >> 5 & 3] if self.nr2 >> 5 & 3 else 0

    def half(self):
        """One step of the 2 MHz clock."""
        self.just_read = False
        if self.on:
            self.timer -= 1
            if self.timer <= 0:
                self.timer = 2048 - self.freq
                self.pos = (self.pos + 1) & 31
                byte = self.ram[self.pos >> 1]
                self.buf = byte >> 4 if not self.pos & 1 else byte & 15
                self.just_read = True

    def clock_length(self):
        if self.len_en and self.length > 0:
            self.length -= 1
            if self.length == 0:
                self.on = False

    def trigger(self, next_odd):
        if self.on and self.timer == 1:
            # The DMG's retrigger bug, when the next half cycle would read
            # a sample: the byte it reads, or the four bytes around it,
            # overwrite the first ones.
            i = ((self.pos + 1) & 31) >> 1
            if i < 4:
                self.ram[0] = self.ram[i]
            else:
                base = i & ~3
                self.ram[0:4] = self.ram[base:base + 4]
        if self.length == 0:
            self.length = 256
            if self.len_en and next_odd:
                self.length = 255
        self.on = self.dac
        self.timer = 2048 - self.freq + WAVE_TRIGGER_DELAY
        self.pos = 0


class Noise:
    def __init__(self):
        self.reset_regs()
        self.length = 0

    def reset_regs(self):
        self.nr1 = self.nr2 = self.nr3 = self.nr4 = 0
        self.on = False
        self.timer = 0
        self.lfsr = 0x7FFF
        self.vol = 0
        self.env_timer = 0

    @property
    def dac(self):
        return self.nr2 & 0xF8 != 0

    @property
    def len_en(self):
        return self.nr4 & 0x40 != 0

    def period(self):
        return NOISE_DIVISOR[self.nr3 & 7] << (self.nr3 >> 4)

    def out(self):
        return self.vol if self.on and not self.lfsr & 1 else 0

    def step(self):
        if self.on:
            self.timer -= 1
            if self.timer <= 0:
                self.timer = self.period()
                if self.nr3 >> 4 < 14:
                    x = (self.lfsr ^ self.lfsr >> 1) & 1
                    self.lfsr = self.lfsr >> 1 | x << 14
                    if self.nr3 & 8:
                        self.lfsr = self.lfsr & ~(1 << 6) | x << 6

    def clock_length(self):
        if self.len_en and self.length > 0:
            self.length -= 1
            if self.length == 0:
                self.on = False

    clock_env = Pulse.clock_env

    def trigger(self, next_odd):
        if self.length == 0:
            self.length = 64
            if self.len_en and next_odd:
                self.length = 63
        self.on = self.dac
        self.timer = self.period()
        self.lfsr = 0x7FFF
        self.vol = self.nr2 >> 4
        self.env_timer = self.nr2 & 7 or 8


class Apu:
    def __init__(self):
        self.ch1, self.ch2, self.ch3, self.ch4 = Pulse(True), Pulse(False), Wave(), Noise()
        self.nr50 = self.nr51 = 0
        self.power = True
        self.fs = FS_START
        self.div_bit = 0
        self.nr50, self.nr51 = 0x77, 0xF3        # what the boot ROM leaves
        self.out = (0, 0)       # the registered mix (see mcycle)

    # ── Registers ───────────────────────────────────────────────────────
    def read(self, addr):
        if 0xFF30 <= addr <= 0xFF3F:
            if self.ch3.on:
                return self.ch3.ram[self.ch3.pos >> 1] if self.ch3.just_read else 0xFF
            return self.ch3.ram[addr - 0xFF30]
        if not 0xFF10 <= addr <= 0xFF26:
            return 0xFF
        n = addr - 0xFF10
        raw = self._raw(addr)
        if addr == 0xFF26:
            return (self.power << 7 | 0x70 | self.ch4.on << 3 | self.ch3.on << 2
                    | self.ch2.on << 1 | self.ch1.on)
        return raw | READ_MASK[n]

    def _raw(self, addr):
        c1, c2, c3, c4 = self.ch1, self.ch2, self.ch3, self.ch4
        table = {0xFF10: c1.nr0, 0xFF11: c1.nr1, 0xFF12: c1.nr2, 0xFF13: c1.nr3, 0xFF14: c1.nr4,
                 0xFF15: 0xFF, 0xFF16: c2.nr1, 0xFF17: c2.nr2, 0xFF18: c2.nr3, 0xFF19: c2.nr4,
                 0xFF1A: c3.nr0, 0xFF1B: c3.nr1, 0xFF1C: c3.nr2, 0xFF1D: c3.nr3, 0xFF1E: c3.nr4,
                 0xFF1F: 0xFF, 0xFF20: c4.nr1, 0xFF21: c4.nr2, 0xFF22: c4.nr3, 0xFF23: c4.nr4,
                 0xFF24: self.nr50, 0xFF25: self.nr51}
        return table.get(addr, 0xFF)

    @property
    def next_odd(self):
        return bool(self.fs & 1)

    def write(self, addr, v):
        if 0xFF30 <= addr <= 0xFF3F:
            if self.ch3.on:
                if self.ch3.just_read:
                    self.ch3.ram[self.ch3.pos >> 1] = v
            else:
                self.ch3.ram[addr - 0xFF30] = v
            return
        if addr == 0xFF26:
            if v & 0x80 and not self.power:
                self.power = True
                self.fs = FS_START
                self.ch1.pos = self.ch2.pos = 0
            elif not v & 0x80 and self.power:
                self.power_off()
            return
        c1, c2, c3, c4 = self.ch1, self.ch2, self.ch3, self.ch4
        if not self.power:
            # The DMG still takes the lengths.
            if addr == 0xFF11:
                c1.length = 64 - (v & 63)
            elif addr == 0xFF16:
                c2.length = 64 - (v & 63)
            elif addr == 0xFF1B:
                c3.length = 256 - v
            elif addr == 0xFF20:
                c4.length = 64 - (v & 63)
            return
        odd = self.next_odd
        if addr == 0xFF10:
            was_neg = c1.nr0 & 8
            c1.nr0 = v & 0x7F
            if c1.neg_used and was_neg and not v & 8:
                c1.on = False
        elif addr in (0xFF11, 0xFF16):
            c = c1 if addr == 0xFF11 else c2
            c.nr1 = v
            c.length = 64 - (v & 63)
        elif addr in (0xFF12, 0xFF17):
            c = c1 if addr == 0xFF12 else c2
            c.nr2 = v
            if not c.dac:
                c.on = False
        elif addr in (0xFF13, 0xFF18):
            (c1 if addr == 0xFF13 else c2).nr3 = v
        elif addr in (0xFF14, 0xFF19):
            c = c1 if addr == 0xFF14 else c2
            self._nr4(c, v, odd, 64)
        elif addr == 0xFF1A:
            c3.nr0 = v & 0x80
            if not v & 0x80:
                c3.on = False
        elif addr == 0xFF1B:
            c3.nr1 = v
            c3.length = 256 - v
        elif addr == 0xFF1C:
            c3.nr2 = v & 0x60
        elif addr == 0xFF1D:
            c3.nr3 = v
        elif addr == 0xFF1E:
            self._nr4(c3, v, odd, 256)
        elif addr == 0xFF20:
            c4.nr1 = v & 63
            c4.length = 64 - (v & 63)
        elif addr == 0xFF21:
            c4.nr2 = v
            if not c4.dac:
                c4.on = False
        elif addr == 0xFF22:
            c4.nr3 = v
        elif addr == 0xFF23:
            self._nr4(c4, v, odd, 64)
        elif addr == 0xFF24:
            self.nr50 = v
        elif addr == 0xFF25:
            self.nr51 = v

    def _nr4(self, c, v, odd, full):
        was = c.len_en
        c.nr4 = v & 0x47 if c is not self.ch4 else v & 0x40
        if not was and c.len_en and odd and c.length > 0:
            # The length counter is clocked again when it is switched on
            # while the next step would not.
            c.length -= 1
            if c.length == 0 and not v & 0x80:
                c.on = False
        if v & 0x80:
            c.trigger(odd)

    def power_off(self):
        self.power = False
        for c in (self.ch1, self.ch2, self.ch3, self.ch4):
            length = c.length
            c.reset_regs()
            c.length = length
        self.nr50 = self.nr51 = 0

    # ── Time ────────────────────────────────────────────────────────────
    def frame_step(self):
        step = self.fs
        self.fs = (self.fs + 1) & 7
        if step & 1 == 0:
            for c in (self.ch1, self.ch2, self.ch3, self.ch4):
                c.clock_length()
        if step in (2, 6):
            self.ch1.clock_sweep()
        if step == 7:
            for c in (self.ch1, self.ch2, self.ch4):
                c.clock_env()

    def mcycle(self, access=None, div_edge=False):
        """One M-cycle. `access` is None, ("w", addr, value) or ("r", addr);
        `div_edge` is the falling edge of DIV bit 4 (the frame sequencer's
        clock). Returns what a read gave.

        A register read sees the state before this M-cycle's clocks; a
        wave RAM read and every write see it after them (the wave channel's
        second half cycle falls on the access)."""
        result = None
        wave_read = access and access[0] == "r" and 0xFF30 <= access[1] <= 0xFF3F
        if access and access[0] == "r" and not wave_read:
            result = self.read(access[1])
        if self.power:
            self.ch3.half()          # the half cycle in the middle
        # The registers that hold the mix are loaded on this half cycle and
        # on the access's with what the channels show just before: after
        # this M-cycle the mix is that of the state after the middle half
        # cycle (before the access's own clocks and the access).
        self.out = self.mix()
        if self.power:
            self.ch3.half()          # the one the access falls on
            if div_edge:
                self.frame_step()
            self.ch1.step()
            self.ch2.step()
            self.ch4.step()
        if access:
            if access[0] == "w":
                self.write(access[1], access[2])
            elif wave_read:
                result = self.read(access[1])
        return result

    def mix(self):
        def dac(c, level):
            return (2 * level - 15) if c.dac else 0
        outs = (dac(self.ch1, self.ch1.out()), dac(self.ch2, self.ch2.out()),
                dac(self.ch3, self.ch3.out()), dac(self.ch4, self.ch4.out()))
        if not self.power:
            return 0, 0
        left = sum(o for k, o in enumerate(outs) if self.nr51 >> (4 + k) & 1)
        right = sum(o for k, o in enumerate(outs) if self.nr51 >> k & 1)
        return left * ((self.nr50 >> 4 & 7) + 1), right * ((self.nr50 & 7) + 1)


def _selfcheck():
    a = Apu()
    # A pulse at the highest pitch: its duty step moves every 2048-2047 = 1 M-cycle.
    a.write(0xFF26, 0x80)
    a.write(0xFF12, 0xF0)
    a.write(0xFF13, 0xFF)
    a.write(0xFF14, 0x87)
    seen = set()
    for _ in range(32):
        a.mcycle()
        seen.add(a.mix())
    assert len(seen) > 1, seen
    assert a.read(0xFF26) & 1
    # Length 1 ends the channel at the next length clock.
    b = Apu()
    b.write(0xFF12, 0xF0)
    b.write(0xFF11, 0x3F)
    b.write(0xFF14, 0xC0)
    assert b.read(0xFF26) & 1
    b.mcycle(div_edge=True)          # step 0: length clock
    assert not b.read(0xFF26) & 1
    # DIV: the tick-then-access order, the cases a write falls on.
    assert fs_edge(1023, 1) == 1          # the tick raises bit 10, the write drops it
    assert fs_edge(1023, 0) == 0
    assert fs_edge(2047, 0) == 1          # the tick drops it
    assert fs_edge(2047, 1) == 1
    assert fs_edge(1500, 1) == 1
    assert fs_edge(100, 1) == 0
    print("apu model: ok")


if __name__ == "__main__":
    _selfcheck()
    sys.exit(0)
