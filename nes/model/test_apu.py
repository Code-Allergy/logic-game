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


class Pulse(unittest.TestCase):
    def play(self, regs, cycles):
        a = Apu()
        a.cycle((0x4015, 3))
        for addr, data in regs:
            a.cycle((addr, data))
        out, last = [], 0
        for c in range(cycles):
            a.cycle()
            if a.out != last:
                out.append(c)
                last = a.out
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
        self.assertIn(a.out, (0, apu.PULSE_TABLE[15]))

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


if __name__ == "__main__":
    unittest.main()
