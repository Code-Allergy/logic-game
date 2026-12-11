#!/usr/bin/env python3
"""A reference model of the `riscv` computer: RV32IM and the memory map of
docs/riscv-plan.md, tick for tick (a load from the program ROM takes two
ticks, a multiply or divide takes 34, `TICKS` and `RANDOM` step every
tick).

    python3 riscv/model/rv32.py program.bin [--max N] [--trace out.log]
        [--keys N | --press TICK:KEYS,TICK:KEYS,...] [--screen out.png] [--terminal]

Prints what the program wrote to the console port and how it stopped.
`--trace` writes the PC of every instruction, one hex value per line, for
the suite runner's log comparison (riscv/tests/README.md). `--press`
holds the buttons KEYS (the bits of the `KEYS` register) from each TICK
on; `--screen` writes the screen as a PNG and `--terminal` prints the
terminal when the run ends.

The pure functions (`imm`, `alu`, `muldiv`, `branch_taken`, `load_value`,
`store_lanes`) are also what the chip tests are generated from
(riscv/gen/).
"""

import sys

M32 = 0xFFFFFFFF
ROM_WORDS = 1 << 14
RAM_WORDS = 1 << 14
SEED = 0x2545F491


def sx(value, bits):
    """Sign-extend `value` of `bits` bits to a Python int."""
    value &= (1 << bits) - 1
    return value - (1 << bits) if value >> (bits - 1) else value


def bits(word, hi, lo):
    return (word >> lo) & ((1 << (hi - lo + 1)) - 1)


def imm(inst, kind):
    """The immediate of `inst` in layout `kind` (I, S, B, U, J), 32 bits."""
    if kind == "I":
        v = sx(bits(inst, 31, 20), 12)
    elif kind == "S":
        v = sx(bits(inst, 31, 25) << 5 | bits(inst, 11, 7), 12)
    elif kind == "B":
        v = sx(bits(inst, 31, 31) << 12 | bits(inst, 7, 7) << 11 | bits(inst, 30, 25) << 5
               | bits(inst, 11, 8) << 1, 13)
    elif kind == "U":
        v = bits(inst, 31, 12) << 12
    else:
        v = sx(bits(inst, 31, 31) << 20 | bits(inst, 19, 12) << 12 | bits(inst, 20, 20) << 11
               | bits(inst, 30, 21) << 1, 21)
    return v & M32


def alu(op, a, b, sub=0, arith=0):
    """The ALU: `op` is funct3; `sub` picks a - b for 0, `arith` an
    arithmetic shift for 5."""
    sh = b & 31
    if op == 0:
        return (a - b if sub else a + b) & M32
    if op == 1:
        return a << sh & M32
    if op == 2:
        return int(sx(a, 32) < sx(b, 32))
    if op == 3:
        return int(a < b)
    if op == 4:
        return a ^ b
    if op == 5:
        return (sx(a, 32) >> sh if arith else a >> sh) & M32
    if op == 6:
        return a | b
    return a & b


MULDIV_TICKS = 34  # one to load, 32 steps, one to hand over the result


def muldiv(funct3, a, b):
    """The M extension: `funct3` 0 MUL, 1 MULH, 2 MULHSU, 3 MULHU, 4 DIV,
    5 DIVU, 6 REM, 7 REMU; `a` is rs1, `b` is rs2, as 32-bit values."""
    sa, sb = sx(a, 32), sx(b, 32)
    if funct3 == 0:
        return a * b & M32
    if funct3 == 1:
        return (sa * sb) >> 32 & M32
    if funct3 == 2:
        return (sa * b) >> 32 & M32
    if funct3 == 3:
        return a * b >> 32
    if funct3 in (4, 6):  # signed: the quotient truncates toward zero
        if b == 0:
            return M32 if funct3 == 4 else a
        if sa == -(1 << 31) and sb == -1:  # overflow: the quotient wraps, the remainder is 0
            return a if funct3 == 4 else 0
        q = abs(sa) // abs(sb) * (1 if (sa < 0) == (sb < 0) else -1)
        return q & M32 if funct3 == 4 else (sa - q * sb) & M32
    if b == 0:
        return M32 if funct3 == 5 else a
    return a // b if funct3 == 5 else a % b


def branch_taken(funct3, a, b):
    eq, lt, ltu = a == b, sx(a, 32) < sx(b, 32), a < b
    return int({0: eq, 1: not eq, 4: lt, 5: not lt, 6: ltu, 7: not ltu}.get(funct3, False))


def load_value(word, offset, funct3):
    """What a load of size/sign `funct3` at byte `offset` makes of `word`."""
    v = word >> 8 * offset
    size = funct3 & 3
    if size == 0:
        return (v & 0xFF if funct3 & 4 else sx(v, 8)) & M32
    if size == 1:
        return (v & 0xFFFF if funct3 & 4 else sx(v, 16)) & M32
    return v & M32


def store_lanes(data, offset, funct3):
    """(wdata, wmask): the word and bit mask a store puts on the bus."""
    mask = (0xFF, 0xFFFF, M32, M32)[funct3 & 3]
    return data << 8 * offset & M32, mask << 8 * offset & M32


def xorshift(x):
    x = x or SEED
    x ^= x << 13 & M32
    x ^= x >> 17
    x ^= x << 5 & M32
    return x


class Machine:
    def __init__(self, image=b""):
        image = image + b"\0" * (-len(image) % 4)
        self.rom = [int.from_bytes(image[i:i + 4], "little") for i in range(0, len(image), 4)]
        self.rom += [0] * (ROM_WORDS - len(self.rom))
        self.ram = [0] * RAM_WORDS
        self.x = [0] * 32
        self.pc = 0
        self.tick = 0
        self.random = 0
        self.keys = 0
        self.leds = 0
        self.speaker = []  # (tick, "tone" or "sample", value) of every write
        self.halted = False
        self.console = bytearray()
        self.screen = bytearray(128 * 128)
        self.terminal = bytearray(32 * 16)

    def _advance(self, ticks=1):
        for _ in range(ticks):
            self.tick += 1
            self.random = xorshift(self.random)

    def read(self, addr):
        """The word at `addr` and how many extra ticks reading it takes."""
        dev, word = addr >> 28, addr >> 2 & 0x3FFF
        if dev == 0:
            return self.rom[word], 1
        if dev == 1:
            return self.ram[word], 0
        if dev == 4:
            return (self.keys, self.tick & M32, self.random, self.random)[addr >> 2 & 3], 0
        return 0, 0

    def write(self, addr, wdata, wmask):
        dev = addr >> 28
        byte = wdata >> 8 * (addr & 3) & 0xFF
        if dev == 1:
            word = addr >> 2 & 0x3FFF
            self.ram[word] = self.ram[word] & ~wmask & M32 | wdata & wmask
        elif dev == 2:
            self.screen[addr & 0x3FFF] = byte
        elif dev == 3:
            self.terminal[addr & 0x1FF] = byte
        elif dev == 4:
            reg = addr >> 2 & 7
            if reg == 3:
                self.console.append(byte)
            elif reg == 4:
                self.leds = wdata
            elif reg in (5, 6):
                # TONE and SAMPLE: the loudspeaker (what the circuit's
                # `speaker_port` does with them is in riscv/gen/computer.py).
                self.speaker.append((self.tick, "tone" if reg == 5 else "sample", wdata & (0xFFFF if reg == 5 else 0xFF)))

    def step(self):
        """One instruction. Returns False once the machine has halted."""
        if self.halted:
            return False
        inst = self.rom[self.pc >> 2 & 0x3FFF]
        op, rd, f3 = bits(inst, 6, 2), bits(inst, 11, 7), bits(inst, 14, 12)
        rs1, rs2 = self.x[bits(inst, 19, 15)], self.x[bits(inst, 24, 20)]
        f7b5 = bits(inst, 30, 30)
        nxt, value, extra = self.pc + 4, None, 0
        if inst & 3 != 3:
            op = -1  # not a 32-bit instruction: stops, like ECALL and EBREAK
        if op == 0b01101:
            value = imm(inst, "U")
        elif op == 0b00101:
            value = self.pc + imm(inst, "U")
        elif op == 0b11011:
            value, nxt = self.pc + 4, self.pc + imm(inst, "J")
        elif op == 0b11001:
            value, nxt = self.pc + 4, (rs1 + imm(inst, "I")) & ~1
        elif op == 0b11000:
            if branch_taken(f3, rs1, rs2):
                nxt = self.pc + imm(inst, "B")
        elif op == 0b00000:
            addr = (rs1 + imm(inst, "I")) & M32
            word, extra = self.read(addr)
            value = load_value(word, addr & 3, f3)
        elif op == 0b01000:
            addr = (rs1 + imm(inst, "S")) & M32
            self.write(addr, *store_lanes(rs2, addr & 3, f3))
        elif op == 0b00100:
            value = alu(f3, rs1, imm(inst, "I"), 0, f7b5)
        elif op == 0b01100:
            if bits(inst, 31, 25) == 1:
                value, extra = muldiv(f3, rs1, rs2), MULDIV_TICKS - 1
            else:
                value = alu(f3, rs1, rs2, f7b5, f7b5)
        elif op != 0b00011:  # FENCE does nothing; anything else stops the machine
            self.halted = True
            self._advance()
            return False
        if value is not None and rd:
            self.x[rd] = value & M32
        self.pc = nxt & M32
        self._advance(1 + extra)
        return True


def png(path, pixels, width, height, scale=4):
    """Write RGB332 `pixels` as a PNG, each pixel `scale` wide."""
    import struct
    import zlib
    rows = b""
    for y in range(height):
        row = b"".join(bytes(((p >> 5) * 255 // 7, (p >> 2 & 7) * 255 // 7, (p & 3) * 255 // 3)) * scale
                       for p in pixels[y * width:(y + 1) * width])
        rows += (b"\0" + row) * scale

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width * scale, height * scale,
                                                                  8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def main():
    args = sys.argv[1:]
    opt = {"--max": "10000000", "--trace": None, "--keys": "0", "--press": "", "--screen": None}
    flags = set()
    files = []
    while args:
        a = args.pop(0)
        if a == "--terminal":
            flags.add(a)
        elif a in opt:
            opt[a] = args.pop(0)
        else:
            files.append(a)
    m = Machine(open(files[0], "rb").read())
    m.keys = int(opt["--keys"], 0)
    trace = open(opt["--trace"], "w") if opt["--trace"] else None
    presses = sorted((int(t, 0), int(k, 0)) for t, k in (p.split(":") for p in opt["--press"].split(",") if p))
    for _ in range(int(opt["--max"])):
        while presses and presses[0][0] <= m.tick:
            m.keys = presses.pop(0)[1]
        if trace:
            trace.write(f"{m.pc:08x}\n")
        if not m.step():
            break
    if opt["--screen"]:
        png(opt["--screen"], m.screen, 128, 128)
    if "--terminal" in flags:
        for row in range(16):
            print("".join(chr(c & 0x7F) if 32 <= c & 0x7F < 127 else " " for c in m.terminal[row * 32:row * 32 + 32]))
    sys.stdout.write(m.console.decode("latin-1"))
    print(f"\n[{'halted' if m.halted else 'running'} at pc={m.pc:08x}, tick {m.tick}, "
          f"a0={m.x[10]:08x}, leds={m.leds:08x}]")
    return 0


if __name__ == "__main__":
    sys.exit(main())
