#!/usr/bin/env python3
"""A test ROM that plays a seeded script of APU register writes, for
`apu_check.py`: the same ROM runs on the model (`nesrun.py`) and on the
console, and what the pulse mixer does must match tick for tick.

    python3 nes/model/apu_rom.py nes/roms/apu_script.nes [--seed N] [--frames N] [--mapper 4]

The script imitates a music engine (every video frame: a note on each pulse
channel with a duty, an envelope or a constant volume, sometimes a sweep, a
length counter that runs out, `$4015` enables, `$4017` mode changes) and
adds the things a music engine does not do but the hardware must get right:
writes a few cycles apart, writes on the cycle of a frame-counter clock
(the gaps around 29 780 cycles drift past the sequencer's steps), sweeps
that mute, negate or run off the end of the period, periods under 8,
and all four `$4017` modes. It is straight-line code (LDA #, STA abs and
counted delay loops) that jumps back to its start at the end, NROM, no copyright.
"""

import argparse
import random


def delay(n):
    """Code that takes about `n` CPU cycles (not exactly: both machines run
    the same bytes, so they agree on what it did)."""
    code = bytearray()
    while n > 8:
        if n > 1300:
            outer = min(255, n // 1290)
            # LDY #outer; l: LDX #255; DEX; BNE -3; DEY; BNE l
            code += bytes([0xA0, outer, 0xA2, 0xFF, 0xCA, 0xD0, 0xFD, 0x88, 0xD0, 0xF8])
            n -= outer * (2 + 5 * 255 + 1 + 3) + 2
        else:
            k = max(1, (n - 1) // 5)
            code += bytes([0xA2, k, 0xCA, 0xD0, 0xFD])
            n -= 5 * k + 1
    code += bytes([0xEA] * (n // 2)) if n > 0 else b""
    return bytes(code)


def script(seed, frames):
    r = random.Random(seed)
    ev = []                                   # (gap before, addr, value)

    def w(gap, addr, val):
        ev.append((gap, addr, val))

    w(3000, 0x4017, 0x00)
    w(4, 0x4015, 0x0F)
    for f in range(frames):
        frame_gap = 29780 + r.choice((0, 0, 1, -1, 2, r.randint(-300, 300)))
        # a note on each channel, with small gaps between the writes
        for ch in (0x4000, 0x4004):
            if r.random() < 0.85:
                duty = r.randrange(4)
                loop = r.random() < 0.3
                const = r.random() < 0.4
                vol = r.randrange(16)
                w(r.choice((2, 3, 5, 9, r.randint(1, 60))), ch, duty << 6 | loop << 5 | const << 4 | vol)
                if r.random() < 0.5:
                    w(r.randint(2, 20), ch + 1, 0x80 | r.randrange(8) << 4 | r.randrange(2) << 3 | r.randrange(8)
                      if r.random() < 0.8 else r.randrange(256))
                period = r.choice((r.randrange(2048), r.randrange(8, 600), r.randrange(8, 100), 0x7FF, 7, 8))
                w(r.randint(2, 30), ch + 2, period & 0xFF)
                w(r.randint(2, 30), ch + 3, r.randrange(32) << 3 | period >> 8)
        # the triangle: control and linear reload, period, length load (which also
        # sets the linear counter's reload flag)
        if r.random() < 0.45:
            w(r.randint(2, 30), 0x4008, r.choice((0x00, 0x80, 0xFF, 0x40 | r.randrange(128), r.randrange(256))))
            tp = r.choice((r.randrange(2048), r.randrange(2, 200), r.randrange(0, 8)))
            w(r.randint(2, 30), 0x400A, tp & 0xFF)
            w(r.randint(2, 30), 0x400B, r.randrange(32) << 3 | tp >> 8)
        # the noise channel: envelope, mode and period, length load
        if r.random() < 0.45:
            w(r.randint(2, 30), 0x400C, r.choice((0x00, 0x20, 0x30, 0x1F, r.randrange(64))))
            w(r.randint(2, 30), 0x400E, r.randrange(256) & 0x8F)
            w(r.randint(2, 30), 0x400F, r.randrange(256))
        if r.random() < 0.25:
            w(r.randint(1, 40), 0x4015, r.choice((0x00, 0x01, 0x02, 0x03, 0x0F, 0x1F, 0x0C, 0x04, 0x08)))
        if r.random() < 0.15:
            w(r.randint(1, 40), 0x4017, r.choice((0x00, 0x40, 0x80, 0xC0)))
        # writes aimed at the frame clocks: a $4017 write then a length/sweep write a
        # few cycles on, so the reset of the sequencer lands near them
        if r.random() < 0.1:
            w(r.randint(1, 8), 0x4017, r.choice((0x80, 0xC0, 0x00)))
            w(r.randint(1, 8), 0x4003, r.randrange(256))
        w(max(1, frame_gap - 600), 0x4015, 0x0F if r.random() < 0.9 else 0x00)
    return ev


def build(seed=1, frames=60, mapper=0):
    code = bytearray([0x78, 0xD8, 0xA2, 0xFF, 0x9A])        # SEI CLD LDX #$FF TXS
    if mapper == 4:
        # MMC3: select R7 = 1, so $8000-$BFFF are the first 16 KiB of the file
        code += bytes([0xA9, 0x07, 0x8D, 0x00, 0x80, 0xA9, 0x01, 0x8D, 0x01, 0x80])
    for gap, addr, val in script(seed, frames):
        code += delay(max(1, gap - 6))
        code += bytes([0xA9, val, 0x8D, addr & 0xFF, addr >> 8])
    # the script runs again from the start (SEI and all), for as long as it is watched
    code += bytes([0x4C, 0x00, 0x80])
    if len(code) > 0x7FFA:
        raise SystemExit("script too long")
    prg = bytearray(0x8000)
    prg[:len(code)] = code
    prg[0x7FFC:0x7FFE] = bytes([0x00, 0x80])               # reset vector $8000
    header = bytes([0x4E, 0x45, 0x53, 0x1A, 2, 1, 1 | mapper << 4 & 0xF0, mapper & 0xF0]) + bytes(8)
    return header + bytes(prg) + bytes(8192)


def tone(timer=253):
    """A steady pulse note: duty 50%, constant volume 15, length counter halted,
    timer `timer` (253 is A4: 1 789 773 / (16 * 254) = 440.4 Hz). For
    `record_audio` of the console: the spectrum's line must be the note."""
    code = bytes([0x78, 0xA9, 0x01, 0x8D, 0x15, 0x40, 0xA9, 0xBF, 0x8D, 0x00, 0x40,
                  0xA9, timer & 0xFF, 0x8D, 0x02, 0x40, 0xA9, timer >> 8, 0x8D, 0x03, 0x40,
                  0x4C, 0x15, 0x80])
    prg = bytearray(0x8000)
    prg[:len(code)] = code
    prg[0x7FFC:0x7FFE] = bytes([0x00, 0x80])
    return bytes([0x4E, 0x45, 0x53, 0x1A, 2, 1, 1, 0]) + bytes(8) + bytes(prg) + bytes(8192)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--frames", type=int, default=60)
    ap.add_argument("--mapper", type=int, default=0, choices=(0, 4),
                    help="4: an MMC3 board (the cartridge's IRQ line is live, as in SMB3's)")
    ap.add_argument("--tone", type=int, help="a steady note with this timer value instead of the script")
    a = ap.parse_args()
    open(a.out, "wb").write(tone(a.tone) if a.tone is not None else build(a.seed, a.frames, a.mapper))
