#!/usr/bin/env python3
"""Directed tests of the APU model (python3 -m unittest), and a check that
the tables in `nes/rtl/apu_ref.v` are the model's.

The model itself is checked against hardware behaviour by blargg's
`apu_test` singles 1 to 6 (`nesrun.py`), and the circuit against the model
by `apu_check.py`; these pin the documented numbers (nesdev wiki, "APU
Frame Counter", "APU Pulse", "APU Length Counter", "APU Mixer") so a change
to the model cannot silently move them.
"""

import os
import re
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import apu  # noqa: E402
from apu import Apu  # noqa: E402

VERILOG = os.path.join(HERE, "../rtl/apu_ref.v")


def run(a, cycles, writes=()):
    """Run `cycles` cycles, with writes {cycle: (addr, data)}; return the cycle
    numbers at which the frame IRQ flag was seen set at the end of a cycle."""
    w = dict(writes)
    seen = []
    for c in range(cycles):
        a.cycle(w.get(c))
        if a.irq:
            seen.append(c)
    return seen


class Tables(unittest.TestCase):
    def test_verilog_tables_are_the_models(self):
        with open(VERILOG) as f:
            text = f.read()
        pt = {int(i): int(v) for i, v in re.findall(r"pt\[(\d+)\] = 16'd(\d+);", text)}
        tt = {int(i): int(v) for i, v in re.findall(r"tt\[(\d+)\] = 16'd(\d+);", text)}
        self.assertEqual([pt[i] for i in range(31)], list(apu.PULSE_TABLE))
        self.assertEqual([tt[i] for i in range(203)], list(apu.TND_TABLE))
        lens = {int(i): int(v) for i, v in re.findall(r"tbl\[(\d+)\] = 8'd(\d+);", text)}
        self.assertEqual([lens[i] for i in range(32)], list(apu.LENGTHS))
        np = {int(i): int(v) for i, v in re.findall(r"np\[(\d+)\] = 11'd(\d+);", text)}
        self.assertEqual([np[i] for i in range(16)], [p // 2 - 1 for p in apu.NOISE_PERIODS])

    def test_mixer_range(self):
        self.assertEqual(apu.PULSE_TABLE[0], 0)
        self.assertLess(apu.PULSE_TABLE[30] + apu.TND_TABLE[202], 65536)
        self.assertEqual(apu.PULSE_TABLE[15], round(64000 * 95.52 / (8128 / 15 + 100)))


class Frame(unittest.TestCase):
    def test_four_step_irq_cycles(self):
        # the flag is set in the cycles 29828, 29829 and 29830 of the frame
        a = Apu()
        a.cycle()                     # the console's first cycle after reset: fc = 1
        seen = run(a, 29832)
        first = seen[0]
        self.assertEqual(seen[:3], [first, first + 1, first + 2])
        # 29828 cycles into the frame (the first cycle was the console's second)
        self.assertEqual(first, 29828 - 2)

    def test_inhibit_and_five_step_never_irq(self):
        for v in (0x40, 0x80, 0xC0):
            a = Apu()
            a.cycle((0x4017, v))
            self.assertEqual(run(a, 40000), [], hex(v))

    def test_read_clears_the_flag(self):
        a = Apu()
        run(a, 29900)
        self.assertEqual(a.status() & 0x40, 0x40)
        self.assertEqual(a.cycle(None, 0x4015) & 0x40, 0x40)
        self.assertEqual(a.status() & 0x40, 0)

    def test_write_delay_is_three_or_four_cycles(self):
        # a 5-step write clocks the half-frame unit at the reset: a length
        # counter of 2 (index 3) with halt clear runs out after two clocks
        for first, parity in ((0, 0), (1, 1)):
            a = Apu()
            for _ in range(first):
                a.cycle()
            a.cycle((0x4015, 1))
            a.cycle((0x4003, 3 << 3))
            self.assertEqual(a.status() & 1, 1)
            n = 0
            a.cycle((0x4017, 0x80))
            while a.status() & 1:
                a.cycle()
                n += 1
                self.assertLess(n, 20000)
            # first half clock 2 or 3 cycles after the write cycle, the second at 14913
            self.assertTrue(14900 < n < 14930, n)

    def test_write_on_a_dma_get_cycle_takes_the_longer_delay(self):
        # A write on an even cycle (a get cycle of the DMA unit, `nesrun.py`)
        # resets the sequencer three cycles after it, one on an odd cycle
        # two after: the first frame IRQ is set 29828 cycles after that.
        # blargg's cpu_interrupts_v2/4-irq_and_dma pins which is which (its
        # last rows, `8 +526` and `9 +527`).
        for write, after in ((0, 3), (1, 2), (2, 3), (3, 2)):
            a = Apu()
            self.assertEqual(a.cycles, 0)
            seen = run(a, write + 30000, {write: (0x4017, 0)})
            self.assertEqual(seen[0], write + after + 29828, (write, seen[0]))


class Pulse(unittest.TestCase):
    def play(self, regs, cycles):
        a = Apu()
        a.cycle((0x4015, 3))
        for addr, data in regs:
            a.cycle((addr, data))
        out, last = [], 0
        for c in range(cycles):
            a.cycle()
            v = a.p1.out() + a.p2.out()
            if v != last:
                out.append(c)
                last = v
        return out

    def test_period_and_volume(self):
        # timer 100: the sequencer steps every 2 * 101 cycles, a duty-2 wave
        # (50%) is high for 4 steps, so rising edges are 8 * 202 cycles apart
        out = self.play([(0x4000, 0xBF), (0x4002, 100), (0x4003, 0xF8)], 20000)
        ups = out[::2]
        self.assertEqual(ups[1] - ups[0], 8 * 202)
        a = Apu()
        a.cycle((0x4015, 1))
        for w in ((0x4000, 0xBF), (0x4002, 100), (0x4003, 0xF8)):
            a.cycle(w)
        for _ in range(2000):
            a.cycle()
        self.assertIn(a.p1.out(), (0, 15))

    def test_period_under_8_is_silent(self):
        self.assertEqual(self.play([(0x4000, 0xBF), (0x4002, 7), (0x4003, 0xF8)], 5000), [])

    def test_sweep_overflow_mutes(self):
        # period $7FF + (>> 1) goes over $7FF: muted even with the sweep off
        self.assertEqual(self.play([(0x4000, 0xBF), (0x4002, 0xFF), (0x4003, 0xFF), (0x4001, 0x01)], 30000), [])

    def test_disabled_channel_does_not_load_its_length(self):
        a = Apu()
        a.cycle((0x4015, 0))
        a.cycle((0x4003, 0xF8))
        self.assertEqual(a.status() & 1, 0)

    def test_sweep_negate_differs_between_the_pulses(self):
        # one sweep clock with period 400, shift 1, negate: pulse 1 gives
        # 400 - 200 - 1, pulse 2 400 - 200 (the half-frame clock is at 14913)
        a = Apu()
        for w in ((0x4015, 3), (0x4000, 0xBF), (0x4002, 400 & 255), (0x4003, 0xF8 | 400 >> 8),
                  (0x4004, 0xBF), (0x4006, 400 & 255), (0x4007, 0xF8 | 400 >> 8),
                  (0x4001, 0x89), (0x4005, 0x89)):
            a.cycle(w)
        for _ in range(15000):
            a.cycle()
        self.assertEqual(a.p1.period, 199)
        self.assertEqual(a.p2.period, 200)


class TriangleNoise(unittest.TestCase):
    def test_triangle_sequence_and_gating(self):
        a = Apu()
        for w in ((0x4015, 4), (0x4008, 0xFF), (0x400A, 3), (0x400B, 0xF8)):
            a.cycle(w)
        for _ in range(3):
            a.cycle()
        # linear counter not loaded yet (a quarter-frame clock loads it): held at step 0
        self.assertEqual(a.tri.out(), 15)
        for _ in range(7500):
            a.cycle()
        seen = set()
        for _ in range(4000):
            a.cycle()
            seen.add(a.tri.out())
        self.assertEqual(seen, set(range(16)))        # the whole 15..0..15 ramp
        # a step is `period + 1` CPU cycles: period 3, 32 steps = 128 cycles
        steps = []
        for c in range(600):
            before = a.tri.step
            a.cycle()
            if a.tri.step != before:
                steps.append(c)
        self.assertEqual({b - x for x, b in zip(steps, steps[1:])}, {4})

    def test_triangle_halts_when_length_runs_out(self):
        a = Apu()
        for w in ((0x4015, 4), (0x4008, 0x7F), (0x400A, 3), (0x400B, 0x18)):   # length 2
            a.cycle(w)
        for _ in range(40000):
            a.cycle()
        s = a.tri.step
        for _ in range(100):
            a.cycle()
        self.assertEqual(a.tri.step, s)
        self.assertEqual(a.status() & 4, 0)

    def test_noise_lfsr(self):
        a = Apu()
        for w in ((0x4015, 8), (0x400C, 0x3F), (0x400E, 0x00), (0x400F, 0x08)):
            a.cycle(w)
        seen = []
        for _ in range(2000):
            a.cycle()
            seen.append(a.noise.lfsr)
        # mode 0: the register is 15 bits and never zero; period 4 CPU cycles = one step per 2 APU cycles
        self.assertTrue(all(0 < v < 0x8000 for v in seen))
        self.assertGreater(len(set(seen)), 400)
        b = Apu()
        for w in ((0x4015, 8), (0x400C, 0x3F), (0x400E, 0x80), (0x400F, 0x08)):
            b.cycle(w)
        short = set()
        for _ in range(30000):
            b.cycle()
            short.add(b.noise.lfsr)
        self.assertLess(len(short), 100)               # mode 1: a 93-step sequence


def blank_machine():
    """A model machine on an empty NROM cartridge (16 KiB of NOPs, reset at $8000)."""
    import nesrun
    prg = bytearray([0xEA]) * 0x4000
    prg[0x3FFC:0x3FFE] = b"\x00\x80"
    return nesrun.Machine(b"NES\x1a\x01\x01\x00\x00" + bytes(8) + bytes(prg) + bytes(0x2000))


class Machine(unittest.TestCase):
    def test_irq_line_sampled_at_cycle_start(self):
        """The CPU sees the interrupt line as it stood before the APU's update in
        the cycle, as the circuit does: the cycle in which the frame IRQ flag
        is set still presents a clear line, the next one the set line."""
        m = blank_machine()
        m._tick((0x4017, 0))
        for _ in range(40000):
            m._tick()
            if m.apu.irq:
                self.assertFalse(m.cpu.irq)
                m._tick()
                self.assertTrue(m.cpu.irq)
                return
        self.fail("the frame IRQ never rose")

    def test_dma_drives_the_open_bus_latch(self):
        """An OAM DMA's source bytes drive the data bus, so a controller read
        after it keeps the upper bits of the last byte (the $E0 of $E3)."""
        m = blank_machine()
        for i in range(256):
            m.ram[0x200 + i] = 0xE3
        m.open_bus = 0
        m.sprite_dma, m.sprite_page = True, 2
        m._dma(0x8000)
        self.assertEqual(m.open_bus, 0xE3)
        self.assertEqual(m.read(0x4016) & 0xE0, 0xE0)


if __name__ == "__main__":
    unittest.main()
