#!/usr/bin/env python3
"""The computer around the CPU: the root circuit of the `riscv-os`
workspace. It is the `riscv` computer (riscv/gen/computer.py, whose chips
are reused as they are) with one device more, the CLINT, and an external
interrupt line:

    python3 riscv-os/gen/computer.py > riscv-os/build/computer.json

Memory map (the top hex digit of an address picks the device):

    0 program ROM   1 RAM   2 screen   3 terminal   4 keys, timer, ...
    5 CLINT: msip (+0), mtimecmp (+0x4000), mtime (+0xBFF8)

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
# Ours replace these two.
lib.EDITS[:] = [e for e in lib.EDITS if e["circuit"] not in ("address_decoder", "main")]

M32 = m.M32
M64 = m.M64
DEVICES = ["rom", "ram", "screen", "terminal", "io", "clint"]
BUTTONS, KEYS = rv.BUTTONS, rv.KEYS
assert m.ROM_BITS == rv.ROM_BITS and m.RAM_BITS == rv.RAM_BITS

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
                       0x5000BFF8, 0x60000000, 0xF0000000)]), unopt()])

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
    (6, 2, part("read_ram_or_rom", "Mux", 32)), (7, 2, part("read_io", "Mux", 32)), (8, 2, part("read_clint", "Mux", 32)),
    (7, 0, part("pc", "Display", 32)), (7, 14, part("leds", "Display", 32)),
    (7, 15, out("console", 8)), (7, 16, out("console_write")), (7, 17, out("trap")),
]
wires = [
    ["reset", "cpu.reset", "program.reset"], ["external_irq", "cpu.meip"],
    ["cpu.pc_out", "program.pc", "pc"], ["program.inst", "cpu.inst"], ["program.ready", "cpu.ready"],
    ["cpu.addr", "program.addr", "device.addr", "devices.addr", "timer.addr"],
    ["cpu.mem_read", "read_rom.a"], ["device.is_rom", "read_rom.b", "read_ram_or_rom.sel"],
    ["read_rom", "program.read_data"],
    [f"cpu.addr:2..{2 + m.RAM_BITS}", "ram.waddr", "ram.raddr0"],
    ["cpu.wdata", "ram.wdata", "stored_byte.word", "devices.wdata", "timer.wdata"],
    ["cpu.wmask", "ram_mask.d", "timer.wmask"], ["device.is_ram", "ram_mask.en"], ["ram_mask", "ram.we"],
    ["cpu.addr:0..2", "stored_byte.offset"],
    ["cpu.mem_write", "write_screen.a", "write_terminal.a", "write_io.a", "write_clint.a"],
    ["device.is_screen", "write_screen.b"], ["device.is_terminal", "write_terminal.b"],
    ["device.is_io", "write_io.b", "read_io.sel"], ["device.is_clint", "write_clint.b", "read_clint.sel"],
    ["cpu.addr:0..14", "screen.addr"], ["write_screen", "screen.we"], ["stored_byte.byte", "screen.wdata"],
    ["cpu.addr:0..9", "terminal.addr"], ["write_terminal", "terminal.we"],
    ["stored_byte.byte", "terminal.char", "devices.byte"],
    ["write_io", "devices.write"], *[[b, f"devices.{b}"] for b in BUTTONS],
    ["write_clint", "timer.write"],
    ["timer.mtime_out", "cpu.mtime"], ["timer.msip", "cpu.msip"], ["timer.mtip", "cpu.mtip"],
    ["ram.rdata0", "read_ram_or_rom.a"], ["program.data", "read_ram_or_rom.b"],
    ["read_ram_or_rom", "read_io.a"], ["devices.rdata", "read_io.b"],
    ["read_io", "read_clint.a"], ["timer.rdata", "read_clint.b"], ["read_clint", "cpu.rdata"],
    ["devices.leds", "leds"], ["devices.console", "console"], ["devices.console_write", "console_write"],
    ["cpu.trap", "trap"],
]
lib.EDITS.append({"circuit": "main", "ops": [{"add": place(parts)}, {"wire": wires}]})

if __name__ == "__main__":
    lib.emit()
