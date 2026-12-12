#!/usr/bin/env python3
"""The computer around the CPU: the root circuit of the `riscv-os`
workspace. It is the `riscv` computer (riscv/gen/computer.py, whose chips
are reused as they are) with one device more, the CLINT, and an external
interrupt line:

    python3 riscv-os/gen/computer.py > riscv-os/build/computer.json

Memory map (the top hex digit of an address picks the device):

    0 program ROM   1 RAM   2 screen   3 terminal   4 keys, timer, ...
    5 CLINT: msip (+0), mtimecmp (+0x4000), mtime (+0xBFF8)
    6 UART: a 16550 as far as a driver needs one (riscv-os/model/rv32os.py),
      joined to the root's Terminal part `tty`

The CLINT is decoded by address bits 15..14 (00 msip, 01 mtimecmp, 1x
mtime) and bit 2 (which half of a 64-bit register). mtime counts ticks
from power-on and cannot be written.
"""

import importlib.util
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
RV_GEN = os.path.join(ROOT, "riscv", "gen")
sys.path.insert(0, RV_GEN)
sys.path.insert(0, os.path.join(ROOT, "riscv", "model"))
sys.path.insert(0, os.path.join(ROOT, "riscv-os", "model"))
import lib  # noqa: E402
import rv32os as m  # noqa: E402
from lib import chip, const, formula, inp, out, part, place, sequence, table, unopt, use  # noqa: E402

spec = importlib.util.spec_from_file_location("riscv_computer", os.path.join(RV_GEN, "computer.py"))
rv = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rv)
# Ours replace these two, and the ROM is larger (2^16 words, 256 KiB).
lib.EDITS[:] = [e for e in lib.EDITS if e["circuit"] not in ("address_decoder", "main", "rom_port")]
rv.rom_port(m.ROM_BITS)

M32 = m.M32
M64 = m.M64
DEVICES = ["rom", "ram", "screen", "terminal", "io", "clint", "uart"]
BUTTONS, KEYS = rv.BUTTONS, rv.KEYS
assert m.RAM_BITS == rv.RAM_BITS

# ── address_decoder: the top hex digit ───────────────────────────────────
parts = [(0, 2, inp("addr", 32))]
wires = []
for i, d in enumerate(DEVICES):
    parts += [(1, i, const(f"digit_{i}", i, 4)), (2, i, part(f"match_{d}", "Eq", 4)), (3, i, out(f"is_{d}"))]
    wires += [["addr:28..32", f"match_{d}.a"], [f"digit_{i}", f"match_{d}.b"], [f"match_{d}", f"is_{d}"]]
chip("address_decoder", place(parts), wires,
     [formula("top digit", {f"is_{d}": f"(addr >> 28) == {i}" for i, d in enumerate(DEVICES)}, samples=200),
      table("each device", ["addr"], [f"is_{d}" for d in DEVICES],
            [[a] + [int(a >> 28 == i) for i in range(len(DEVICES))]
             for a in (0, 0x0000FFFC, 0x10000000, 0x1000FFFF, 0x20003FFF, 0x30000010, 0x40000004,
                       0x5000BFF8, 0x60000005, 0x70000000, 0xF0000000)]), unopt()])

# ── masked_write: a word with only the bits of `mask` replaced ───────────
chip("masked_write", place([
    (0, 0, inp("old", 32)), (0, 1, inp("new", 32)), (0, 2, inp("mask", 32)),
    (1, 2, part("not_mask", "Not", 32)), (2, 0, part("kept", "And", 32)), (2, 1, part("taken", "And", 32)),
    (3, 0, part("both", "Or", 32)), (4, 0, out("word", 32))]),
    [["old", "kept.a"], ["new", "taken.a"], ["mask", "not_mask", "taken.b"], ["not_mask", "kept.b"],
     ["kept", "both.a"], ["taken", "both.b"], ["both", "word"]],
    [formula("bits of mask from new", {"word": "(old & ~mask) | (new & mask)"}, samples=200), unopt()])

# ── clint: the machine timer and software interrupt ──────────────────────
# addr, wdata and wmask are cut into slices next to them: rows apart.
parts = [(0, 0, inp("addr", 32)), (0, 3, inp("write")), (0, 4, inp("wdata", 32)), (0, 6, inp("wmask", 32)),
         # mtime: ticks since power-on.
         (1, 8, const("zero_64", 0, 64)), (1, 9, const("one", 1, 1)), (2, 8, part("mtime_plus_1", "Add", 64)),
         (3, 8, part("mtime", "Delay", 64)),
         # Which register: bits 15..14 (00 msip, 01 mtimecmp), bit 2 (the high half).
         (1, 0, const("region_msip", 0, 2)), (1, 1, const("region_mtimecmp", 1, 2)),
         (2, 0, part("at_msip", "Eq", 2)), (2, 1, part("at_mtimecmp", "Eq", 2)),
         (3, 0, part("write_msip_region", "And")), (3, 1, part("write_mtimecmp", "And")),
         (2, 2, part("low_half", "Not")), (4, 1, part("write_lo", "And")), (4, 2, part("write_hi", "And")),
         (4, 0, part("write_msip", "And")),
         (5, 0, part("msip_reg", "Register")),
         (5, 1, use("cmp_lo_new", "masked_write")), (5, 2, use("cmp_hi_new", "masked_write")),
         (6, 1, part("mtimecmp_lo", "Register", 32)), (6, 2, part("mtimecmp_hi", "Register", 32)),
         (7, 2, part("mtimecmp", "Merge", widths=[32, 32])),
         # MTIP: mtime >= mtimecmp.
         (8, 3, part("before_cmp", "LtU", 64)), (9, 3, part("reached", "Not")),
         # Reads.
         (7, 0, part("msip_word", "Extend", **{"from": 1, "to": 32, "signed": False})),
         (8, 1, part("mtimecmp_half", "Mux", 32)), (8, 8, part("mtime_half", "Mux", 32)),
         (9, 0, part("msip_or_mtimecmp", "Mux", 32)), (10, 1, part("read", "Mux", 32)),
         (11, 0, out("rdata", 32)), (11, 2, out("msip")), (11, 3, out("mtip")), (11, 8, out("mtime_out", 64))]
wires = [["zero_64", "mtime_plus_1.b"], ["one", "mtime_plus_1.cin"], ["mtime_plus_1.sum", "mtime"],
         ["mtime", "mtime_plus_1.a", "before_cmp.a", "mtime_out"],
         ["mtime:0..32", "mtime_half.a"], ["mtime:32..64", "mtime_half.b"],
         ["addr:14..16", "at_msip.a", "at_mtimecmp.a"], ["region_msip", "at_msip.b"],
         ["region_mtimecmp", "at_mtimecmp.b"],
         ["write", "write_msip_region.a", "write_mtimecmp.a"], ["at_msip", "write_msip_region.b"],
         ["at_mtimecmp", "write_mtimecmp.b"], ["addr:2", "low_half", "write_hi.b", "mtimecmp_half.sel",
                                                "mtime_half.sel"],
         ["write_mtimecmp", "write_lo.a", "write_hi.a"], ["low_half", "write_lo.b"],
         ["write_msip_region", "write_msip.a"], ["wmask:0", "write_msip.b"],
         ["wdata:0", "msip_reg.d"], ["write_msip", "msip_reg.en"],
         ["wdata", "cmp_lo_new.new", "cmp_hi_new.new"], ["wmask", "cmp_lo_new.mask", "cmp_hi_new.mask"],
         ["mtimecmp_lo", "cmp_lo_new.old", "mtimecmp.a0", "mtimecmp_half.a"],
         ["mtimecmp_hi", "cmp_hi_new.old", "mtimecmp.a1", "mtimecmp_half.b"],
         ["cmp_lo_new.word", "mtimecmp_lo.d"], ["cmp_hi_new.word", "mtimecmp_hi.d"],
         ["write_lo", "mtimecmp_lo.en"], ["write_hi", "mtimecmp_hi.en"],
         ["mtimecmp", "before_cmp.b"], ["before_cmp", "reached"], ["reached", "mtip"],
         ["msip_reg", "msip_word", "msip"], ["msip_word", "msip_or_mtimecmp.a"],
         ["mtimecmp_half", "msip_or_mtimecmp.b"], ["addr:14", "msip_or_mtimecmp.sel"],
         ["msip_or_mtimecmp", "read.a"], ["mtime_half", "read.b"], ["addr:15", "read.sel"], ["read", "rdata"]]
C = 0x50000000
# Step i's tick runs on the inputs of step i - 1 (they are latched then);
# its new inputs show at once in what it reads. mtime after step i is i + 1.
clint_steps = [
    {"set": {"addr": C + 0xBFF8}, "ticks": 1, "expect": {"mtime_out": 1, "mtip": 1, "rdata": 1}},
    {"set": {"addr": C + 0x4000, "write": 1, "wdata": 50, "wmask": M32}, "ticks": 1, "expect": {"rdata": 0, "mtip": 1}},
    {"set": {"addr": C + 0x4004, "wdata": 0}, "ticks": 1, "expect": {"rdata": 0, "mtip": 0}},
    {"set": {"write": 0, "addr": C + 0x4000}, "ticks": 1, "expect": {"rdata": 50, "mtip": 0}},
    {"set": {"addr": C + 0x4001, "write": 1, "wdata": 0x100, "wmask": 0xFF00}, "ticks": 1, "expect": {"rdata": 50}},
    {"set": {"write": 0}, "ticks": 1, "expect": {"rdata": 0x132}},
    {"set": {"addr": C, "write": 1, "wdata": 1, "wmask": 0xFF}, "ticks": 1, "expect": {"msip": 0, "rdata": 0}},
    {"set": {"write": 0}, "ticks": 1, "expect": {"msip": 1, "rdata": 1}},
    {"set": {"addr": C + 0xBFFC}, "ticks": 1, "expect": {"rdata": 0, "mtime_out": 9}},
    {"set": {"addr": C + 0xBFF8}, "ticks": 1, "expect": {"rdata": 10}},
    {"set": {"addr": C + 0x4000, "write": 1, "wdata": 13, "wmask": M32}, "ticks": 1, "expect": {"mtip": 0}},
    {"set": {"write": 0}, "ticks": 1, "expect": {"mtip": 0, "mtime_out": 12}},
    {"ticks": 1, "expect": {"mtip": 1, "mtime_out": 13}}]
chip("clint", place(parts), wires, [sequence("registers and the timer", clint_steps)])

# ── uart: a 16550 as far as a driver needs one ───────────────────────────
# The registers are bytes at offsets 0..7 (addr bits 2..0); a load reads the
# word of four that holds its byte. `read` is a load from the UART that
# ended this tick (the CPU's load_done): at offset 0 it takes the byte the
# terminal shows (`rx_take`). DLAB (LCR bit 7) hides THR, RBR and IER behind
# the divisor latches, which read 0 and keep nothing.
parts = [(0, 0, inp("addr", 32)), (0, 2, inp("write")), (0, 3, inp("byte", 8)), (0, 4, inp("read")),
         (0, 6, inp("rx", 8)), (0, 7, inp("rx_ready")),
         (1, 0, const("reg_thr", 0, 3)), (1, 1, const("reg_ier", 1, 3)), (1, 2, const("reg_lcr", 3, 3)),
         (1, 3, const("reg_scr", 7, 3)),
         (2, 0, part("at_thr", "Eq", 3)), (2, 1, part("at_ier", "Eq", 3)), (2, 2, part("at_lcr", "Eq", 3)),
         (2, 3, part("at_scr", "Eq", 3)),
         (2, 5, part("latches", "Not")),
         (3, 0, part("thr_open", "And")), (4, 0, part("send", "And")), (4, 4.5, part("take", "And")),
         (3, 1, part("ier_open", "And")), (4, 1, part("write_ier", "And")),
         (4, 2, part("write_lcr", "And")), (4, 3, part("write_scr", "And")),
         (5, 1, part("ier", "Register")), (5, 2, part("lcr", "Register", 8)), (5, 3, part("scr", "Register", 8)),
         # The interrupt: enabled, and a byte in.
         (6, 6, part("pending", "And")),
         # What a read sees.
         (6, 0, part("rbr", "Switch", 8)), (6, 1, part("ier_byte", "Extend", **{"from": 1, "to": 8, "signed": False})),
         (7, 1, part("ier_shown", "Switch", 8)),
         (6, 8, const("iir_none", 1, 8)), (6, 9, const("iir_rx", 4, 8)), (7, 8, part("iir", "Mux", 8)),
         (6, 10, const("zeros_4", 0, 4)), (6, 11, const("sent", 3, 2)), (6, 12, const("zero_1", 0, 1)),
         (7, 10, part("lsr", "Merge", widths=[1, 4, 2, 1])),
         (7, 12, const("zero_8", 0, 8)), (7, 13, const("msr", 0xB0, 8)),
         (8, 2, part("word_0", "Merge", widths=[8, 8, 8, 8])), (8, 10, part("word_1", "Merge", widths=[8, 8, 8, 8])),
         (9, 5, part("read_word", "Mux", 32)),
         (10, 0, out("tx", 8)), (10, 1, out("tx_write")), (10, 3, out("rx_take")), (10, 5, out("rdata", 32)),
         (10, 7, out("irq"))]
wires = [["addr:0..3", "at_thr.a", "at_ier.a", "at_lcr.a", "at_scr.a"], ["reg_thr", "at_thr.b"],
         ["reg_ier", "at_ier.b"], ["reg_lcr", "at_lcr.b"], ["reg_scr", "at_scr.b"],
         ["lcr:7", "latches"],
         ["at_thr", "thr_open.a"], ["latches", "thr_open.b", "ier_open.b", "rbr.en", "ier_shown.en"],
         ["thr_open", "send.a", "take.a"], ["write", "send.b", "write_ier.b", "write_lcr.b", "write_scr.b"],
         ["read", "take.b"],
         ["at_ier", "ier_open.a"], ["ier_open", "write_ier.a"], ["at_lcr", "write_lcr.a"],
         ["at_scr", "write_scr.a"],
         ["byte:0", "ier.d"], ["write_ier", "ier.en"], ["byte", "lcr.d", "scr.d", "tx"],
         ["write_lcr", "lcr.en"], ["write_scr", "scr.en"],
         ["send", "tx_write"], ["take", "rx_take"],
         ["ier", "pending.a", "ier_byte"], ["rx_ready", "pending.b", "lsr.a0"], ["pending", "irq", "iir.sel"],
         ["rx", "rbr.d"], ["ier_byte", "ier_shown.d"], ["iir_none", "iir.a"], ["iir_rx", "iir.b"],
         ["zeros_4", "lsr.a1"], ["sent", "lsr.a2"], ["zero_1", "lsr.a3"],
         ["rbr", "word_0.a0"], ["ier_shown", "word_0.a1"], ["iir", "word_0.a2"], ["lcr", "word_0.a3"],
         ["zero_8", "word_1.a0"], ["lsr", "word_1.a1"], ["msr", "word_1.a2"], ["scr", "word_1.a3"],
         ["word_0", "read_word.a"], ["word_1", "read_word.b"], ["addr:2", "read_word.sel"],
         ["read_word", "rdata"]]
U = 0x60000000
# Step i's tick runs on the inputs of step i - 1 (registers take them then);
# what a step expects is read with its own inputs, after that tick.
uart_steps = [
    {"set": {"addr": U + 5, "rx": 0x41, "rx_ready": 1}, "ticks": 1, "expect": {"rdata": 0xB06100, "irq": 0}},
    {"set": {"addr": U + 1, "write": 1, "byte": 1}, "ticks": 1,
     "expect": {"rdata": 0x00010041, "irq": 0, "tx_write": 0}},
    {"set": {"write": 0}, "ticks": 1, "expect": {"rdata": 0x00040141, "irq": 1}},
    # A read of RBR takes the byte; a read elsewhere does not.
    {"set": {"addr": U, "read": 1}, "ticks": 1, "expect": {"rx_take": 1}},
    {"set": {"addr": U + 5}, "ticks": 1, "expect": {"rx_take": 0}},
    {"set": {"read": 0, "addr": U, "write": 1, "byte": 0x5A}, "ticks": 1, "expect": {"tx": 0x5A, "tx_write": 1}},
    # DLAB: THR, RBR and IER are the divisor latches.
    {"set": {"addr": U + 3, "byte": 0x80}, "ticks": 1, "expect": {"tx_write": 0}},
    {"set": {"addr": U, "byte": 0x0C}, "ticks": 1, "expect": {"tx_write": 0, "rdata": 0x80040000}},
    {"set": {"read": 1, "write": 0}, "ticks": 1, "expect": {"rx_take": 0}},
    {"set": {"read": 0, "addr": U + 3, "write": 1, "byte": 0x03}, "ticks": 1},
    {"set": {"addr": U + 7, "byte": 0xA5}, "ticks": 1},
    {"set": {"addr": U + 4, "write": 0, "rx_ready": 0}, "ticks": 1, "expect": {"rdata": 0xA5B06000, "irq": 0}}]
chip("uart", place(parts), wires, [sequence("registers, a byte in and out, DLAB", uart_steps)])

# ── main: the computer ───────────────────────────────────────────────────
parts = [(0, 0, inp("reset")), (0, 1, inp("external_irq"))]
parts += [(0, 9 + i, inp(b, key=KEYS[b])) for i, b in enumerate(BUTTONS)]
parts += [
    (1, 2, use("cpu", "cpu")), (3, 0, use("program", "rom_port")),
    (3, 3, use("device", "address_decoder")), (4, 1, part("read_rom", "And")),
    (4, 4, part("ram_mask", "Switch", 32)), (5, 4, part("ram", "Ram2", 32, addr_bits=m.RAM_BITS, reads=1, mask=True)),
    (4, 6, use("stored_byte", "pick_byte")), (4, 7, part("write_screen", "And")),
    (4, 8, part("write_terminal", "And")),
    (10, 3, part("screen", "Screen", mode="Framebuffer", width=128, height=128, palette="Rgb332", scale=3)),
    (10.5, 8, part("terminal", "Screen", mode="Text", width=32, height=16, scale=2)),
    (4, 10, part("write_io", "And")), (5, 11, use("devices", "io")),
    (4, 13, part("write_clint", "And")), (5, 14, use("timer", "clint")),
    (4, 17, part("write_uart", "And")), (4, 18, part("uart_load", "And")), (5, 18, use("serial", "uart")),
    (6, 20, part("any_irq", "Or")),
    (10.5, 19, part("tty", "Terminal", cols=80, rows=25, scale=1)),
    (6, 2, part("read_ram_or_rom", "Mux", 32)), (7, 2, part("read_io", "Mux", 32)), (8, 2, part("read_clint", "Mux", 32)),
    (8, 0.8, part("read_uart", "Mux", 32)),
    (7, 0, part("pc", "Display", 32)), (7, 14, part("leds", "Display", 32)),
    (7, 15, out("console", 8)), (7, 16, out("console_write")), (7, 17, out("trap")),
]
wires = [
    ["reset", "cpu.reset", "program.reset"], ["external_irq", "any_irq.a"], ["serial.irq", "any_irq.b"],
    ["any_irq", "cpu.meip"],
    ["cpu.pc_out", "program.pc", "pc"], ["program.inst", "cpu.inst"], ["program.ready", "cpu.ready"],
    ["cpu.addr", "program.addr", "device.addr", "devices.addr", "timer.addr", "serial.addr"],
    ["cpu.mem_read", "read_rom.a"], ["device.is_rom", "read_rom.b", "read_ram_or_rom.sel"],
    ["read_rom", "program.read_data"],
    [f"cpu.addr:2..{2 + m.RAM_BITS}", "ram.waddr", "ram.raddr0"],
    ["cpu.wdata", "ram.wdata", "stored_byte.word", "devices.wdata", "timer.wdata"],
    ["cpu.wmask", "ram_mask.d", "timer.wmask"], ["device.is_ram", "ram_mask.en"], ["ram_mask", "ram.we"],
    ["cpu.addr:0..2", "stored_byte.offset"],
    ["cpu.mem_write", "write_screen.a", "write_terminal.a", "write_io.a", "write_clint.a", "write_uart.a"],
    ["device.is_screen", "write_screen.b"], ["device.is_terminal", "write_terminal.b"],
    ["device.is_io", "write_io.b", "read_io.sel"], ["device.is_clint", "write_clint.b", "read_clint.sel"],
    ["device.is_uart", "write_uart.b", "uart_load.b", "read_uart.sel"],
    ["write_uart", "serial.write"], ["cpu.load_done", "uart_load.a"], ["uart_load", "serial.read"],
    ["serial.tx", "tty.tx"], ["serial.tx_write", "tty.tx_write"], ["serial.rx_take", "tty.rx_take"],
    ["tty.rx", "serial.rx"], ["tty.rx_ready", "serial.rx_ready"],
    ["cpu.addr:0..14", "screen.addr"], ["write_screen", "screen.we"], ["stored_byte.byte", "screen.wdata"],
    ["cpu.addr:0..9", "terminal.addr"], ["write_terminal", "terminal.we"],
    ["stored_byte.byte", "terminal.char", "devices.byte", "serial.byte"],
    ["write_io", "devices.write"], *[[b, f"devices.{b}"] for b in BUTTONS],
    ["write_clint", "timer.write"],
    ["timer.mtime_out", "cpu.mtime"], ["timer.msip", "cpu.msip"], ["timer.mtip", "cpu.mtip"],
    ["ram.rdata0", "read_ram_or_rom.a"], ["program.data", "read_ram_or_rom.b"],
    ["read_ram_or_rom", "read_io.a"], ["devices.rdata", "read_io.b"],
    ["read_io", "read_clint.a"], ["timer.rdata", "read_clint.b"], ["read_clint", "read_uart.a"],
    ["serial.rdata", "read_uart.b"], ["read_uart", "cpu.rdata"],
    ["devices.leds", "leds"], ["devices.console", "console"], ["devices.console_write", "console_write"],
    ["cpu.trap", "trap"],
]
lib.EDITS.append({"circuit": "main", "ops": [{"add": place(parts)}, {"wire": wires}]})

if __name__ == "__main__":
    lib.emit()
