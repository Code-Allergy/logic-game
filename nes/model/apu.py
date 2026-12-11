"""A cycle-accurate model of the 2A03's APU, stage A: the two pulse channels,
the frame counter, the length counters, `$4015` and the frame IRQ, and the
pulse half of the mixer.

Stage B adds the triangle and noise channels and with them the whole of the
non-DMC mixer.
The circuit (`nes/rtl/apu_ref.v`) is checked against this file, tick for
tick, on the register traffic of real programs (`nes/model/apu_check.py`),
as the CPU is checked against `cpu.py`. Triangle, noise and the DMC (stages
B and C of `docs/console-audio-plan.md`) are not here: `mix` takes their
levels as arguments, defaulting to 0, and `cycle` takes writes to their
registers and ignores them.

The unit of time is one CPU cycle, the circuit's `ce`. `Apu.cycle(write,
read)` runs one: the bus access of the cycle (`write` is `(addr, data)` for
a write to `$4000-$4017`, `read` an address) and then every register updates
at once from the state it had when the cycle began. The only places where an
access and the clocks of the same cycle meet are written out below (a write
wins over a clock of the field it writes, except the length counter, which
ignores a reload in the cycle that clocked it). After a cycle, `out`, `irq`
and `status` describe the new state: the circuit's outputs are
combinational on its registers.

Frame counter. `fc` counts the CPU cycles since the sequencer was reset
(the first cycle after is 1). The quarter-frame clock (envelopes) and the
half-frame clock (length counters and sweeps) happen in the cycle where `fc`
reaches:

    4-step:  7457 q,  14913 q+h,  22371 q,  29829 q+h; the frame IRQ flag is
             set at 29828, 29829, 29830 (if not inhibited), and `fc` wraps
             to 0 after 29830
    5-step:  7457 q,  14913 q+h,  22371 q,  37281 q+h; `fc` wraps after 37282

A write to `$4017` takes effect three cycles after the one that wrote it
if the write was on an even cycle (counted from power-on: a get cycle of the
DMA unit, `nesrun.py`) and two after if odd (a put cycle), i.e. the
sequencer is reset at the end of cycle w + 3 or w + 2; with bit 7 set that
reset also clocks both units at once. Which parity is the longer one is only
visible against something else that has a parity: blargg's
`cpu_interrupts_v2/4-irq_and_dma` (a frame IRQ against OAM DMA, whose
alignment cycle depends on get and put) pins it, and every other APU, DMC
and DMA test ROM passes either way. Bit 6 set clears the
frame IRQ flag at once and keeps it clear.

Length counter. A write to `$4003` loads it (if the channel is enabled)
at the end of the cycle, unless that cycle's half-frame clock changed it
(then the reload is lost); a write to `$4000` changes the halt flag at the
end of the cycle, so a clock in the same cycle still used the old one.
"""

LENGTHS = (10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14,
           12, 16, 24, 18, 48, 20, 96, 22, 192, 24, 72, 26, 16, 28, 32, 30)

# The duty sequences, indexed by the step counter (which counts down).
DUTY = ((0, 0, 0, 0, 0, 0, 0, 1), (0, 0, 0, 0, 0, 0, 1, 1),
        (0, 0, 0, 0, 1, 1, 1, 1), (1, 1, 1, 1, 1, 1, 0, 0))

# Frame counter: (cycle, quarter, half, irq) per step, for the two modes.
STEPS = (
    ((7457, 1, 0, 0), (14913, 1, 1, 0), (22371, 1, 0, 0), (29828, 0, 0, 1),
     (29829, 1, 1, 1), (29830, 0, 0, 1)),
    ((7457, 1, 0, 0), (14913, 1, 1, 0), (22371, 1, 0, 0), (37281, 1, 1, 0)),
)
FRAME_LEN = (29830, 37282)

# The pulse mixer: 95.52 / (8128 / n + 100) for n = pulse1 + pulse2 (n = 0
# is 0), scaled so that the full mix of stage B (< 1.02) fits 16 bits.
SCALE = 64000
PULSE_TABLE = tuple(0 if n == 0 else round(SCALE * 95.52 / (8128 / n + 100)) for n in range(31))
# The other half, 163.67 / (24329 / (3 tri + 2 noise + dmc) + 100) over
# 3 tri + 2 noise + dmc = 0..202 (stage B and C).
TND_TABLE = tuple(0 if n == 0 else round(SCALE * 163.67 / (24329 / n + 100)) for n in range(203))


class Length:
    """One length counter. Pulse 1, pulse 2, the triangle and the noise
    channel each have one. Stage A has the triangle's and noise's (which
    `$4015` and blargg's length tests see) without the channels."""

    def __init__(self):
        self.reset()

    def reset(self):
        self.halt = 0
        self.count = 0
        self.enabled = 0

    def cycle(self, half, load=None, halt=None, en=None):
        clocked = bool(half and self.count > 0 and not self.halt)
        if clocked:
            self.count -= 1
        if halt is not None:
            self.halt = halt
        if load is not None and self.enabled and not clocked:
            self.count = LENGTHS[load]
        if en is not None:
            self.enabled = en
            if not en:
                self.count = 0


class Pulse:
    def __init__(self, ones_complement):
        self.ones = ones_complement      # pulse 1 negates by ones' complement
        self.reset()

    def reset(self):
        self.duty = 0
        self.len = Length()              # its halt flag is also the envelope loop
        self.const = 0                   # constant volume
        self.vol = 0                     # the V field
        self.sw_en = 0
        self.sw_period = 0
        self.sw_neg = 0
        self.sw_shift = 0
        self.sw_div = 0
        self.sw_reload = 0
        self.period = 0                  # the 11-bit timer period
        self.timer = 0                   # divider, counts down on APU cycles
        self.step = 0                    # sequencer position, counts down
        self.env_start = 0
        self.env_div = 0
        self.env_decay = 0

    # combinational parts
    def target(self):
        delta = self.period >> self.sw_shift
        if self.sw_neg:
            return (self.period - delta - self.ones) & 0xFFFF
        return self.period + delta

    def muted(self):
        return self.period < 8 or (not self.sw_neg and self.target() > 0x7FF)

    def volume(self):
        return self.vol if self.const else self.env_decay

    def out(self):
        if DUTY[self.duty][self.step] == 0 or self.len.count == 0 or self.muted():
            return 0
        return self.volume()

    # one cycle
    def cycle(self, apu_tick, quarter, half, regs):
        """`regs`: the writes of this cycle, a dict reg -> data for reg in 0..3,
        and 'en' for a $4015 write (the new enable bit)."""
        # Clocks, from the state at the start of the cycle.
        period0 = self.period
        if quarter:
            if self.env_start:
                self.env_start = 0
                self.env_decay = 15
                self.env_div = self.vol
            elif self.env_div == 0:
                self.env_div = self.vol
                if self.env_decay > 0:
                    self.env_decay -= 1
                elif self.len.halt:
                    self.env_decay = 15
            else:
                self.env_div -= 1
        if half:
            if self.sw_div == 0 and self.sw_en and self.sw_shift and not self.muted():
                self.period = self.target()
            if self.sw_div == 0 or self.sw_reload:
                self.sw_div = self.sw_period
                self.sw_reload = 0
            else:
                self.sw_div -= 1
        if apu_tick:
            if self.timer == 0:
                self.timer = period0
                self.step = (self.step - 1) & 7
            else:
                self.timer -= 1
        # Writes: they win over the clocks of the fields they write.
        halt = load = None
        if 0 in regs:
            d = regs[0]
            self.duty, self.const, self.vol = d >> 6, d >> 4 & 1, d & 15
            halt = d >> 5 & 1
        if 1 in regs:
            d = regs[1]
            self.sw_en, self.sw_period, self.sw_neg, self.sw_shift = d >> 7, d >> 4 & 7, d >> 3 & 1, d & 7
            self.sw_reload = 1
        if 2 in regs:
            self.period = self.period & 0x700 | regs[2]
        if 3 in regs:
            d = regs[3]
            self.period = self.period & 0xFF | (d & 7) << 8
            self.step = 0
            self.env_start = 1
            load = d >> 3
        self.len.cycle(half, load, halt, regs.get('en'))


# The noise channel's timer periods (NTSC), in CPU cycles; the circuit steps its
# timer on the APU cycle, so one step is half of one.
NOISE_PERIODS = (4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068)


class Triangle:
    """The triangle channel: a 32-step sequence stepped by a timer of one CPU
    cycle per count while both the length counter and the linear counter are
    not zero; when either is, the sequencer holds and so does the output."""

    def __init__(self, length):
        self.len = length
        self.ctrl = 0                    # $4008 bit 7: length halt and linear control
        self.lin_val = 0
        self.lin = 0
        self.lin_flag = 0
        self.period = 0
        self.timer = 0
        self.step = 0

    def out(self):
        return 15 - self.step if self.step < 16 else self.step - 16

    def cycle(self, quarter, regs):
        period0 = self.period
        active = self.len.count > 0 and self.lin > 0
        if quarter:
            if self.lin_flag:
                self.lin = self.lin_val
            elif self.lin > 0:
                self.lin -= 1
            if not self.ctrl:
                self.lin_flag = 0
        if self.timer == 0:
            self.timer = period0
            if active:
                self.step = (self.step + 1) & 31
        else:
            self.timer -= 1
        if 0 in regs:
            self.ctrl, self.lin_val = regs[0] >> 7, regs[0] & 127
        if 2 in regs:
            self.period = self.period & 0x700 | regs[2]
        if 3 in regs:
            self.period = self.period & 0xFF | (regs[3] & 7) << 8
            self.lin_flag = 1


class Noise:
    """The noise channel: a 15-bit linear feedback shift register (bit 1 or
    bit 6 fed back, by the mode bit), stepped by its timer, with the pulses'
    envelope; silent when the register's bit 0 is set."""

    def __init__(self, length):
        self.len = length
        self.cnst = 0
        self.vol = 0
        self.mode = 0
        self.period = 0                  # the timer's reload value (APU cycles - 1), set by $400E
        self.timer = 0
        self.lfsr = 1
        self.env_start = 0
        self.env_div = 0
        self.env_decay = 0

    def volume(self):
        return self.vol if self.cnst else self.env_decay

    def out(self):
        if self.lfsr & 1 or self.len.count == 0:
            return 0
        return self.volume()

    def cycle(self, apu_tick, quarter, regs):
        period0 = self.period
        if quarter:
            if self.env_start:
                self.env_start = 0
                self.env_decay = 15
                self.env_div = self.vol
            elif self.env_div == 0:
                self.env_div = self.vol
                if self.env_decay > 0:
                    self.env_decay -= 1
                elif self.len.halt:
                    self.env_decay = 15
            else:
                self.env_div -= 1
        if apu_tick:
            if self.timer == 0:
                self.timer = period0
                fb = (self.lfsr ^ (self.lfsr >> (6 if self.mode else 1))) & 1
                self.lfsr = self.lfsr >> 1 | fb << 14
            else:
                self.timer -= 1
        if 0 in regs:
            self.cnst, self.vol = regs[0] >> 4 & 1, regs[0] & 15
        if 2 in regs:
            self.mode = regs[2] >> 7
            self.period = NOISE_PERIODS[regs[2] & 15] // 2 - 1
        if 3 in regs:
            self.env_start = 1


# The DMC's timer periods (NTSC), in CPU cycles per output bit.
DMC_PERIODS = (428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54)


class Dmc:
    """The delta modulation channel: a sample reader (a byte fetched by DMA
    into a one-byte buffer), an output unit (an 8-bit shift register moved a
    bit per timer period, adding or subtracting 2 from a 7-bit level) and the
    IRQ at the end of a sample. Its DMA is the machine's (`nesrun.py`): the
    channel only says when it wants a byte (`want_dma`, set by `start()`,
    cleared by `fetched`), at which address, and is given the byte. The
    $4015 enable and disable take effect with delays that depend on the
    parity of the CPU cycle, as on the chip. Not modelled: the hardware's
    sample-duplication glitches when a one-byte sample's fetch ends at the
    moment the bit counter wraps."""

    def __init__(self):
        self.sample_addr = 0xC000
        self.sample_len = 1
        self.reset()

    def reset(self):
        self.irq_en = 0
        self.loop = 0
        self.level = 0
        self.cur_addr = 0
        self.bytes = 0
        self.buffer = 0
        self.empty = 1
        self.shift = 0
        self.bits = 8
        self.silence = 1
        self.start_delay = 0
        self.disable_delay = 0
        self.irq = 0
        self.period = DMC_PERIODS[0] - 1
        self.timer = self.period
        self.want_dma = False         # set when a fetch is wanted; the machine clears it
        self.stop_dma = False         # set when a pending fetch must be cancelled

    def init_sample(self):
        self.cur_addr = self.sample_addr
        self.bytes = self.sample_len

    def start(self):
        if self.empty and self.bytes > 0:
            self.want_dma = True

    def fetched(self, value):
        """The DMA read of the byte at `cur_addr` is done."""
        if self.bytes > 0:
            self.buffer = value
            self.empty = 0
            self.cur_addr = 0x8000 if self.cur_addr == 0xFFFF else self.cur_addr + 1
            self.bytes -= 1
            if self.bytes == 0:
                if self.loop:
                    self.init_sample()
                elif self.irq_en:
                    self.irq = 1

    def set_enabled(self, enabled, even):
        """A $4015 write (`even`: the CPU cycle count is even at the write)."""
        if not enabled:
            if self.disable_delay == 0:
                self.disable_delay = 2 if even else 3
        elif self.bytes == 0:
            self.init_sample()
            self.start_delay = 2 if even else 3

    def cycle(self, regs):
        """One CPU cycle: the register writes, the delays, the timer."""
        if 0 in regs:
            d = regs[0]
            self.irq_en, self.loop = d >> 7, d >> 6 & 1
            self.period = DMC_PERIODS[d & 15] - 1
            if not self.irq_en:
                self.irq = 0
        if 1 in regs:
            self.level = regs[1] & 127
        if 2 in regs:
            self.sample_addr = 0xC000 | regs[2] << 6
        if 3 in regs:
            self.sample_len = regs[3] << 4 | 1
        if self.disable_delay:
            self.disable_delay -= 1
            if self.disable_delay == 0:
                self.bytes = 0
                self.stop_dma = True
        if self.start_delay:
            self.start_delay -= 1
            if self.start_delay == 0:
                self.start()
        if self.timer == 0:
            self.timer = self.period
            if not self.silence:
                if self.shift & 1:
                    if self.level <= 125:
                        self.level += 2
                elif self.level >= 2:
                    self.level -= 2
                self.shift >>= 1
            self.bits -= 1
            if self.bits == 0:
                self.bits = 8
                if self.empty:
                    self.silence = 1
                else:
                    self.silence = 0
                    self.shift = self.buffer
                    self.empty = 1
                    if self.start_delay == 0:
                        self.start()
        else:
            self.timer -= 1


class Apu:
    def __init__(self):
        self.p1 = Pulse(1)
        self.p2 = Pulse(0)
        self.cycles = 0
        self.mode = 0
        self.inhibit = 0
        self.irq_flag = 0
        self.fc = 0
        self.delay = 0                   # cycles until a pending $4017 applies
        self.pending = 0
        self._out = 0
        self.tri_len = Length()
        self.noise_len = Length()
        self.tri = Triangle(self.tri_len)
        self.noise = Noise(self.noise_len)
        self.dmc = Dmc()
        self.reset()

    def reset(self):
        """The reset button (and power-on, from the state `__init__` made):
        every length counter cleared and disabled, as if $4015 were written 0,
        the sequencer restarted and the flag clear. The mode and the IRQ
        inhibit bit stay, as do the channels' other registers."""
        for ln in (self.p1.len, self.p2.len, self.tri_len, self.noise_len):
            ln.reset()
        self.dmc.reset()
        self.fc = 0
        self.delay = 0
        self.irq_flag = 0

    # outputs, of the state after a cycle
    @property
    def irq(self):
        return self.irq_flag | self.dmc.irq

    def status(self):
        """The $4015 value but for bit 5, the open bus: the channels' length
        counters (bits 0-3), the DMC's bytes remaining (4), the frame IRQ flag
        (6) and the DMC's IRQ flag (7)."""
        return self.dmc.irq << 7 | (self.dmc.bytes > 0) << 4 | self.irq_flag << 6 | (self.noise_len.count > 0) << 3 | (self.tri_len.count > 0) << 2 | (self.p2.len.count > 0) << 1 | (self.p1.len.count > 0)

    def mix(self):
        return (PULSE_TABLE[self.p1.out() + self.p2.out()]
                + TND_TABLE[3 * self.tri.out() + 2 * self.noise.out() + self.dmc.level])

    @property
    def out(self):
        """What the circuit's mixer register holds: the mix of the state as
        it was one cycle earlier (the register is written in the cycle after
        a channel changed, from what the channels show then)."""
        return self._out

    def cycle(self, write=None, read=None):
        """Run one CPU cycle. Returns the $4015 value if `read` is $4015."""
        self._out = self.mix()
        odd = self.cycles & 1
        value = None
        if read == 0x4015:
            value = self.status()
        regs = ({}, {})
        tri_en = noise_en = tri_halt = tri_load = noise_halt = noise_load = None
        tregs, nregs, dregs = {}, {}, {}
        dmc_en = None
        if write is not None:
            addr, data = write
            if 0x4000 <= addr <= 0x4007:
                regs[addr >> 2 & 1][addr & 3] = data
            elif addr in (0x4008, 0x400A, 0x400B):
                tregs[addr & 3] = data
                if addr == 0x4008:
                    tri_halt = data >> 7
                elif addr == 0x400B:
                    tri_load = data >> 3
            elif addr in (0x400C, 0x400E, 0x400F):
                nregs[addr & 3] = data
                if addr == 0x400C:
                    noise_halt = data >> 5 & 1
                elif addr == 0x400F:
                    noise_load = data >> 3
            elif 0x4010 <= addr <= 0x4013:
                dregs[addr & 3] = data
            elif addr == 0x4015:
                dmc_en = data >> 4 & 1
                regs[0]['en'] = data & 1
                regs[1]['en'] = data >> 1 & 1
                tri_en, noise_en = data >> 2 & 1, data >> 3 & 1
            elif addr == 0x4017:
                self.pending = data
                self.delay = 3 if odd else 4
                self.inhibit = data >> 6 & 1
        # The frame sequencer.
        quarter = half = irq_set = 0
        self.fc += 1
        for at, q, h, i in STEPS[self.mode]:
            if self.fc == at:
                quarter, half, irq_set = q, h, i
        wrap = self.fc == FRAME_LEN[self.mode]
        # A read clears the flag; so does an inhibiting write (and keeps it
        # clear); the sequencer sets it.
        if read == 0x4015 or self.inhibit:
            self.irq_flag = 0
        if irq_set and not self.inhibit:
            self.irq_flag = 1
        if wrap:
            self.fc = 0
        if self.delay:
            self.delay -= 1
            if self.delay == 0:
                self.mode = self.pending >> 7 & 1
                self.fc = 0
                if self.mode:
                    quarter = half = 1
        apu_tick = odd
        self.p1.cycle(apu_tick, quarter, half, regs[0])
        self.p2.cycle(apu_tick, quarter, half, regs[1])
        self.tri.cycle(quarter, tregs)
        self.noise.cycle(apu_tick, quarter, nregs)
        if dmc_en is not None:
            self.dmc.irq = 0
            self.dmc.set_enabled(dmc_en, self.cycles & 1 == 0)   # the CPU cycle count (here, counting the reset cycle) is even
        self.dmc.cycle(dregs)
        self.tri_len.cycle(half, tri_load, tri_halt, tri_en)
        self.noise_len.cycle(half, noise_load, noise_halt, noise_en)
        self.cycles += 1
        return value


def events(trace, cycles=None):
    """Run the model over a register trace: `trace` is a list of (cycle,
    addr, data) writes (cycle numbers from power-on, increasing). Returns the
    list of (cycle, value) changes of the mixer output, as the circuit's
    speaker logs them, and the model after `cycles` cycles."""
    apu = Apu()
    out, last = [], 0
    i = 0
    end = cycles if cycles is not None else (trace[-1][0] + 1 if trace else 0)
    for c in range(end):
        w = None
        if i < len(trace) and trace[i][0] == c:
            w = (trace[i][1], trace[i][2])
            i += 1
        apu.cycle(w)
        v = apu.out
        if v != last:
            out.append((c, v))
            last = v
    return out, apu


def verilog_tables():
    """The mixer's ROM contents as the Verilog in `nes/rtl/apu_ref.v`
    (`python3 nes/model/apu.py` prints them; `test_apu.py` checks the file
    holds exactly these)."""
    lines = ["// pulse_table", *(f"    pt[{n}] = 16'd{v};" for n, v in enumerate(PULSE_TABLE)),
             "// tnd_table", *(f"    tt[{n}] = 16'd{v};" for n, v in enumerate(TND_TABLE))]
    return "\n".join(lines)


if __name__ == "__main__":
    print(verilog_tables())
