#!/usr/bin/env python3
"""A reference model of the `riscv-os` computer, tick for tick: the
`riscv` computer (riscv/model/rv32.py) plus what an operating system needs:

- Zicsr and the machine-mode CSRs (mstatus, misa, mie, mip, mtvec,
  mscratch, mepc, mcause, mtval, the counters, the ID registers);
- traps: ECALL, EBREAK, illegal instructions, misaligned jumps, loads and
  stores, and the machine software, timer and external interrupts;
- MRET; WFI does nothing (the next instruction runs);
- a CLINT at 0x5000_0000: msip (+0), mtimecmp (+0x4000), mtime (+0xBFF8);
- a UART at 0x6000_0000, a 16550 as far as a driver needs one (below),
  joined to a terminal: bytes written to THR go out, bytes typed come in.

The UART, by byte offset (the registers are bytes; a word load reads four
of them, and pops RBR only when its address is the UART's first byte):

    +0 RBR (read: the next byte typed, 0 if none; reading it takes it)
       THR (write: a byte out)          DLL while LCR bit 7 (DLAB) is set
    +1 IER (bit 0: interrupt when a byte is in)  DLM while DLAB
    +2 IIR (read: 0x04 when the interrupt is pending, else 0x01)
    +3 LCR (read and write; only DLAB means anything)
    +5 LSR (read: bit 0 a byte is in; bits 5 and 6 always 1: sent at once)
    +6 MSR (read: 0xB0, the modem lines up)
    +7 SCR (read and write: a scratch byte)

Its interrupt (IER bit 0 and a byte in) is the machine external
interrupt, with the root input `external_irq` (either raises MEIP).

    python3 riscv-os/model/rv32os.py program.bin [--max N] [--trace out.log]
        [--irq TICK:LEVEL,...] [--type TICK:TEXT] [--terminal]
        [--rom-bits N] [--ram-bits N]

Prints the console output and where the program stopped. A program stops
when it jumps to itself (`j .`) or after --max ticks. `--trace` writes
the PC of every instruction that ends (retires or traps), one per line,
for the suite runner. `--irq` drives the external interrupt line from
each TICK on; `--type` puts TEXT (with \\r for Enter) in the UART's
receive queue from TICK on, and the bytes the UART sent are printed.

Timing, as the circuit does it:

- an instruction takes one tick; a load from the program ROM two, a
  multiply or divide 34 (riscv/README.md);
- an interrupt is taken on the last tick of an instruction, when it is
  pending on that tick: the instruction does nothing and `mepc` is its
  address. An exception is taken the same way, on the last tick;
- `mtime` and `mcycle` count ticks from 0 at power-on; `minstret` counts
  instructions that retired (not the ones that trapped).

The pure functions (`legal`, `csr_exists`, `csr_read_only`, `csr_new`,
`misaligned`, `trap_cause`) are what the chip tests of riscv-os/gen are
generated from.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
                                "riscv", "model"))
import rv32  # noqa: E402
from rv32 import M32, bits, imm, alu, muldiv, branch_taken, load_value, store_lanes, xorshift  # noqa: E402,F401

ROM_BITS = 16  # 256 KiB: NuttX's image (riscv-os/nuttx) is 146 KB
RAM_BITS = 14
ROM_WORDS = 1 << ROM_BITS
RAM_WORDS = 1 << RAM_BITS
M64 = (1 << 64) - 1

ECALL, EBREAK, MRET, WFI = 0x00000073, 0x00100073, 0x30200073, 0x10500073
JUMP_TO_SELF = 0x0000006F

# CSR numbers.
MSTATUS, MISA, MIE, MTVEC, MSTATUSH = 0x300, 0x301, 0x304, 0x305, 0x310
MSCRATCH, MEPC, MCAUSE, MTVAL, MIP = 0x340, 0x341, 0x342, 0x343, 0x344
MCYCLE, MINSTRET, MCYCLEH, MINSTRETH = 0xB00, 0xB02, 0xB80, 0xB82
CYCLE, TIME, INSTRET, CYCLEH, TIMEH, INSTRETH = 0xC00, 0xC01, 0xC02, 0xC80, 0xC81, 0xC82
MVENDORID, MARCHID, MIMPID, MHARTID, MCONFIGPTR = 0xF11, 0xF12, 0xF13, 0xF14, 0xF15
CSRS = [MSTATUS, MISA, MIE, MTVEC, MSTATUSH, MSCRATCH, MEPC, MCAUSE, MTVAL, MIP,
        MCYCLE, MINSTRET, MCYCLEH, MINSTRETH, CYCLE, TIME, INSTRET, CYCLEH, TIMEH, INSTRETH,
        MVENDORID, MARCHID, MIMPID, MHARTID, MCONFIGPTR]
MISA_VALUE = 1 << 30 | 1 << 12 | 1 << 8  # MXL = 32 bits; M; I

# mstatus, mie and mip bits.
MSTATUS_MIE, MSTATUS_MPIE, MSTATUS_MPP = 1 << 3, 1 << 7, 3 << 11
MSI, MTI, MEI = 3, 7, 11  # the interrupt numbers, and their bits in mie and mip
INTERRUPT = 1 << 31

# Exception causes.
CAUSE_FETCH_MISALIGNED, CAUSE_ILLEGAL, CAUSE_BREAKPOINT = 0, 2, 3
CAUSE_LOAD_MISALIGNED, CAUSE_STORE_MISALIGNED, CAUSE_ECALL_M = 4, 6, 11

CLINT = 5  # the top hex digit of its addresses
UART = 6
UART_RX_LEN = 4096  # the terminal's receive queue
TOHOST = None


def legal(inst):
    """Is `inst` an instruction of RV32IM + Zicsr + Zifencei + the four
    privileged ones (ECALL, EBREAK, MRET, WFI)? Says nothing of which CSR
    an instruction names: that is `csr_exists`."""
    op, f3, f7 = inst & 0x7F, bits(inst, 14, 12), bits(inst, 31, 25)
    if op in (0x37, 0x17, 0x6F):  # LUI, AUIPC, JAL
        return True
    if op == 0x67:  # JALR
        return f3 == 0
    if op == 0x63:  # branches
        return f3 not in (2, 3)
    if op == 0x03:  # loads
        return f3 in (0, 1, 2, 4, 5)
    if op == 0x23:  # stores
        return f3 in (0, 1, 2)
    if op == 0x13:  # arithmetic with an immediate
        if f3 == 1:
            return f7 == 0
        if f3 == 5:
            return f7 in (0, 0x20)
        return True
    if op == 0x33:  # register arithmetic, and the M extension
        return f7 in (0, 1) or (f7 == 0x20 and f3 in (0, 5))
    if op == 0x0F:  # FENCE, FENCE.I
        return f3 in (0, 1)
    if op == 0x73:  # SYSTEM
        if f3 == 0:
            return inst in (ECALL, EBREAK, MRET, WFI)
        return f3 != 4
    return False


def csr_exists(n):
    return n in CSRS


def csr_read_only(n):
    """The top two bits of a CSR number say it cannot be written."""
    return n >> 10 == 3


def csr_writes(inst):
    """Does this CSR instruction write its CSR? CSRRW always does; CSRRS
    and CSRRC (and their immediate forms) only when the rs1 field (or the
    immediate) is not 0."""
    return bits(inst, 13, 12) == 1 or bits(inst, 19, 15) != 0


def csr_new(f3, old, src):
    """The value a CSR instruction writes: funct3 bits 1..0 are 1 RW, 2
    RS (set the bits of src), 3 RC (clear them)."""
    op = f3 & 3
    if op == 1:
        return src
    if op == 2:
        return old | src
    return old & ~src & M32


def misaligned(addr, f3):
    """Is a load or store of size funct3 at `addr` misaligned?"""
    size = f3 & 3
    return (size == 1 and addr & 1 != 0) or (size == 2 and addr & 3 != 0)


def trap_cause(pending):
    """The cause of the interrupt taken when `pending` (mie & mip, and
    mstatus.MIE set) is not 0: external, then software, then timer."""
    for n in (MEI, MSI, MTI):
        if pending >> n & 1:
            return INTERRUPT | n
    return None


class Machine:
    def __init__(self, image=b"", rom_bits=ROM_BITS, ram_bits=RAM_BITS):
        """`rom_bits` and `ram_bits` are the memories' address widths in
        words: the workspace's are ROM_BITS and RAM_BITS; NuttX needs more
        (riscv-os/nuttx/README.md)."""
        image = image + b"\0" * (-len(image) % 4)
        self.rom_mask, self.ram_mask = (1 << rom_bits) - 1, (1 << ram_bits) - 1
        self.rom = [int.from_bytes(image[i:i + 4], "little") for i in range(0, len(image), 4)]
        assert len(self.rom) <= 1 << rom_bits, "the image is larger than the ROM"
        self.rom += [0] * ((1 << rom_bits) - len(self.rom))
        self.ram = [0] * (1 << ram_bits)
        self.x = [0] * 32
        self.pc = 0
        self.tick = 0
        self.random = 0
        self.keys = 0
        self.leds = 0
        self.speaker = []
        self.console = bytearray()
        self.screen = bytearray(128 * 128)
        self.terminal = bytearray(32 * 16)
        # CSRs (only the bits that are kept).
        self.mie_bit = self.mpie = 0
        self.mie = 0
        self.mtvec = self.mscratch = self.mepc = self.mcause = self.mtval = 0
        self.cycle = self.instret = 0
        # The CLINT. mtime is the tick count.
        self.msip = 0
        self.mtimecmp = 0
        # The external interrupt line: [(tick, level)], applied from that tick on.
        self.irq_schedule = []
        # The UART and its terminal: bytes typed, as [(tick, byte)], each
        # in the queue from that tick on; how many were taken; bytes sent.
        self.uart_ier = self.uart_lcr = self.uart_scr = 0
        self.rx = []
        self.rx_taken = 0
        self.tx = bytearray()
        self.stuck = False  # jumped to itself
        self.trapped = 0  # traps taken

    # ── what the CPU sees on a tick ──────────────────────────────────────
    def ext_irq(self, tick):
        level = 0
        for t, v in self.irq_schedule:
            if t <= tick:
                level = v
        return level

    def type_text(self, tick, data):
        """Bytes into the UART's receive queue, from tick `tick` on."""
        for b in data:
            self.rx.append((tick, b))

    def rx_ready(self, tick):
        return self.rx_taken < len(self.rx) and self.rx[self.rx_taken][0] <= tick

    def uart_irq(self, tick):
        return int(bool(self.uart_ier & 1) and self.rx_ready(tick))

    def mip(self, tick):
        """mip on tick `tick` (mtime is the tick)."""
        meip = self.ext_irq(tick) | self.uart_irq(tick)
        return (self.msip << MSI | int(tick >= self.mtimecmp) << MTI | meip << MEI)

    def uart_bytes(self, tick):
        """The UART's eight registers as read on tick `tick`."""
        dlab = self.uart_lcr >> 7 & 1
        rbr = self.rx[self.rx_taken][1] if self.rx_ready(tick) else 0
        return [0 if dlab else rbr, 0 if dlab else self.uart_ier, 0x04 if self.uart_irq(tick) else 0x01,
                self.uart_lcr, 0, 0x60 | int(self.rx_ready(tick)), 0xB0, self.uart_scr]

    def mstatus(self):
        return self.mie_bit << 3 | self.mpie << 7 | MSTATUS_MPP

    def csr_read(self, n, tick):
        """The value of CSR `n` on tick `tick`."""
        return {
            MSTATUS: self.mstatus(), MISA: MISA_VALUE, MIE: self.mie, MTVEC: self.mtvec, MSTATUSH: 0,
            MSCRATCH: self.mscratch, MEPC: self.mepc, MCAUSE: self.mcause, MTVAL: self.mtval,
            MIP: self.mip(tick),
            MCYCLE: self.cycle & M32, MCYCLEH: self.cycle >> 32, CYCLE: self.cycle & M32, CYCLEH: self.cycle >> 32,
            MINSTRET: self.instret & M32, MINSTRETH: self.instret >> 32,
            INSTRET: self.instret & M32, INSTRETH: self.instret >> 32,
            TIME: tick & M32, TIMEH: tick >> 32 & M32,
        }.get(n, 0)

    def csr_write(self, n, v):
        """Write CSR `n` (the counters are written by `step`)."""
        if n == MSTATUS:
            self.mie_bit, self.mpie = v >> 3 & 1, v >> 7 & 1
        elif n == MIE:
            self.mie = v & (1 << MSI | 1 << MTI | 1 << MEI)
        elif n == MTVEC:
            self.mtvec = v & ~3 & M32
        elif n == MSCRATCH:
            self.mscratch = v
        elif n == MEPC:
            self.mepc = v & ~3 & M32
        elif n == MCAUSE:
            self.mcause = v
        elif n == MTVAL:
            self.mtval = v

    # ── memory ───────────────────────────────────────────────────────────
    def read(self, addr, tick):
        """The word at `addr`, read on tick `tick`."""
        dev, word = addr >> 28, addr >> 2
        if dev == 0:
            return self.rom[word & self.rom_mask]
        if dev == 1:
            return self.ram[word & self.ram_mask]
        if dev == 4:
            return (self.keys, tick & M32, self.random, self.random)[addr >> 2 & 3]
        if dev == UART:
            regs = self.uart_bytes(tick)
            base = addr & 4
            return sum(regs[base + k] << 8 * k for k in range(4))
        if dev == CLINT:
            # Decoded by address bits 15..14 (which register) and 2 (which half).
            region, half = addr >> 14 & 3, addr >> 2 & 1
            if region == 0:
                return self.msip
            value = self.mtimecmp if region == 1 else tick
            return value >> 32 * half & M32
        return 0

    def write(self, addr, wdata, wmask):
        dev = addr >> 28
        byte = wdata >> 8 * (addr & 3) & 0xFF
        if dev == 1:
            word = addr >> 2 & self.ram_mask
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
                self.speaker.append((self.tick, "tone" if reg == 5 else "sample",
                                     wdata & (0xFFFF if reg == 5 else 0xFF)))
        elif dev == CLINT:
            region, half = addr >> 14 & 3, addr >> 2 & 1
            if region == 0:
                if wmask & 1:
                    self.msip = wdata & 1
            elif region == 1:
                shift = 32 * half
                old = self.mtimecmp >> shift & M32
                new = old & ~wmask & M32 | wdata & wmask
                self.mtimecmp = self.mtimecmp & ~(M32 << shift) & M64 | new << shift
            # mtime cannot be written.
        elif dev == UART:
            reg, dlab = addr & 7, self.uart_lcr >> 7 & 1
            if reg == 0 and not dlab:
                self.tx.append(byte)
            elif reg == 1 and not dlab:
                self.uart_ier = byte & 1
            elif reg == 3:
                self.uart_lcr = byte
            elif reg == 7:
                self.uart_scr = byte

    def _advance(self, ticks):
        for _ in range(ticks):
            self.tick += 1
            self.cycle = (self.cycle + 1) & M64
            self.random = xorshift(self.random)

    # ── one instruction ──────────────────────────────────────────────────
    def step(self):
        """One instruction, or the trap it takes. Returns False once the
        program has jumped to itself."""
        if self.stuck:
            return False
        pc = self.pc
        inst = self.rom[pc >> 2 & self.rom_mask]
        op, rd, f3 = inst & 0x7F, bits(inst, 11, 7), bits(inst, 14, 12)
        rs1, rs2 = self.x[bits(inst, 19, 15)], self.x[bits(inst, 24, 20)]
        f7b5 = bits(inst, 30, 30)
        ok = legal(inst)
        is_csr = op == 0x73 and f3 != 0 and ok
        if is_csr:
            n = bits(inst, 31, 20)
            writes = csr_writes(inst)
            if not csr_exists(n) or (writes and csr_read_only(n)):
                ok = False
        cause = tval = None
        extra = 0
        addr = None
        if not ok:
            cause, tval = CAUSE_ILLEGAL, inst
        elif op in (0x03, 0x23):
            addr = (rs1 + imm(inst, "I" if op == 0x03 else "S")) & M32
            if misaligned(addr, f3):
                cause = CAUSE_LOAD_MISALIGNED if op == 0x03 else CAUSE_STORE_MISALIGNED
                tval = addr
            elif op == 0x03 and addr >> 28 == 0:
                extra = 1  # the program ROM's second tick
        elif op == 0x33 and bits(inst, 31, 25) == 1:
            extra = rv32.MULDIV_TICKS - 1
        elif inst == ECALL:
            cause, tval = CAUSE_ECALL_M, 0
        elif inst == EBREAK:
            cause, tval = CAUSE_BREAKPOINT, pc
        # Where it goes when nothing traps.
        nxt = (pc + 4) & M32
        if op == 0x6F:
            nxt = (pc + imm(inst, "J")) & M32
        elif op == 0x67:
            nxt = (rs1 + imm(inst, "I")) & ~1 & M32
        elif op == 0x63 and branch_taken(f3, rs1, rs2):
            nxt = (pc + imm(inst, "B")) & M32
        if cause is None and ok and nxt & 2:
            cause, tval = CAUSE_FETCH_MISALIGNED, nxt
        # The last tick of the instruction, where it ends or traps.
        last = self.tick + extra
        pending = self.mie & self.mip(last) if self.mie_bit else 0
        if pending:
            cause, tval = trap_cause(pending), 0
        if cause is not None:
            self.mepc, self.mcause, self.mtval = pc, cause, tval
            self.mpie, self.mie_bit = self.mie_bit, 0
            self.pc = self.mtvec
            self.trapped += 1
            self._advance(1 + extra)
            return True
        # Execute.
        value = None
        counter_write = None
        if op == 0x37:
            value = imm(inst, "U")
        elif op == 0x17:
            value = pc + imm(inst, "U")
        elif op in (0x6F, 0x67):
            value = pc + 4
        elif op == 0x03:
            value = load_value(self.read(addr, last), addr & 3, f3)
            # Reading RBR takes the byte.
            if (addr >> 28 == UART and addr & 7 == 0 and not self.uart_lcr >> 7 & 1
                    and self.rx_ready(last)):
                self.rx_taken += 1
        elif op == 0x23:
            self.write(addr, *store_lanes(rs2, addr & 3, f3))
        elif op == 0x13:
            value = alu(f3, rs1, imm(inst, "I"), 0, f7b5 if f3 == 5 else 0)
        elif op == 0x33:
            value = muldiv(f3, rs1, rs2) if bits(inst, 31, 25) == 1 else alu(f3, rs1, rs2, f7b5, f7b5)
        elif inst == MRET:
            nxt = self.mepc
            self.mie_bit, self.mpie = self.mpie, 1
        elif is_csr:
            old = self.csr_read(n, last)
            src = bits(inst, 19, 15) if f3 & 4 else rs1
            if writes:
                new = csr_new(f3, old, src)
                if n in (MCYCLE, MCYCLEH, MINSTRET, MINSTRETH):
                    counter_write = (n, new)
                else:
                    self.csr_write(n, new)
            value = old
        if value is not None and rd:
            self.x[rd] = value & M32
        if inst == JUMP_TO_SELF or (op == 0x6F and nxt == pc):
            self.stuck = True
        self.pc = nxt & M32
        # The counters: up by one tick (cycle) and one instruction
        # (instret), unless this instruction wrote one of them.
        cycle_before = self.cycle + extra
        self._advance(1 + extra)
        self.instret = (self.instret + 1) & M64
        if counter_write:
            n, new = counter_write
            if n in (MCYCLE, MCYCLEH):
                lo, hi = cycle_before & M32, cycle_before >> 32
                self.cycle = (hi << 32 | new) if n == MCYCLE else (new << 32 | lo)
            else:
                before = (self.instret - 1) & M64
                lo, hi = before & M32, before >> 32
                self.instret = (hi << 32 | new) if n == MINSTRET else (new << 32 | lo)
        return True


def main():
    args = sys.argv[1:]
    opt = {"--max": "10000000", "--trace": None, "--irq": "", "--type": None,
           "--rom-bits": str(ROM_BITS), "--ram-bits": str(RAM_BITS)}
    flags, files = set(), []
    while args:
        a = args.pop(0)
        if a == "--terminal":
            flags.add(a)
        elif a in opt:
            opt[a] = args.pop(0)
        else:
            files.append(a)
    m = Machine(open(files[0], "rb").read(), int(opt["--rom-bits"]), int(opt["--ram-bits"]))
    m.irq_schedule = sorted((int(t, 0), int(v, 0)) for t, v in (p.split(":") for p in opt["--irq"].split(",") if p))
    if opt["--type"]:
        t, text = opt["--type"].split(":", 1)
        m.type_text(int(t, 0), text.encode().decode("unicode_escape").encode("latin-1"))
    trace = open(opt["--trace"], "w") if opt["--trace"] else None
    limit = int(opt["--max"])
    while m.tick < limit:
        if trace:
            trace.write(f"{m.pc:08x}\n")
        if not m.step():
            break
    if "--terminal" in flags:
        for row in range(16):
            print("".join(chr(c & 0x7F) if 32 <= c & 0x7F < 127 else " " for c in m.terminal[row * 32:row * 32 + 32]))
    sys.stdout.write(m.console.decode("latin-1"))
    sys.stdout.write(m.tx.decode("latin-1"))
    print(f"\n[{'stopped' if m.stuck else 'running'} at pc={m.pc:08x}, tick {m.tick}, "
          f"traps {m.trapped}, gp={m.x[3]:08x}, a0={m.x[10]:08x}]")
    return 0


if __name__ == "__main__":
    sys.exit(main())
