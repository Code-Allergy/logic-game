#!/usr/bin/env python3
"""The CPU of the `riscv-os` workspace: the `riscv` CPU (RV32IM, one
instruction per tick) plus what an operating system needs: Zicsr and the
machine-mode CSRs, traps and interrupts, MRET (riscv-os/README.md).

    python3 riscv-os/gen/cpu.py > riscv-os/build/cpu.json

Every chip of riscv/gen/cpu.py is reused as it is (they are loaded from
there, so the two workspaces cannot drift apart), except `cpu`, which is
made again here with the new chips:

    system_decode  ECALL, EBREAK, MRET, WFI and the six CSR instructions
    legality       is this an instruction at all?
    align_check    a load or store at an address its size does not divide
    csr_alu        the value a CSR instruction writes
    csr_index      which CSR a number names (a ROM), whether it exists, is read-only
    csr_regs       mstatus, mie, mtvec, mscratch, mepc, mcause, mtval
    counters       mcycle and minstret, 64 bits each
    csr_read       the value of the CSR an instruction names: a tree of muxes
    csr_file       the last four together
    trap_unit      whether this instruction traps, the cause, mtval

The decoder's `halt` (an unknown instruction) is not used: `legality`
decides instead, and an illegal instruction traps. Tests are generated
from the reference model (riscv-os/model/rv32os.py).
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


def load_riscv(name):
    """Run riscv/gen/<name>.py as a module: its chips join lib.EDITS."""
    spec = importlib.util.spec_from_file_location("riscv_" + name, os.path.join(RV_GEN, name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


rv = load_riscv("cpu")
# Our own `cpu` replaces riscv's.
lib.EDITS[:] = [e for e in lib.EDITS if e["circuit"] != "cpu"]
CLASSES = rv.CLASSES
enc_i, enc_r, enc_s, enc_b, enc_j, enc_u = rv.enc_i, rv.enc_r, rv.enc_s, rv.enc_b, rv.enc_j, rv.enc_u
NOP = rv.NOP
M32 = m.M32
M64 = m.M64


def enc_csr(f3, csr, rs1, rd):
    return csr << 20 | rs1 << 15 | f3 << 12 | rd << 7 | 0x73


def or_chain(parts, wires, name, sources, col, row, dcol=0.5, drow=0.5):
    """2-input ORs over `sources`, one after the other; returns the last."""
    acc = sources[0]
    for i, s in enumerate(sources[1:]):
        g = name if i == len(sources) - 2 else f"{name}_{i}"
        parts.append((col + i * dcol, row + i * drow, part(g, "Or")))
        wires.extend([[acc, f"{g}.a"], [s, f"{g}.b"]])
        acc = g
    return acc


# Instructions the tests use, beside random words.
SAMPLES = [m.ECALL, m.EBREAK, m.MRET, m.WFI, 0, M32, 1, 0x00001067, 0x00002063, 0x00003003, 0x00003023,
           0x02001013, 0x40001013, 0x80005013, 0x40005013, 0x40001033, 0x40000033, 0x40005033, 0x02000033,
           0x0200F033, 0x08000033, 0x0000200F, 0x0000100F, 0x0FF0000F, 0x00004073, 0x10200073, 0x00200073,
           0x12000073, 0x00000173, 0x0000007B, 0x00000053, 0x0000202F,
           enc_csr(1, m.MSTATUS, 5, 6), enc_csr(2, m.CYCLE, 0, 7), enc_csr(3, m.MHARTID, 0, 1),
           enc_csr(5, m.MTVEC, 31, 0), enc_csr(6, m.MIE, 0, 3), enc_csr(7, m.MIP, 8, 0),
           enc_i(5, 1, 0, 2), enc_i(-1, 2, 0, 1, 0x67), enc_b(8, 1, 2, 7), enc_i(4, 2, 5, 7, 0x03),
           enc_s(-4, 9, 8, 2), enc_u(0x12345, 5), enc_j(-4, 1), enc_u(1, 2, 0x17)]


def sample_words(seed, n):
    r = lib.rng(seed)
    opcodes = [0x37, 0x17, 0x6F, 0x67, 0x63, 0x03, 0x23, 0x13, 0x33, 0x0F, 0x73]
    words = SAMPLES + [r.getrandbits(32) for _ in range(n)]
    # Random words with each real opcode, so that every class is covered.
    words += [r.getrandbits(25) << 7 | op for op in opcodes for _ in range(n // 4)]
    return words


# ── system_decode: the SYSTEM opcode ─────────────────────────────────────
SYS_OUT = ["is_system", "is_csr", "is_ecall", "is_ebreak", "is_mret", "is_wfi", "legal", "csr_writes", "csr_imm"]
parts = [(0, 0, inp("inst", 32)),
         (1, 0, const("opcode_system", 0x73, 7)), (2, 0, part("match_system", "Eq", 7)),
         (1, 1, const("funct3_zero", 0, 3)), (2, 1, part("funct3_is_0", "Eq", 3)),
         (1, 2, const("funct3_four", 4, 3)), (2, 2, part("funct3_is_4", "Eq", 3)),
         (3, 1, part("funct3_not_0", "Not")), (3, 2, part("funct3_not_4", "Not")),
         (4, 1, part("csr_funct3", "And")), (5, 1, part("csr_class", "And")),
         (4, 3, part("rs1_field_used", "ReduceOr", 5)), (1, 3, const("op_rw", 1, 2)), (2, 3, part("is_rw", "Eq", 2)),
         (5, 3, part("writes", "Or"))]
wires = [["inst:0..7", "match_system.a"], ["opcode_system", "match_system.b"],
         ["inst:12..15", "funct3_is_0.a", "funct3_is_4.a"], ["funct3_zero", "funct3_is_0.b"],
         ["funct3_four", "funct3_is_4.b"], ["funct3_is_0", "funct3_not_0"], ["funct3_is_4", "funct3_not_4"],
         ["funct3_not_0", "csr_funct3.a"], ["funct3_not_4", "csr_funct3.b"], ["csr_funct3", "csr_class.a"],
         ["match_system", "csr_class.b", "is_system"], ["csr_class", "is_csr"],
         ["inst:15..20", "rs1_field_used"], ["inst:12..14", "is_rw.a"], ["op_rw", "is_rw.b"],
         ["is_rw", "writes.a"], ["rs1_field_used", "writes.b"], ["writes", "csr_writes"], ["inst:14", "csr_imm"]]
for i, (n, word) in enumerate((("ecall", m.ECALL), ("ebreak", m.EBREAK), ("mret", m.MRET), ("wfi", m.WFI))):
    parts += [(1, 5 + i, const(f"word_{n}", word, 32)), (2, 5 + i, part(f"match_{n}", "Eq", 32))]
    wires += [["inst", f"match_{n}.a"], [f"word_{n}", f"match_{n}.b"], [f"match_{n}", f"is_{n}"]]
or_chain(parts, wires, "privileged", ["match_ecall", "match_ebreak", "match_mret", "match_wfi"], 3, 5)
parts.append((5, 6.5, part("any_legal", "Or")))
wires += [["privileged", "any_legal.a"], ["csr_class", "any_legal.b"], ["any_legal", "legal"]]
parts += [(7, i, out(n)) for i, n in enumerate(SYS_OUT)]
rows = []
for w in sample_words(11, 60):
    is_sys = int(w & 0x7F == 0x73)
    f3 = w >> 12 & 7
    is_csr = int(is_sys and f3 not in (0, 4))
    rows.append([w, is_sys, is_csr, int(w == m.ECALL), int(w == m.EBREAK), int(w == m.MRET), int(w == m.WFI),
                 int(is_sys and m.legal(w)), int(m.csr_writes(w)), w >> 14 & 1])
chip("system_decode", place(parts), wires, [table("system instructions", ["inst"], SYS_OUT, rows), unopt()])

# ── legality: is this an instruction of the machine? ─────────────────────
# A small ROM says which funct3 values each class allows; arithmetic checks
# funct7. SYSTEM is decided by system_decode.
F3_CLASSES = [("jalr", (0,)), ("branch", (0, 1, 4, 5, 6, 7)), ("load", (0, 1, 2, 4, 5)), ("store", (0, 1, 2)),
              ("fence", (0, 1))]
f3_table = [sum(1 << k for k, (_, ok) in enumerate(F3_CLASSES) if f3 in ok) for f3 in range(8)]
parts = [(0, i, inp(f"is_{c}")) for i, c in enumerate(CLASSES)]
parts += [(0, 10, inp("funct3", 3)), (0, 11, inp("funct7", 7)), (0, 12, inp("system_legal"))]
parts += [(1, 10, part("funct3_allowed", "Rom", len(F3_CLASSES), addr_bits=3, contents=f3_table))]
wires = [["funct3", "funct3_allowed.addr"]]
ok_terms = ["is_lui", "is_auipc", "is_jal"]
for k, (c, _) in enumerate(F3_CLASSES):
    parts.append((2, 3 + k, part(f"{c}_ok", "And")))
    wires += [[f"is_{c}", f"{c}_ok.a"], [f"funct3_allowed.data:{k}", f"{c}_ok.b"]]
    ok_terms.append(f"{c}_ok")
# funct7 of arithmetic: 0, or 0x20 (SUB, SRA, SRAI), or 1 (the M extension, register form only).
parts += [(1, 12, const("f7_zero", 0, 7)), (1, 13, const("f7_alt", 0x20, 7)), (1, 14, const("f7_muldiv", 1, 7)),
          (2, 12, part("funct7_is_0", "Eq", 7)), (2, 13, part("funct7_is_alt", "Eq", 7)),
          (2, 14, part("funct7_is_muldiv", "Eq", 7)),
          (1, 15, const("f3_zero", 0, 3)), (2, 15, part("funct3_is_0", "Eq", 3)),
          (1, 16, const("f3_shift", 1, 2)), (2, 16, part("is_shift", "Eq", 2)),
          (3, 13, part("alt_allowed", "And")), (3, 14, part("alt_ok", "And")),
          # op_imm: a shift needs funct7 0 (or 0x20 for SRAI); the rest have no funct7.
          (3, 16, part("not_shift", "Not")), (4, 15, part("shift_ok", "Or")), (4, 16, part("op_imm_funct7_ok", "Or")),
          (5, 16, part("op_imm_ok", "And")),
          # op: funct7 0 or 1, or 0x20 for SUB and SRA.
          (4, 12, part("op_funct7_ok_0", "Or")), (5, 12, part("op_funct7_ok", "Or")), (6, 12, part("op_ok", "And"))]
wires += [["funct7", "funct7_is_0.a", "funct7_is_alt.a", "funct7_is_muldiv.a"], ["f7_zero", "funct7_is_0.b"],
          ["f7_alt", "funct7_is_alt.b"], ["f7_muldiv", "funct7_is_muldiv.b"],
          # funct7 0x20 is SUB (funct3 0) and SRA, SRAI (funct3 5: a shift, bit 2 set).
          ["funct3:0..2", "is_shift.a"], ["f3_shift", "is_shift.b"],
          ["funct3", "funct3_is_0.a"], ["f3_zero", "funct3_is_0.b"],
          ["funct3:2", "alt_allowed.a"], ["is_shift", "alt_allowed.b"],
          ["alt_allowed", "add_or_sra.a"], ["funct3_is_0", "add_or_sra.b"],
          ["add_or_sra", "alt_ok.a"], ["funct7_is_alt", "alt_ok.b"],
          ["is_shift", "not_shift"], ["funct7_is_0", "shift_ok.a"], ["shift_right_alt", "shift_ok.b"],
          ["not_shift", "op_imm_funct7_ok.a"], ["shift_ok", "op_imm_funct7_ok.b"],
          ["is_op_imm", "op_imm_ok.a"], ["op_imm_funct7_ok", "op_imm_ok.b"],
          ["funct7_is_0", "op_funct7_ok_0.a"], ["funct7_is_muldiv", "op_funct7_ok_0.b"],
          ["op_funct7_ok_0", "op_funct7_ok.a"], ["alt_ok", "op_funct7_ok.b"],
          ["is_op", "op_ok.a"], ["op_funct7_ok", "op_ok.b"]]
# SRAI: funct3 5 (shift, bit 2 set) with funct7 0x20.
parts += [(3, 15, part("add_or_sra", "Or")), (3, 17, part("shift_right_alt", "And"))]
wires += [["alt_allowed", "shift_right_alt.a"], ["funct7_is_alt", "shift_right_alt.b"]]
ok_terms += ["op_imm_ok", "op_ok", "system_legal"]
or_chain(parts, wires, "any_ok", ok_terms, 7, 2, 0.4, 1.2)
parts.append((13, 8, out("legal")))
wires.append(["any_ok", "legal"])
rows = []
for w in sample_words(12, 80):
    op = w & 0x7F
    is_ = [int(op == rv.OPCODES[c]) for c in CLASSES]
    sys_legal = int(op == 0x73 and m.legal(w))
    rows.append(is_ + [w >> 12 & 7, w >> 25, sys_legal, int(m.legal(w))])
chip("legality", place(parts), wires,
     [table("instructions", [f"is_{c}" for c in CLASSES] + ["funct3", "funct7", "system_legal"], ["legal"], rows),
      unopt()])

# ── align_check: misaligned loads and stores ─────────────────────────────
# funct3 bits 1..0: 1 a half (needs an even address), 2 a word (a multiple of 4).
chip("align_check", place([
    (0, 0, inp("addr", 2)), (0, 2, inp("funct3", 3)),
    (1, 1, part("low_bits", "Or")), (2, 0, part("half_odd", "And")), (2, 1, part("word_off", "And")),
    (3, 0, part("any", "Or")), (4, 0, out("misaligned"))]),
    [["addr:0", "low_bits.a", "half_odd.a"], ["addr:1", "low_bits.b"], ["funct3:0", "half_odd.b"],
     ["low_bits", "word_off.a"], ["funct3:1", "word_off.b"], ["half_odd", "any.a"], ["word_off", "any.b"],
     ["any", "misaligned"]],
    [table("sizes", ["addr", "funct3"], ["misaligned"],
           [[a, f3, int(m.misaligned(a, f3))] for a in range(4) for f3 in (0, 1, 2, 4, 5)]), unopt()])

# ── csr_alu: what a CSR instruction writes ───────────────────────────────
# op (funct3 bits 1..0): 1 write src, 2 set its bits, 3 clear them.
chip("csr_alu", place([
    (0, 0, inp("old", 32)), (0, 1, inp("src", 32)), (0, 2, inp("op", 2)),
    (1, 1, part("set_bits", "Or", 32)), (1, 2, part("not_src", "Not", 32)), (2, 2, part("clear_bits", "And", 32)),
    (3, 1, part("set_or_clear", "Mux", 32)), (4, 0, part("pick", "Mux", 32)), (5, 0, out("new", 32))]),
    [["old", "set_bits.a", "clear_bits.a"], ["src", "set_bits.b", "not_src", "pick.a"],
     ["not_src", "clear_bits.b"], ["set_bits", "set_or_clear.a"], ["clear_bits", "set_or_clear.b"],
     ["op:0", "set_or_clear.sel"], ["set_or_clear", "pick.b"], ["op:1", "pick.sel"], ["pick", "new"]],
    [table("write, set, clear", ["old", "src", "op"], ["new"],
           [[o, s, op, m.csr_new(op, o, s)] for o in lib.words(lib.rng(13), 3) for s in lib.words(lib.rng(14), 1)[:8]
            for op in (1, 2, 3)]), unopt()])

# ── csr_index: which CSR a number names ──────────────────────────────────
CSR_NAMES = {m.MSTATUS: "mstatus", m.MISA: "misa", m.MIE: "mie", m.MTVEC: "mtvec", m.MSTATUSH: "mstatush",
             m.MSCRATCH: "mscratch", m.MEPC: "mepc", m.MCAUSE: "mcause", m.MTVAL: "mtval", m.MIP: "mip",
             m.MCYCLE: "mcycle", m.MINSTRET: "minstret", m.MCYCLEH: "mcycleh", m.MINSTRETH: "minstreth",
             m.CYCLE: "cycle", m.TIME: "time", m.INSTRET: "instret", m.CYCLEH: "cycleh", m.TIMEH: "timeh",
             m.INSTRETH: "instreth", m.MVENDORID: "mvendorid", m.MARCHID: "marchid", m.MIMPID: "mimpid",
             m.MHARTID: "mhartid", m.MCONFIGPTR: "mconfigptr"}
assert sorted(CSR_NAMES) == sorted(m.CSRS)
# The value each CSR reads, for those that are not 0 (the rest only exist).
VALUES = {"mstatus": "mstatus", "misa": "misa_value", "mie": "mie", "mtvec": "mtvec", "mscratch": "mscratch",
          "mepc": "mepc", "mcause": "mcause", "mtval": "mtval", "mip": "mip",
          "mcycle": "cycle:0..32", "mcycleh": "cycle:32..64", "cycle": "cycle:0..32", "cycleh": "cycle:32..64",
          "minstret": "instret:0..32", "minstreth": "instret:32..64", "instret": "instret:0..32",
          "instreth": "instret:32..64", "time": "mtime:0..32", "timeh": "mtime:32..64"}
# The ones an instruction writes (a register of csr_regs or counters).
WRITTEN = ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval", "mcycle", "mcycleh",
           "minstret", "minstreth"]
assert set(WRITTEN) <= set(VALUES)
# One ROM, indexed by the CSR number, holds everything about it:
#   bits 4..0   the code csr_read picks its value by: 1 + its place in VALUES, 0 for a CSR that reads 0
#   bit 5       it exists
#   bits 6..16  one bit per CSR of WRITTEN, set for that one
CODE_BITS = 5
EXISTS_BIT = CODE_BITS
WRITTEN_BIT = CODE_BITS + 1
assert len(VALUES) < 1 << CODE_BITS


def index_word(n):
    name = CSR_NAMES.get(n)
    if name is None:
        return 0
    word = (list(VALUES).index(name) + 1 if name in VALUES else 0) | 1 << EXISTS_BIT
    if name in WRITTEN:
        word |= 1 << (WRITTEN_BIT + WRITTEN.index(name))
    return word


INDEX_TABLE = [index_word(n) for n in range(max(CSR_NAMES) + 1)]
INDEX_OUT = [f"is_{n}" for n in WRITTEN]
parts = [(0, 0, inp("csr", 12)),
         (1, 0, part("table", "Rom", WRITTEN_BIT + len(WRITTEN), addr_bits=12, contents=INDEX_TABLE)),
         (1, 2, part("top_bits", "And")),
         (3, 0, out("code", CODE_BITS)), (3, 1, out("exists")), (3, 2, out("read_only"))]
parts += [(3, 3 + i * 0.95, out(n)) for i, n in enumerate(INDEX_OUT)]
wires = [["csr", "table.addr"], [f"table.data:0..{CODE_BITS}", "code"], [f"table.data:{EXISTS_BIT}", "exists"],
         ["csr:10", "top_bits.a"], ["csr:11", "top_bits.b"], ["top_bits", "read_only"]]
wires += [[f"table.data:{WRITTEN_BIT + i}", o] for i, o in enumerate(INDEX_OUT)]
rows = []
for n in list(m.CSRS) + [0x000, 0x302, 0x303, 0x306, 0x320, 0x3A0, 0x7A0, 0x180, 0xB01, 0xB03, 0xC03, 0xF10, 0xFFF,
                         0x100, 0x744, 0xF16]:
    name = CSR_NAMES.get(n)
    rows.append([n, index_word(n) & ((1 << CODE_BITS) - 1), int(m.csr_exists(n)), int(m.csr_read_only(n))] +
                [int(name == o[3:]) for o in INDEX_OUT])
chip("csr_index", place(parts), wires,
     [table("every CSR", ["csr"], ["code", "exists", "read_only"] + INDEX_OUT, rows), unopt()])

# ── counters: mcycle and minstret ────────────────────────────────────────
# cycle counts every tick, instret every instruction that retires. A CSR
# write to either half is done instead of the count, that tick.
parts = [(0, 0, inp("retire")), (0, 1, inp("wdata", 32)), (0, 2, inp("write")),
         (0, 3, inp("is_mcycle")), (0, 4, inp("is_mcycleh")), (0, 5, inp("is_minstret")), (0, 6, inp("is_minstreth")),
         (1, 7, const("zero", 0, 64)), (1, 8, const("one", 1, 1))]
wires = [["zero", "cycle_plus_1.b", "instret_plus.b"], ["one", "cycle_plus_1.cin"], ["retire", "instret_plus.cin"]]
for k, (name, step) in enumerate((("cycle", "cycle_plus_1"), ("instret", "instret_plus"))):
    r = 2 + 6 * k
    lo, hi = f"is_m{name}", f"is_m{name}h"
    parts += [(2, r, part(step, "Add", 64)),
              (2, r + 1, part(f"write_{name}_lo", "And")), (2, r + 2, part(f"write_{name}_hi", "And")),
              (3, r + 1, part(f"{name}_new_lo", "Merge", widths=[32, 32])),
              (3, r + 2, part(f"{name}_new_hi", "Merge", widths=[32, 32])),
              (4, r, part(f"{name}_pick_hi", "Mux", 64)), (5, r, part(f"{name}_pick_lo", "Mux", 64)),
              (6, r, part(name, "Delay", 64)), (7, r, out(f"{name}_out", 64))]
    wires += [[name, f"{step}.a", f"{name}_out"],
              ["write", f"write_{name}_lo.a", f"write_{name}_hi.a"], [lo, f"write_{name}_lo.b"],
              [hi, f"write_{name}_hi.b"],
              # A write to one half keeps the other.
              ["wdata", f"{name}_new_lo.a0", f"{name}_new_hi.a1"],
              [f"{name}:32..64", f"{name}_new_lo.a1"], [f"{name}:0..32", f"{name}_new_hi.a0"],
              [f"{step}.sum", f"{name}_pick_hi.a"], [f"{name}_new_hi", f"{name}_pick_hi.b"],
              [f"write_{name}_hi", f"{name}_pick_hi.sel"],
              [f"{name}_pick_hi", f"{name}_pick_lo.a"], [f"{name}_new_lo", f"{name}_pick_lo.b"],
              [f"write_{name}_lo", f"{name}_pick_lo.sel"], [f"{name}_pick_lo", name]]


def counters_model(steps):
    cycle = instret = 0
    out_rows = []
    for st in steps:
        out_rows.append({"cycle_out": cycle, "instret_out": instret})
        c_next, i_next = (cycle + 1) & M64, (instret + st.get("retire", 0)) & M64
        if st.get("write"):
            v = st.get("wdata", 0)
            if st.get("is_mcycle"):
                c_next = cycle & ~M32 & M64 | v
            if st.get("is_mcycleh"):
                c_next = v << 32 | cycle & M32
            if st.get("is_minstret"):
                i_next = instret & ~M32 & M64 | v
            if st.get("is_minstreth"):
                i_next = v << 32 | instret & M32
        cycle, instret = c_next, i_next
    return out_rows


_script = [{"retire": 1}, {"retire": 0}, {"retire": 1}, {"write": 1, "is_mcycle": 1, "wdata": 0xFFFFFFFE},
           {"retire": 1}, {"retire": 1}, {"retire": 1}, {"write": 1, "is_minstreth": 1, "wdata": 7, "retire": 1},
           {"write": 1, "is_minstret": 1, "wdata": M32}, {"retire": 1}, {"write": 1, "is_mcycleh": 1, "wdata": 9},
           {}, {"retire": 1}, {"write": 0, "is_mcycle": 1, "wdata": 5}, {"retire": 1}]
# In a chip's test an input reaches the logic one tick after the step that
# sets it: step i's tick runs on the inputs of step i - 1 (all 0 for the
# first), and what step i expects is the state after that tick.
_expect = counters_model([{}] + _script)
_steps = []
_keys = ["retire", "write", "wdata", "is_mcycle", "is_mcycleh", "is_minstret", "is_minstreth"]
for i, st in enumerate(_script):
    _steps.append({"set": {k: st.get(k, 0) for k in _keys}, "ticks": 1, "expect": _expect[i + 1]})
chip("counters", place(parts), wires, [sequence("count and write", _steps)])

# ── csr_regs: the CSRs that are registers ────────────────────────────────
# A trap (trap): mepc, mcause and mtval are set, MPIE = MIE, MIE = 0.
# MRET (mret): MIE = MPIE, MPIE = 1. A CSR instruction (write) writes the
# one it names. Only one of the three happens in a tick. `reset` clears MIE.
parts = [(0, 0, inp("wdata", 32)), (0, 1, inp("write")), (0, 2, inp("trap")), (0, 3, inp("mret")),
         (0, 4, inp("reset")), (0, 5, inp("trap_pc", 32)), (0, 6, inp("trap_cause", 32)),
         (0, 7, inp("trap_tval", 32))]
parts += [(0, 8 + i, inp(f"is_{n}")) for i, n in enumerate(["mstatus", "mie", "mtvec", "mscratch", "mepc",
                                                                 "mcause", "mtval"])]
wires = []
for n in ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval"]:
    parts.append((1, 8 + ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval"].index(n),
                  part(f"write_{n}", "And")))
    wires += [["write", f"write_{n}.a"], [f"is_{n}", f"write_{n}.b"]]
# mstatus.MIE and MPIE.
parts += [(1, 0, const("zero_1", 0, 1)), (1, 1, const("one_1", 1, 1)),
          (2, 0, part("mie_after_mret_or_write", "Mux")), (3, 0, part("mie_next", "Mux")),
          (2, 1, part("mpie_after_mret_or_write", "Mux")), (3, 1, part("mpie_next", "Mux")),
          (2, 2, part("trap_or_mret", "Or")), (3, 2, part("mstatus_changes", "Or")),
          (4, 2, part("mie_changes", "Or")), (4, 3, part("mie_or_reset", "Mux")),
          (5, 0, part("global_mie", "Register")), (5, 1, part("mpie", "Register"))]
wires += [["wdata:3", "mie_after_mret_or_write.a"], ["mpie", "mie_after_mret_or_write.b"],
          ["mret", "mie_after_mret_or_write.sel", "mpie_after_mret_or_write.sel", "trap_or_mret.b"],
          ["mie_after_mret_or_write", "mie_next.a"], ["zero_1", "mie_next.b", "mie_or_reset.b"],
          ["trap", "mie_next.sel", "mpie_next.sel", "trap_or_mret.a"],
          ["wdata:7", "mpie_after_mret_or_write.a"], ["one_1", "mpie_after_mret_or_write.b"],
          ["mpie_after_mret_or_write", "mpie_next.a"], ["global_mie", "mpie_next.b", "mie_bit"],
          ["trap_or_mret", "mstatus_changes.a"], ["write_mstatus", "mstatus_changes.b"],
          ["mstatus_changes", "mie_changes.a", "mpie.en"], ["reset", "mie_changes.b", "mie_or_reset.sel"],
          ["mie_next", "mie_or_reset.a"], ["mie_or_reset", "global_mie.d"], ["mie_changes", "global_mie.en"],
          ["mpie_next", "mpie.d"]]
# mie (the enables): bits 3, 7, 11.
parts += [(2, 9, part("enables", "Register", 3)), (3, 9, part("enables_word", "Merge", widths=[3, 1, 3, 1, 3, 1, 20])),
          (2, 10, const("zeros_3", 0, 3)), (2, 11, const("zeros_20", 0, 20))]
wires += [["wdata:3", "enables.d:0"], ["wdata:7", "enables.d:1"], ["wdata:11", "enables.d:2"],
          ["write_mie", "enables.en"], ["enables", "irq_enables"],
          ["zeros_3", "enables_word.a0", "enables_word.a2", "enables_word.a4"], ["enables:0", "enables_word.a1"],
          ["enables:1", "enables_word.a3"], ["enables:2", "enables_word.a5"], ["zeros_20", "enables_word.a6"],
          ["enables_word", "mie"]]
# mstatus as a word: MIE bit 3, MPIE bit 7, MPP bits 12..11 always 3 (machine mode).
parts += [(6, 0, part("mstatus_word", "Merge", widths=[3, 1, 3, 1, 3, 2, 19])), (5, 2, const("mpp", 3, 2)),
          (5, 3, const("zeros_19", 0, 19))]
wires += [["zeros_3", "mstatus_word.a0", "mstatus_word.a2", "mstatus_word.a4"], ["global_mie", "mstatus_word.a1"],
          ["mpie", "mstatus_word.a3"], ["mpp", "mstatus_word.a5"], ["zeros_19", "mstatus_word.a6"],
          ["mstatus_word", "mstatus"]]
# mtvec and mscratch: written by CSR instructions only. mtvec keeps a word address.
parts += [(2, 12, part("mtvec_reg", "Register", 30)), (3, 12, part("mtvec_word", "Merge", widths=[2, 30])),
          (2, 13, const("zeros_2", 0, 2)), (2, 14, part("mscratch_reg", "Register", 32))]
wires += [["wdata:2..32", "mtvec_reg.d"], ["write_mtvec", "mtvec_reg.en"], ["zeros_2", "mtvec_word.a0"],
          ["mtvec_reg", "mtvec_word.a1"], ["mtvec_word", "mtvec"],
          ["wdata", "mscratch_reg.d"], ["write_mscratch", "mscratch_reg.en"], ["mscratch_reg", "mscratch"]]
# mepc, mcause, mtval: the trap's value, or the CSR instruction's.
for i, (n, src, w) in enumerate((("mepc", "trap_pc", 30), ("mcause", "trap_cause", 32), ("mtval", "trap_tval", 32))):
    r = 15 + 2 * i
    s = f"{src}:2..32" if w == 30 else src
    d = "wdata:2..32" if w == 30 else "wdata"
    parts += [(2, r, part(f"{n}_from", "Mux", w)), (3, r, part(f"{n}_changes", "Or")),
              (4, r, part(f"{n}_reg", "Register", w))]
    wires += [[d, f"{n}_from.a"], [s, f"{n}_from.b"], ["trap", f"{n}_from.sel", f"{n}_changes.a"],
              [f"write_{n}", f"{n}_changes.b"], [f"{n}_from", f"{n}_reg.d"], [f"{n}_changes", f"{n}_reg.en"]]
    if w == 30:
        parts.append((5, r, part(f"{n}_word", "Merge", widths=[2, 30])))
        wires += [["zeros_2", f"{n}_word.a0"], [f"{n}_reg", f"{n}_word.a1"], [f"{n}_word", n]]
    else:
        wires.append([f"{n}_reg", n])
REGS_OUT = [("mstatus", 32), ("mie", 32), ("mtvec", 32), ("mscratch", 32), ("mepc", 32), ("mcause", 32),
            ("mtval", 32), ("mie_bit", 1), ("irq_enables", 3)]
parts += [(7, i * 1.5, out(n, w)) for i, (n, w) in enumerate(REGS_OUT)]


def regs_model(script):
    """csr_regs, step by step: the outputs before each step's tick."""
    st = {"mie": 0, "mpie": 0, "en": 0, "mtvec": 0, "mscratch": 0, "mepc": 0, "mcause": 0, "mtval": 0}
    rows_ = []
    for s in script:
        rows_.append({"mstatus": st["mie"] << 3 | st["mpie"] << 7 | 3 << 11, "mie": st["en"], "mtvec": st["mtvec"],
                      "mscratch": st["mscratch"], "mepc": st["mepc"], "mcause": st["mcause"], "mtval": st["mtval"],
                      "mie_bit": st["mie"],
                      "irq_enables": (st["en"] >> 3 & 1) | (st["en"] >> 7 & 1) << 1 | (st["en"] >> 11 & 1) << 2})
        v = s.get("wdata", 0)
        target = s.get("csr") if s.get("write") else None
        if s.get("trap"):
            st["mepc"], st["mcause"], st["mtval"] = s["trap_pc"] & ~3 & M32, s["trap_cause"], s["trap_tval"]
            st["mpie"], st["mie"] = st["mie"], 0
        elif s.get("mret"):
            st["mie"], st["mpie"] = st["mpie"], 1
        elif target == "mstatus":
            st["mie"], st["mpie"] = v >> 3 & 1, v >> 7 & 1
        elif target == "mie":
            st["en"] = v & 0x888
        elif target in ("mtvec", "mepc"):
            st[target] = v & ~3 & M32
        elif target:
            st[target] = v
        if s.get("reset"):
            st["mie"] = 0
    return rows_


_script = [{"write": 1, "csr": "mtvec", "wdata": 0x1237}, {"write": 1, "csr": "mstatus", "wdata": 0xFFFFFFFF},
           {"write": 1, "csr": "mie", "wdata": 0xFFFFFFFF}, {"write": 1, "csr": "mscratch", "wdata": 0xCAFEF00D},
           {"trap": 1, "trap_pc": 0x101, "trap_cause": 0x80000007, "trap_tval": 0},
           {"write": 1, "csr": "mepc", "wdata": 0x77}, {"mret": 1},
           {"trap": 1, "trap_pc": 0x40, "trap_cause": 2, "trap_tval": 0xFFFFFFFF},
           {"write": 1, "csr": "mcause", "wdata": 11}, {"write": 1, "csr": "mtval", "wdata": 5},
           {"mret": 1}, {"mret": 1}, {"reset": 1}, {"write": 1, "csr": "mstatus", "wdata": 0x80}, {}]
_expect = regs_model([{}] + _script)
_steps = []
for i, s in enumerate(_script):
    sets = {"wdata": s.get("wdata", 0), "write": s.get("write", 0), "trap": s.get("trap", 0),
            "mret": s.get("mret", 0), "reset": s.get("reset", 0), "trap_pc": s.get("trap_pc", 0),
            "trap_cause": s.get("trap_cause", 0), "trap_tval": s.get("trap_tval", 0)}
    sets.update({f"is_{n}": int(s.get("csr") == n) for n in ["mstatus", "mie", "mtvec", "mscratch", "mepc",
                                                              "mcause", "mtval"]})
    _steps.append({"set": sets, "ticks": 1, "expect": _expect[i + 1]})
chip("csr_regs", place(parts), wires, [sequence("writes, traps and mret", _steps)])

# ── csr_read: the value of the CSR an instruction names ──────────────────
# A tree of muxes picks it by csr_index's code: 1 + the CSR's place in
# VALUES, 0 for one that reads 0. Level k is steered by bit k of the code;
# where both sides are 0 there is no mux at all.
parts = [(0, i, inp(n, 32)) for i, n in enumerate(["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval",
                                                     "mip"])]
# The 64-bit ones are cut in halves next to them: two rows each.
parts += [(0, 8, inp("cycle", 64)), (0, 10, inp("instret", 64)), (0, 12, inp("mtime", 64)),
          (0, 15, inp("code", CODE_BITS)), (1, 14, const("misa_value", m.MISA_VALUE, 32)),
          (1, 15, const("zero", 0, 32))]
wires = []
leaves = [None] + list(VALUES.values()) + [None] * ((1 << CODE_BITS) - 1 - len(VALUES))
# A mux sits level with the middle of the leaves under it (a leaf's row is
# its code).
level = leaves
for bit in range(CODE_BITS):
    nxt = []
    for i in range(0, len(level), 2):
        a_, b_ = level[i], level[i + 1]
        if a_ is None and b_ is None:
            nxt.append(None)
            continue
        g = f"pick_{bit}_{i // 2}" if bit < CODE_BITS - 1 else "value"
        span = 2 << bit
        first = i // 2 * span
        used = [k for k in range(first, first + span) if leaves[k]]
        _row = (used[0] + used[-1]) / 2 * 0.7
        parts.append((2 + bit, _row, part(g, "Mux", 32)))
        wires += [[a_ or "zero", f"{g}.a"], [b_ or "zero", f"{g}.b"], [f"code:{bit}", f"{g}.sel"]]
        nxt.append(g)
    level = nxt
parts.append((2 + CODE_BITS, _row, out("rdata", 32)))
wires.append(["value", "rdata"])
# Several leaves read the same half of a counter: one wire list per source.
_by_src = {}
for w in wires:
    _by_src.setdefault(w[0], []).extend(w[1:])
wires = [[src] + sinks for src, sinks in _by_src.items()]
r = lib.rng(15)
rows = []
cols = ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval", "mip", "cycle", "instret", "mtime"]
for n in list(VALUES) + ["none"]:
    vals = {c: r.getrandbits(64 if c in ("cycle", "instret", "mtime") else 32) for c in cols}
    code = list(VALUES).index(n) + 1 if n in VALUES else 0
    src = VALUES.get(n)
    if src is None:
        expect = 0
    elif src == "misa_value":
        expect = m.MISA_VALUE
    elif ":" in src:
        base, rng_ = src.split(":")
        lo = int(rng_.split("..")[0])
        expect = vals[base] >> lo & M32
    else:
        expect = vals[src]
    rows.append([vals[c] for c in cols] + [code, expect])
chip("csr_read", place(parts), wires,
     [table("each CSR", cols + ["code"], ["rdata"], rows), unopt()])

# ── csr_file: the CSRs ───────────────────────────────────────────────────
parts = [(0, 0, inp("csr", 12)), (0, 1, inp("wdata", 32)), (0, 2, inp("write")), (0, 3, inp("retire")),
         (0, 4, inp("trap")), (0, 5, inp("mret")), (0, 6, inp("reset")), (0, 7, inp("trap_pc", 32)),
         (0, 8, inp("trap_cause", 32)), (0, 9, inp("trap_tval", 32)), (0, 10, inp("mtime", 64)),
         (0, 11, inp("msip")), (0, 12, inp("mtip")), (0, 13, inp("meip")),
         (1, 0, use("index", "csr_index")), (2, 4, use("regs", "csr_regs")), (2, 9, use("count", "counters")),
         (1, 12, part("mip_word", "Merge", widths=[3, 1, 3, 1, 3, 1, 20])), (1, 13, const("zeros_3", 0, 3)),
         (1, 14, const("zeros_20", 0, 20)),
         (3, 0, use("bus", "csr_read")),
         # The interrupts that are pending and enabled, and MIE.
         (3, 12, part("pending_bits", "Merge", widths=[1, 1, 1])), (4, 12, part("enabled", "And", 3)),
         (4, 13, part("mie_on_all", "Extend", **{"from": 1, "to": 3, "signed": True})),
         (5, 12, part("taken", "And", 3)),
         (6, 0, out("rdata", 32)), (6, 1, out("exists")), (6, 2, out("read_only")), (6, 3, out("mtvec", 32)),
         (6, 4, out("mepc", 32)), (6, 5, out("irq", 3))]
wires = [["csr", "index.csr"], ["wdata", "regs.wdata", "count.wdata"], ["write", "regs.write", "count.write"],
         ["retire", "count.retire"], ["trap", "regs.trap"], ["mret", "regs.mret"], ["reset", "regs.reset"],
         ["trap_pc", "regs.trap_pc"], ["trap_cause", "regs.trap_cause"], ["trap_tval", "regs.trap_tval"],
         ["index.exists", "exists"], ["index.read_only", "read_only"],
         *[[f"index.is_{n}", f"regs.is_{n}"] for n in ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause",
                                                       "mtval"]],
         *[[f"index.is_{n}", f"count.is_{n}"] for n in ["mcycle", "mcycleh", "minstret", "minstreth"]],
         ["index.code", "bus.code"],
         *[[f"regs.{n}", f"bus.{n}"] for n in ["mstatus", "mie", "mtvec", "mscratch", "mepc", "mcause", "mtval"]],
         ["count.cycle_out", "bus.cycle"], ["count.instret_out", "bus.instret"], ["mtime", "bus.mtime"],
         ["zeros_3", "mip_word.a0", "mip_word.a2", "mip_word.a4"], ["msip", "mip_word.a1", "pending_bits.a0"],
         ["mtip", "mip_word.a3", "pending_bits.a1"], ["meip", "mip_word.a5", "pending_bits.a2"],
         ["zeros_20", "mip_word.a6"], ["mip_word", "bus.mip"],
         ["pending_bits", "enabled.a"], ["regs.irq_enables", "enabled.b"], ["regs.mie_bit", "mie_on_all"],
         ["enabled", "taken.a"], ["mie_on_all", "taken.b"], ["taken", "irq"],
         ["bus.rdata", "rdata"], ["regs.mtvec", "mtvec"], ["regs.mepc", "mepc"]]
chip("csr_file", place(parts), wires,
     [sequence("a CSR, then a trap", [
         {"set": {"csr": m.MSCRATCH, "wdata": 0x1234, "write": 1}, "ticks": 1},
         {"set": {"write": 0}, "ticks": 1, "expect": {"rdata": 0x1234, "exists": 1, "read_only": 0}},
         {"set": {"csr": m.MIE, "wdata": 0x80, "write": 1}, "ticks": 1},
         {"set": {"csr": m.MSTATUS, "wdata": 0x8, "write": 1}, "ticks": 1},
         {"set": {"write": 0, "mtip": 1}, "ticks": 1, "expect": {"irq": 2, "rdata": 0x1808}},
         {"set": {"trap": 1, "trap_pc": 0x44, "trap_cause": 0x80000007}, "ticks": 1},
         {"set": {"trap": 0, "csr": m.MCAUSE}, "ticks": 1, "expect": {"irq": 0, "rdata": 0x80000007, "mepc": 0x44}},
         {"set": {"csr": m.MSTATUS}, "ticks": 1, "expect": {"rdata": 0x1880}},
         {"set": {"mret": 1}, "ticks": 1},
         {"set": {"mret": 0}, "ticks": 1, "expect": {"irq": 2, "rdata": 0x1888}},
         {"set": {"csr": m.MHARTID}, "ticks": 1, "expect": {"rdata": 0, "exists": 1, "read_only": 1}},
         {"set": {"csr": 0x7A0}, "ticks": 1, "expect": {"rdata": 0, "exists": 0, "read_only": 0}},
         {"set": {"csr": m.MIP, "msip": 1, "meip": 1}, "ticks": 1, "expect": {"rdata": 0x888}}])])

# ── trap_unit: does this instruction trap, and why ───────────────────────
# Lowest priority first, each later one taking over: a misaligned jump,
# a misaligned load or store, EBREAK, ECALL, an illegal instruction, and
# the interrupts (timer, software, external), which come before anything
# the instruction would do.
EXC = [("fetch_misaligned", m.CAUSE_FETCH_MISALIGNED, "target"), ("load_misaligned", m.CAUSE_LOAD_MISALIGNED, "addr"),
       ("store_misaligned", m.CAUSE_STORE_MISALIGNED, "addr"), ("ebreak", m.CAUSE_BREAKPOINT, "pc"),
       ("ecall", m.CAUSE_ECALL_M, None), ("illegal", m.CAUSE_ILLEGAL, "inst")]
# irq bit 0 software, 1 timer, 2 external (csr_file's order).
IRQ = [("timer", m.INTERRUPT | m.MTI, 1), ("software", m.INTERRUPT | m.MSI, 0), ("external", m.INTERRUPT | m.MEI, 2)]
parts = [(0, i, inp(n)) for i, (n, _, _) in enumerate(EXC)]
parts += [(0, 6, inp("irq", 3)), (0, 7, inp("inst", 32)), (0, 8, inp("pc", 32)), (0, 9, inp("addr", 32)),
          (0, 10, inp("target", 32)), (1, 11, const("zero", 0, 32))]
wires = []
prev_c, prev_v = "zero", "zero"
col = 2
for n, cause, val, sel in [(n, c, v, n) for n, c, v in EXC] + [(f"irq_{n}", c, None, f"irq:{b}") for n, c, b in IRQ]:
    parts += [(col, 12, const(f"cause_{n}", cause, 32)), (col + 0.5, 13, part(f"cause_if_{n}", "Mux", 32)),
              (col + 0.5, 14, part(f"tval_if_{n}", "Mux", 32))]
    wires += [[prev_c, f"cause_if_{n}.a"], [f"cause_{n}", f"cause_if_{n}.b"], [sel, f"cause_if_{n}.sel"],
              [prev_v, f"tval_if_{n}.a"], [val or "zero", f"tval_if_{n}.b"], [sel, f"tval_if_{n}.sel"]]
    prev_c, prev_v = f"cause_if_{n}", f"tval_if_{n}"
    col += 1
or_chain(parts, wires, "any_exception", [n for n, _, _ in EXC], 1, 1, 0.3, 0.8)
parts += [(col, 3, part("any_irq", "ReduceOr", 3)), (col + 1, 2, part("any_trap", "Or")),
          (col + 2, 0, out("trap")), (col + 2, 1, out("exception")), (col + 2, 12, out("cause", 32)),
          (col + 2, 14, out("tval", 32))]
wires += [["irq", "any_irq"], ["any_exception", "any_trap.a", "exception"], ["any_irq", "any_trap.b"],
          ["any_trap", "trap"], [prev_c, "cause"], [prev_v, "tval"]]


def trap_model(f):
    cause = tval = None
    for n, c, v in EXC:
        if f[n]:
            cause, tval = c, (f[v] if v else 0)
    for n, c, b in IRQ:
        if f["irq"] >> b & 1:
            cause, tval = c, 0
    exc = int(any(f[n] for n, _, _ in EXC))
    return [int(cause is not None), exc, cause or 0, tval or 0]


r = lib.rng(16)
rows = []
for k in range(80):
    f = {n: int(r.random() < 0.25) for n, _, _ in EXC}
    f["irq"] = r.randrange(8) if r.random() < 0.4 else 0
    f.update({"inst": r.getrandbits(32), "pc": r.getrandbits(32), "addr": r.getrandbits(32),
              "target": r.getrandbits(32)})
    if k < 7:  # one cause alone
        f = {**{n: 0 for n, _, _ in EXC}, "irq": 0, **{x: f[x] for x in ("inst", "pc", "addr", "target")}}
        if k < 6:
            f[EXC[k][0]] = 1
    rows.append([f[n] for n, _, _ in EXC] + [f["irq"], f["inst"], f["pc"], f["addr"], f["target"]] + trap_model(f))
chip("trap_unit", place(parts), wires,
     [table("causes", [n for n, _, _ in EXC] + ["irq", "inst", "pc", "addr", "target"],
            ["trap", "exception", "cause", "tval"], rows), unopt()])

# ── cpu ──────────────────────────────────────────────────────────────────
# Columns: 1 the PC, 2 decode, 3 control and immediates, 4 registers,
# 5 ALU inputs, 6 the ALU and the M unit, 7 memory access and the CSRs,
# 8 traps, 9-13 write back, 14 outputs.
parts = [
    (0, 0, inp("reset")), (0, 3, inp("inst", 32)), (0, 9, inp("rdata", 32)), (0, 12, inp("ready")),
    (0, 14, inp("mtime", 64)), (0, 15, inp("msip")), (0, 16, inp("mtip")), (0, 17, inp("meip")),
    # Fetch.
    (1, 0, part("pc", "Register", 32)), (1, 1.5, use("pc_logic", "next_pc")),
    (2, 0, const("reset_address", 0, 32)),
    (12, 0, part("pick_mret", "Mux", 32)), (13, 0, part("pick_trap", "Mux", 32)), (13, 1, part("pick_reset", "Mux", 32)),
    # Decode.
    (2, 3, use("decode", "decoder")), (2, 7.5, use("system", "system_decode")), (3, 3, use("ctl", "control")),
    (3, 7, use("immediate", "imm_gen")), (3, 10, use("check", "legality")),
    (4, 5, use("registers", "regfile")),
    # Execute.
    (6, 8, use("mul_div", "muldiv")),
    (5, 4, part("pick_a", "Mux", 32)), (5, 6, part("pick_b", "Mux", 32)), (6, 5, use("alu", "alu")),
    (7, 3, use("branch", "branch_unit")),
    # Memory.
    (7, 7, use("store", "store_unit")), (7, 9, use("load", "load_unit")), (7, 11, use("align", "align_check")),
    (8, 11, part("load_misaligned", "And")), (8, 12, part("store_misaligned", "And")),
    # The CSRs.
    (6, 13, part("zimm", "Extend", **{"from": 5, "to": 32, "signed": False})),
    (7, 13, part("pick_src", "Mux", 32)), (8, 13, use("csr_op", "csr_alu")), (9, 14, use("csrs", "csr_file")),
    (9, 18, part("not_exists", "Not")), (10, 18, part("write_read_only", "And")), (11, 18, part("bad_csr_any", "Or")),
    (12, 18, part("bad_csr", "And")), (12, 17, part("not_legal", "Not")), (13, 17, part("illegal", "Or")),
    # Traps.
    (10, 10, use("traps", "trap_unit")),
    # Write back.
    (9, 6, part("wb_mem", "Mux", 32)), (10, 6, part("wb_pc4", "Mux", 32)), (11, 6, part("wb_imm", "Mux", 32)),
    (12, 6, part("wb_muldiv", "Mux", 32)), (13, 6, part("wb_csr", "Mux", 32)),
    (11, 4, part("writes_rd", "Or")),
    # Run, stall, trap.
    (1, 12, part("not_busy", "Not")), (2, 12, part("go", "And")), (2, 13, part("not_reset", "Not")),
    (3, 12, part("run", "And")), (4, 12, part("pc_enable", "Or")),
    (11, 12, part("not_trap", "Not")), (12, 12, part("commit", "And")), (12, 13, part("trap_now", "And")),
    (13, 12, part("reg_write_now", "And")), (13, 13, part("mem_write_now", "And")),
    (13, 14, part("csr_write", "And")), (14, 14, part("csr_write_now", "And")), (13, 15, part("mret_now", "And")),
    (8, 15, part("no_exception", "Not")), (9, 16, part("mem_read_now", "And")),
    (14, 16, part("load_now", "And")),
    (15, 0, out("pc_out", 32)), (15, 5, out("addr", 32)), (15, 7, out("wdata", 32)), (15, 8, out("wmask", 32)),
    (15, 12, out("mem_read")), (15, 13, out("mem_write")), (15, 14, out("trap")), (15, 15, out("retire")),
    (15, 16, out("load_done")),
]
wires = [
    # Fetch: the PC, and what it will be next: the trap vector, mepc, or the
    # next instruction; 0 at reset.
    ["pc", "pc_out", "pc_logic.pc", "pick_a.b", "csrs.trap_pc", "traps.pc"],
    ["pc_logic.next", "pick_mret.a", "traps.target"], ["csrs.mepc", "pick_mret.b"], ["system.is_mret", "pick_mret.sel"],
    ["pick_mret", "pick_trap.a"], ["csrs.mtvec", "pick_trap.b"], ["traps.trap", "pick_trap.sel", "not_trap"],
    ["pick_trap", "pick_reset.a"], ["reset_address", "pick_reset.b"], ["reset", "pick_reset.sel"],
    ["pick_reset", "pc.d"], ["pc_enable", "pc.en"],
    ["pc_logic.next:1", "traps.fetch_misaligned"],
    # Decode.
    ["inst", "decode.inst", "immediate.inst", "system.inst", "traps.inst"],
    *[[f"decode.is_{c}", f"ctl.is_{c}", f"check.is_{c}"] for c in CLASSES],
    ["decode.funct3", "ctl.funct3", "branch.funct3", "store.funct3", "load.funct3", "check.funct3",
     "align.funct3"],
    ["inst:25..32", "check.funct7"], ["system.legal", "check.system_legal"],
    ["decode.alt", "ctl.alt", "alu.arithmetic"],
    ["ctl.imm_s", "immediate.is_s"], ["ctl.imm_b", "immediate.is_b"], ["ctl.imm_u", "immediate.is_u"],
    ["ctl.imm_j", "immediate.is_j"],
    ["decode.rs1", "registers.rs1"], ["decode.rs2", "registers.rs2"], ["decode.rd", "registers.rd"],
    # Execute.
    ["registers.rdata1", "pick_a.a", "pc_logic.rs1", "pick_src.a"], ["ctl.alu_a_pc", "pick_a.sel"],
    ["registers.rdata2", "pick_b.a", "store.data"], ["immediate.imm", "pick_b.b", "pc_logic.imm", "wb_imm.b"],
    ["ctl.alu_b_imm", "pick_b.sel"], ["pick_a", "alu.a"], ["pick_b", "alu.b"],
    ["ctl.alu_op", "alu.op"], ["ctl.alu_sub", "alu.sub"],
    ["alu.eq", "branch.eq"], ["alu.lt", "branch.lt"], ["alu.ltu", "branch.ltu"],
    ["ctl.branch", "branch.branch"], ["branch.taken", "pc_logic.taken"],
    ["ctl.jump", "pc_logic.jump"], ["ctl.jump_reg", "pc_logic.jump_reg"],
    # Memory, and its alignment.
    ["alu.result", "addr", "wb_mem.a", "traps.addr"], ["alu.result:0..2", "store.offset", "load.offset", "align.addr"],
    ["store.wdata", "wdata"], ["store.wmask", "wmask"], ["rdata", "load.word"],
    ["decode.is_load", "load_misaligned.a"], ["decode.is_store", "store_misaligned.a"],
    ["align.misaligned", "load_misaligned.b", "store_misaligned.b"],
    ["load_misaligned", "traps.load_misaligned"], ["store_misaligned", "traps.store_misaligned"],
    # The CSRs: the source is rs1 or the 5-bit immediate in its place.
    ["inst:15..20", "zimm"], ["zimm", "pick_src.b"], ["system.csr_imm", "pick_src.sel"],
    ["csrs.rdata", "csr_op.old", "wb_csr.b"], ["pick_src", "csr_op.src"], ["inst:12..14", "csr_op.op"],
    ["csr_op.new", "csrs.wdata"], ["inst:20..32", "csrs.csr"],
    ["mtime", "csrs.mtime"], ["msip", "csrs.msip"], ["mtip", "csrs.mtip"], ["meip", "csrs.meip"],
    ["csrs.irq", "traps.irq"],
    # Illegal: not an instruction, or a CSR that does not exist, or a write to a read-only one.
    ["csrs.exists", "not_exists"], ["system.csr_writes", "write_read_only.a", "csr_write.b"],
    ["csrs.read_only", "write_read_only.b"],
    ["not_exists", "bad_csr_any.a"], ["write_read_only", "bad_csr_any.b"], ["bad_csr_any", "bad_csr.a"],
    ["system.is_csr", "bad_csr.b", "csr_write.a", "wb_csr.sel", "writes_rd.b"],
    ["check.legal", "not_legal"], ["not_legal", "illegal.a"], ["bad_csr", "illegal.b"], ["illegal", "traps.illegal"],
    ["system.is_ecall", "traps.ecall"], ["system.is_ebreak", "traps.ebreak"],
    # Write back.
    ["load.value", "wb_mem.b"], ["ctl.wb_mem", "wb_mem.sel"], ["wb_mem", "wb_pc4.a"],
    ["pc_logic.pc_plus_4", "wb_pc4.b"], ["ctl.wb_pc4", "wb_pc4.sel"], ["wb_pc4", "wb_imm.a"],
    ["ctl.wb_imm", "wb_imm.sel"], ["wb_imm", "wb_muldiv.a"], ["mul_div.result", "wb_muldiv.b"],
    ["decode.is_muldiv", "wb_muldiv.sel", "mul_div.start"], ["wb_muldiv", "wb_csr.a"], ["wb_csr", "registers.wdata"],
    ["ctl.reg_write", "writes_rd.a"],
    # The M extension holds the CPU (`busy`) until its result is ready.
    ["registers.rdata1", "mul_div.a"], ["registers.rdata2", "mul_div.b"], ["decode.funct3", "mul_div.funct3"],
    ["reset", "mul_div.reset", "not_reset", "pc_enable.b", "csrs.reset"],
    ["mul_div.busy", "not_busy"], ["not_busy", "go.a"], ["ready", "go.b"],
    # A tick counts when the CPU is not waiting and not in reset. Then it
    # either ends the instruction (commit) or traps instead.
    ["go", "run.a"], ["not_reset", "run.b"], ["run", "pc_enable.a", "commit.a", "trap_now.a"],
    ["not_trap", "commit.b"], ["traps.trap", "trap_now.b"],
    ["commit", "reg_write_now.b", "mem_write_now.b", "csr_write_now.b", "mret_now.b", "retire", "csrs.retire",
     "load_now.b"],
    ["writes_rd", "reg_write_now.a"], ["reg_write_now", "registers.write"],
    ["ctl.mem_write", "mem_write_now.a"], ["mem_write_now", "store.write", "mem_write"],
    ["csr_write", "csr_write_now.a"], ["csr_write_now", "csrs.write"],
    ["system.is_mret", "mret_now.a"], ["mret_now", "csrs.mret"],
    ["trap_now", "csrs.trap", "trap"], ["traps.cause", "csrs.trap_cause"], ["traps.tval", "csrs.trap_tval"],
    # A load that traps does not read (so the program ROM does not wait for it).
    ["traps.exception", "no_exception"], ["ctl.mem_read", "mem_read_now.a", "load_now.a"],
    ["no_exception", "mem_read_now.b"], ["mem_read_now", "mem_read"],
    # A load that ends (on its last tick, without a trap): a device whose
    # read takes something (the UART's RBR) takes it then, once.
    ["load_now", "load_done"],
]
MTVEC = 0x100
PROGRAM = [
    # (instruction, what the outputs show while it is on the pins, before its tick)
    (enc_i(MTVEC, 0, 0, 1), {"pc_out": 0}),                              # addi x1, x0, 0x100
    (enc_csr(1, m.MTVEC, 1, 0), {"pc_out": 4}),                          # csrw mtvec, x1
    (enc_csr(2, m.MTVEC, 0, 2), {"pc_out": 8, "trap": 0}),               # csrr x2, mtvec
    (m.ECALL, {"pc_out": 12, "trap": 1, "retire": 0}),                   # ecall: traps to 0x100
    (enc_csr(2, m.MCAUSE, 0, 3), {"pc_out": MTVEC, "trap": 0}),          # csrr x3, mcause
    (enc_csr(2, m.MEPC, 0, 4), {"pc_out": MTVEC + 4}),                   # csrr x4, mepc
    (enc_i(4, 4, 0, 4), {"pc_out": MTVEC + 8}),                          # addi x4, x4, 4
    (enc_csr(1, m.MEPC, 4, 0), {"pc_out": MTVEC + 12}),                  # csrw mepc, x4
    (m.MRET, {"pc_out": MTVEC + 16, "retire": 1}),                       # mret: to 16
    (enc_s(0, 3, 0, 2), {"pc_out": 16, "wdata": 11, "mem_write": 1}),    # sw x3, 0(x0): mcause 11
    (enc_s(4, 2, 0, 2), {"pc_out": 20, "wdata": MTVEC}),                 # sw x2, 4(x0): mtvec
    (0xFFFFFFFF, {"pc_out": 24, "trap": 1, "mem_write": 0}),             # illegal
    (enc_csr(2, m.MTVAL, 0, 5), {"pc_out": MTVEC, "trap": 0}),           # csrr x5, mtval
    (enc_s(8, 5, 0, 2), {"pc_out": MTVEC + 4, "wdata": M32}),            # sw x5, 8(x0)
    (enc_csr(5, m.MHARTID, 0, 0), {"trap": 1}),                          # csrwi mhartid, 0: read-only
    (enc_s(1, 2, 0, 2), {"pc_out": MTVEC, "trap": 1, "mem_write": 0}),   # sw x2, 1(x0): misaligned
    (enc_csr(2, m.MTVAL, 0, 6), {"pc_out": MTVEC, "trap": 0}),           # csrr x6, mtval
    (enc_s(12, 6, 0, 2), {"wdata": 1, "mem_write": 1}),                  # sw x6, 12(x0): the address
]
steps = [{"set": {"reset": 1, "ready": 1, "inst": NOP, "rdata": 0}, "ticks": 2, "expect": {"pc_out": 0}}]
for i, (inst, expect) in enumerate(PROGRAM):
    step = {"set": {"inst": inst}, "ticks": 1, "expect": expect}
    if i == 0:
        step["set"]["reset"] = 0
    steps.append(step)
# A timer interrupt: pending and enabled, the next instruction does not run.
irq = [{"set": {"reset": 1, "ready": 1, "inst": NOP}, "ticks": 2},
       {"set": {"reset": 0, "inst": enc_i(0x200, 0, 0, 1)}, "ticks": 1},                  # addi x1, x0, 0x200
       {"set": {"inst": enc_csr(1, m.MTVEC, 1, 0)}, "ticks": 1},                           # csrw mtvec, x1
       {"set": {"inst": enc_i(0x80, 0, 0, 1)}, "ticks": 1},                                # addi x1, x0, 0x80
       {"set": {"inst": enc_csr(1, m.MIE, 1, 0)}, "ticks": 1},                             # csrw mie, x1
       {"set": {"inst": enc_csr(6, m.MSTATUS, 8, 0)}, "ticks": 1},                         # csrsi mstatus, 8
       {"set": {"inst": enc_i(1, 0, 0, 2), "mtip": 1}, "ticks": 1, "expect": {"pc_out": 20, "trap": 1}},
       # The trap cleared MIE: still pending, no longer taken.
       {"set": {"inst": enc_csr(2, m.MCAUSE, 0, 3)}, "ticks": 1, "expect": {"pc_out": 0x200, "trap": 0}},
       {"set": {"mtip": 0}, "ticks": 1, "expect": {"pc_out": 0x204, "trap": 0}}]
chip("cpu", place(parts), wires, [sequence("traps", steps), sequence("a timer interrupt", irq)])

if __name__ == "__main__":
    lib.emit()
