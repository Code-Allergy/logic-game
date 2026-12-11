#!/usr/bin/env python3
"""The CPU of the `riscv` workspace: RV32IM, one instruction per tick
(a multiply or divide holds the CPU for 34).

    python3 riscv/gen/cpu.py > riscv/build/cpu.json

Chips, smallest first; `cpu` at the end puts them in the order an
instruction flows through them. riscv/README.md explains each one.
Tests are generated from the reference model (riscv/model/rv32.py).
"""

import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
sys.path.insert(0, __file__.rsplit("/", 2)[0] + "/model")
import lib  # noqa: E402
import muldiv  # noqa: E402
import rv32  # noqa: E402
from lib import chip, const, formula, inp, out, part, place, sequence, table, unopt, use  # noqa: E402

M32 = 0xFFFFFFFF

# The instruction classes: name -> the 7-bit opcode (bits 6..0).
OPCODES = {"lui": 0x37, "auipc": 0x17, "jal": 0x6F, "jalr": 0x67, "branch": 0x63,
           "load": 0x03, "store": 0x23, "op_imm": 0x13, "op": 0x33, "fence": 0x0F}
CLASSES = list(OPCODES)


# ── Encoders, for tests ──────────────────────────────────────────────────
def enc_r(f7, rs2, rs1, f3, rd, opcode=0x33):
    return f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | opcode


def enc_i(imm, rs1, f3, rd, opcode=0x13):
    return (imm & 0xFFF) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | opcode


def enc_s(imm, rs2, rs1, f3, opcode=0x23):
    return (imm >> 5 & 0x7F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | (imm & 31) << 7 | opcode


def enc_b(imm, rs2, rs1, f3):
    return ((imm >> 12 & 1) << 31 | (imm >> 5 & 0x3F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12
            | (imm >> 1 & 15) << 8 | (imm >> 11 & 1) << 7 | 0x63)


def enc_u(imm, rd, opcode=0x37):
    return (imm & 0xFFFFF) << 12 | rd << 7 | opcode


def enc_j(imm, rd):
    return ((imm >> 20 & 1) << 31 | (imm >> 1 & 0x3FF) << 21 | (imm >> 11 & 1) << 20
            | (imm >> 12 & 0xFF) << 12 | rd << 7 | 0x6F)


EBREAK = 0x00100073
NOP = enc_i(0, 0, 0, 0)

# ── decoder: the fields of an instruction, and what class it is ──────────
parts = [(0, 3, inp("inst", 32))]
wires = [["inst:7..12", "rd"], ["inst:12..15", "funct3"], ["inst:15..20", "rs1"],
         ["inst:20..25", "rs2"], ["inst:30", "alt"]]
for i, f in enumerate(["rd", "funct3", "rs1", "rs2", "alt"]):
    parts.append((3, i, out(f, {"funct3": 3, "alt": 1}.get(f, 5))))
for i, (name, code) in enumerate(OPCODES.items()):
    row = 5 + i
    parts += [(1, row, const(f"opcode_{name}", code, 7)), (2, row, part(f"match_{name}", "Eq", 7)),
              (3, row, out(f"is_{name}"))]
    wires += [["inst:0..7", f"match_{name}.a"], [f"opcode_{name}", f"match_{name}.b"],
              [f"match_{name}", f"is_{name}"]]
# The M extension is the op class with funct7 = 1.
parts += [(1, 15, const("funct7_muldiv", 1, 7)), (2, 15, part("match_muldiv", "Eq", 7)),
          (3, 15, part("muldiv_class", "And")), (4, 15, out("is_muldiv"))]
wires += [["inst:25..32", "match_muldiv.a"], ["funct7_muldiv", "match_muldiv.b"],
          ["match_muldiv", "muldiv_class.a"], ["match_op", "muldiv_class.b"], ["muldiv_class", "is_muldiv"]]
r = lib.rng(1)
rows = []
samples = [enc_r(1, 3, 2, 0, 1), enc_r(1, 3, 2, 7, 1), enc_r(1, 3, 2, 4, 1, 0x13), enc_r(0x21, 3, 2, 0, 1),
           enc_r(3, 3, 2, 0, 1), enc_u(0x12345, 5), enc_u(0xFFFFF, 31, 0x17), enc_j(-4, 1), enc_i(-1, 2, 0, 1, 0x67),
           enc_b(-8, 3, 4, 5), enc_i(4, 2, 2, 7, 0x03), enc_s(-4, 9, 8, 1), enc_i(0x400 | 3, 6, 5, 7),
           enc_r(0x20, 3, 2, 0, 1), 0x0FF0000F, EBREAK, 0x00000073, 0, M32]
for inst in samples + [r.getrandbits(32) for _ in range(40)] + \
        [r.getrandbits(25) << 7 | c for c in OPCODES.values() for _ in range(3)]:
    rows.append([inst, inst >> 7 & 31, inst >> 12 & 7, inst >> 15 & 31, inst >> 20 & 31,
                 inst >> 30 & 1] + [int(inst & 0x7F == c) for c in OPCODES.values()] +
                [int(inst & 0x7F == 0x33 and inst >> 25 == 1)])
chip("decoder", place(parts), wires,
     [table("fields and classes", ["inst"],
            ["rd", "funct3", "rs1", "rs2", "alt"] + [f"is_{c}" for c in CLASSES] + ["is_muldiv"],
            rows), unopt()])

# ── The five immediate layouts: wiring only ──────────────────────────────
# Each `pieces` entry is (bits of the instruction, or None for a 0 bit).
IMM = {
    "i": (12, [(20, 32)]),
    "s": (12, [(7, 12), (25, 32)]),
    "b": (13, [None, (8, 12), (25, 31), (7, 8), (31, 32)]),
    "u": (32, [None] * 12 + [(12, 32)]),
    "j": (21, [None, (21, 31), (20, 21), (12, 20), (31, 32)]),
}
for kind, (width, pieces) in IMM.items():
    parts = [(0, 0, inp("inst", 32)), (3, 0, out("imm", 32))]
    wires, pos = [], 0
    target = "imm" if width == 32 else "sign_extend.a"
    if width < 32:
        parts.append((2, 0, part("sign_extend", "Extend", **{"from": width, "to": 32, "signed": True})))
        wires.append(["sign_extend", "imm"])
    zeros = [p for p in pieces if p is None]
    if zeros:
        parts.append((1, 1, const("zero", 0, 1)))
    for piece in pieces:
        if piece is None:
            wires.append(["zero", f"{target}:{pos}"])
            pos += 1
        else:
            lo, hi = piece
            wires.append([f"inst:{lo}..{hi}", f"{target}:{pos}..{pos + hi - lo}"])
            pos += hi - lo
    r = lib.rng(2)
    rows = [[v, rv32.imm(v, kind.upper())] for v in [0, M32, 0x80000000, 0x7FFFFFFF] +
            [r.getrandbits(32) for _ in range(40)]]
    chip(f"imm_{kind}", place(parts), wires, [table("layout", ["inst"], ["imm"], rows), unopt()])

# ── imm_gen: all five, and the one this instruction uses ─────────────────
parts = [(0, 2, inp("inst", 32)), (0, 4, inp("is_s")), (0, 5, inp("is_b")), (0, 6, inp("is_u")),
         (0, 7, inp("is_j"))]
wires = []
prev = "layout_i"
for i, kind in enumerate("isbuj"):
    parts.append((1, i, use(f"layout_{kind}", f"imm_{kind}")))
    wires.append(["inst", f"layout_{kind}.inst"])
    if kind != "i":
        parts.append((1 + i, i, part(f"pick_{kind}", "Mux", 32)))
        wires += [[f"is_{kind}", f"pick_{kind}.sel"], [prev, f"pick_{kind}.a"],
                  [f"layout_{kind}", f"pick_{kind}.b"]]
        prev = f"pick_{kind}"
parts.append((6, 4, out("imm", 32)))
wires.append([prev, "imm"])
r = lib.rng(3)
rows = []
for n in range(60):
    inst = r.getrandbits(32)
    k = "ISBUJ"[n % 5]
    rows.append([inst] + [int(k == c) for c in "SBUJ"] + [rv32.imm(inst, k)])
chip("imm_gen", place(parts), wires,
     [table("each layout", ["inst", "is_s", "is_b", "is_u", "is_j"], ["imm"], rows), unopt()])

# ── control: instruction class -> what the datapath does ─────────────────
CTL_OUT = ["reg_write", "alu_a_pc", "alu_b_imm", "alu_sub", "wb_mem", "wb_pc4", "wb_imm",
           "mem_read", "mem_write", "jump", "jump_reg", "branch", "imm_s", "imm_b", "imm_u",
           "imm_j", "halt"]
parts = [(0, i, inp(f"is_{c}")) for i, c in enumerate(CLASSES)]
parts += [(0, 10, inp("funct3", 3)), (0, 11, inp("alt"))]
parts += [(5, i, out(n)) for i, n in enumerate(CTL_OUT)] + [(5, 17, out("alu_op", 3))]
wires = [["is_auipc", "alu_a_pc"], ["is_load", "wb_mem", "mem_read"], ["is_lui", "wb_imm"],
         ["is_store", "mem_write", "imm_s"], ["is_jalr", "jump_reg"], ["is_branch", "branch", "imm_b"],
         ["is_jal", "imm_j"]]


def any_of(name, sources, col, row):
    """A chain of 2-input ORs over `sources`; returns the last gate."""
    acc = sources[0]
    for i, s in enumerate(sources[1:]):
        g = name if i == len(sources) - 2 else f"{name}_{i}"
        parts.append((col + i * 0.5, row + i * 0.4, part(g, "Or")))
        wires.extend([[acc, f"{g}.a"], [s, f"{g}.b"]])
        acc = g
    return acc


any_of("any_jump", ["is_jal", "is_jalr"], 1, 3)
any_of("any_upper", ["is_lui", "is_auipc"], 1, 0.5)
any_of("arithmetic", ["is_op_imm", "is_op"], 1, 8)
any_of("writes_reg", ["any_upper", "any_jump", "is_load", "arithmetic"], 2, 1)
any_of("known", ["writes_reg", "is_branch", "is_store", "is_fence"], 3, 5)
parts += [(4, 16, part("unknown", "Not")), (2, 9, part("b_is_rs2", "Or")),
          (3, 9, part("b_is_imm", "Not")), (2, 11, part("subtract", "And")),
          (2, 13, part("op_if_arithmetic", "Switch", 3))]
wires += [["any_jump", "jump", "wb_pc4"], ["any_upper", "imm_u"], ["writes_reg", "reg_write"],
          ["known", "unknown"], ["unknown", "halt"],
          ["is_op", "b_is_rs2.a", "subtract.a"], ["is_branch", "b_is_rs2.b"],
          ["b_is_rs2", "b_is_imm"], ["b_is_imm", "alu_b_imm"],
          ["alt", "subtract.b"], ["subtract", "alu_sub"],
          ["arithmetic", "op_if_arithmetic.en"], ["funct3", "op_if_arithmetic.d"],
          ["op_if_arithmetic", "alu_op"]]


def control_model(cls, funct3, alt):
    is_ = {c: int(c == cls) for c in CLASSES}
    jump = is_["jal"] | is_["jalr"]
    upper = is_["lui"] | is_["auipc"]
    arith = is_["op"] | is_["op_imm"]
    writes = jump | upper | arith | is_["load"]
    o = {"reg_write": writes, "alu_a_pc": is_["auipc"], "alu_b_imm": 1 - (is_["op"] | is_["branch"]),
         "alu_sub": is_["op"] & alt, "wb_mem": is_["load"], "wb_pc4": jump, "wb_imm": is_["lui"],
         "mem_read": is_["load"], "mem_write": is_["store"], "jump": jump, "jump_reg": is_["jalr"],
         "branch": is_["branch"], "imm_s": is_["store"], "imm_b": is_["branch"], "imm_u": upper,
         "imm_j": is_["jal"], "halt": int(cls is None)}
    return [is_[c] for c in CLASSES] + [funct3, alt], [o[n] for n in CTL_OUT] + [funct3 * arith]


rows = []
for cls in CLASSES + [None]:
    for funct3, alt in ((0, 0), (5, 1), (7, 0), (2, 1)):
        i, o = control_model(cls, funct3, alt)
        rows.append(i + o)
chip("control", place(parts), wires,
     [table("every class", [f"is_{c}" for c in CLASSES] + ["funct3", "alt"], CTL_OUT + ["alu_op"], rows),
      unopt()])

# ── regfile: x0..x31 ─────────────────────────────────────────────────────
chip("regfile", place([
    (0, 0, inp("rs1", 5)), (0, 1, inp("rs2", 5)), (0, 2, inp("rd", 5)), (0, 3, inp("write")),
    (0, 4, inp("wdata", 32)),
    (1, 2, part("rd_is_not_x0", "ReduceOr", 5)), (2, 3, part("write_enable", "And")),
    (3, 1, part("x", "Ram2", 32, addr_bits=5, reads=2)),
    (4, 0, out("rdata1", 32)), (4, 1, out("rdata2", 32))]),
    [["rs1", "x.raddr0"], ["rs2", "x.raddr1"], ["rd", "x.waddr", "rd_is_not_x0"],
     ["rd_is_not_x0", "write_enable.a"], ["write", "write_enable.b"], ["write_enable", "x.we"],
     ["wdata", "x.wdata"], ["x.rdata0", "rdata1"], ["x.rdata1", "rdata2"]],
    [sequence("write, read back, x0 stays 0", [
        {"set": {"rd": 5, "write": 1, "wdata": 0xDEADBEEF}, "ticks": 2},
        {"set": {"rd": 31, "wdata": 0x12345678, "rs1": 5}, "ticks": 2, "expect": {"rdata1": 0xDEADBEEF}},
        {"set": {"rd": 0, "wdata": M32, "rs2": 31}, "ticks": 2,
         "expect": {"rdata1": 0xDEADBEEF, "rdata2": 0x12345678}},
        {"set": {"write": 0, "rd": 5, "wdata": 7, "rs1": 0}, "ticks": 2, "expect": {"rdata1": 0}},
        {"set": {"rs1": 5}, "ticks": 1, "expect": {"rdata1": 0xDEADBEEF}}])])

# ── adder: a + b, or a - b as a + not b + 1 ──────────────────────────────
chip("adder", place([
    (0, 0, inp("a", 32)), (0, 1, inp("b", 32)), (0, 2, inp("sub")),
    (1, 2, part("sub_on_every_bit", "Extend", **{"from": 1, "to": 32, "signed": True})),
    (2, 1, part("invert_b_if_sub", "Xor", 32)), (3, 0, part("add", "Add", 32)),
    (4, 0, out("sum", 32)), (4, 1, out("carry"))]),
    [["a", "add.a"], ["b", "invert_b_if_sub.a"], ["sub", "sub_on_every_bit", "add.cin"],
     ["sub_on_every_bit", "invert_b_if_sub.b"], ["invert_b_if_sub", "add.b"], ["add.sum", "sum"],
     ["add.cout", "carry"]],
    # `carry` is the carry out of the addition; for a - b it is 1 when there is no borrow (a >= b).
    [formula("add and subtract", {"sum": "sub ? a - b : a + b", "carry": "sub ? a >= b : (a + b) >> 32"},
             samples=300), unopt()])

# ── muldiv: the M extension, below ───────────────────────────────────────
muldiv.build()

# ── Barrel shifters: stage k shifts by 2^k when bit k of the amount is 1 ──
for name, left in (("shift_left", True), ("shift_right", False)):
    parts = [(0, 0, inp("a", 32)), (0, 2, inp("amount", 5)), (6, 0, out("y", 32))]
    wires = []
    if not left:
        parts += [(0, 3, inp("arithmetic")), (1, 3, part("sign_fill", "And")),
                  (2, 3, part("fill", "Extend", **{"from": 1, "to": 16, "signed": True}))]
        wires += [["a:31", "sign_fill.a"], ["arithmetic", "sign_fill.b"], ["sign_fill", "fill"]]
    prev = "a"
    for k in range(5):
        n = 1 << k
        mux = f"by_{n}"
        parts.append((1 + k, 0, part(mux, "Mux", 32)))
        wires += [[f"amount:{k}", f"{mux}.sel"], [prev, f"{mux}.a"]]
        if left:
            parts.append((1 + k, 1, const(f"zeros_{n}", 0, n)))
            wires += [[f"zeros_{n}", f"{mux}.b:0..{n}"], [f"{prev}:0..{32 - n}", f"{mux}.b:{n}..32"]]
        else:
            wires += [[f"{prev}:{n}..32", f"{mux}.b:0..{32 - n}"], [f"fill:0..{n}", f"{mux}.b:{32 - n}..32"]]
        prev = mux
    wires.append([prev, "y"])
    r = lib.rng(4)
    if left:
        rows = [[a, s, rv32.alu(1, a, s)] for a in lib.words(r, 8) for s in (0, 1, 7, 16, 31, r.randrange(32))]
        tests = [table("shifts", ["a", "amount"], ["y"], rows)]
    else:
        rows = [[a, s, ar, rv32.alu(5, a, s, 0, ar)] for a in lib.words(r, 8)
                for s in (0, 1, 7, 16, 31, r.randrange(32)) for ar in (0, 1)]
        tests = [table("shifts", ["a", "amount", "arithmetic"], ["y"], rows)]
    chip(name, place(parts), wires, tests + [unopt()])

# ── comparator ───────────────────────────────────────────────────────────
# Signed order is unsigned order with the sign bits flipped.
chip("comparator", place([
    (0, 0, inp("a", 32)), (0, 2, inp("b", 32)), (1, 3, const("sign_bit", 0x80000000, 32)),
    (2, 1, part("flip_sign_a", "Xor", 32)), (2, 2, part("flip_sign_b", "Xor", 32)),
    (3, 0, part("equal", "Eq", 32)), (3, 1, part("less_signed", "LtU", 32)),
    (3, 2, part("less_unsigned", "LtU", 32)),
    (4, 0, out("eq")), (4, 1, out("lt")), (4, 2, out("ltu"))]),
    [["a", "equal.a", "less_unsigned.a", "flip_sign_a.a"], ["b", "equal.b", "less_unsigned.b", "flip_sign_b.a"],
     ["sign_bit", "flip_sign_a.b", "flip_sign_b.b"], ["flip_sign_a", "less_signed.a"],
     ["flip_sign_b", "less_signed.b"], ["equal", "eq"], ["less_signed", "lt"], ["less_unsigned", "ltu"]],
    [table("orders", ["a", "b"], ["eq", "lt", "ltu"],
           [[a, b, int(a == b), rv32.alu(2, a, b), rv32.alu(3, a, b)]
            for a in lib.words(lib.rng(5), 2) for b in lib.words(lib.rng(6), 2)]), unopt()])

# ── alu ──────────────────────────────────────────────────────────────────
# op is funct3: 0 add/sub, 1 shift left, 2 less (signed), 3 less
# (unsigned), 4 xor, 5 shift right, 6 or, 7 and.
RESULTS = ["add_sub.sum", "shl.y", "less_signed", "less_unsigned", "xor", "shr.y", "or", "and"]
parts = [(0, 0, inp("a", 32)), (0, 2, inp("b", 32)), (0, 4, inp("op", 3)), (0, 5, inp("sub")),
         (0, 6, inp("arithmetic")),
         (1, 0, use("add_sub", "adder")), (1, 1, use("shl", "shift_left")), (1, 2, use("compare", "comparator")),
         (2, 2, part("less_signed", "Extend", **{"from": 1, "to": 32, "signed": False})),
         (2, 3, part("less_unsigned", "Extend", **{"from": 1, "to": 32, "signed": False})),
         (1, 4, part("xor", "Xor", 32)), (1, 5, use("shr", "shift_right")), (1, 6, part("or", "Or", 32)),
         (1, 7, part("and", "And", 32)),
         (6, 0, out("result", 32)), (6, 2, out("eq")), (6, 3, out("lt")), (6, 4, out("ltu"))]
wires = [["a", "add_sub.a", "shl.a", "compare.a", "xor.a", "shr.a", "or.a", "and.a"],
         ["b", "add_sub.b", "compare.b", "xor.b", "or.b", "and.b"],
         ["b:0..5", "shl.amount", "shr.amount"], ["sub", "add_sub.sub"], ["arithmetic", "shr.arithmetic"],
         ["compare.lt", "less_signed", "lt"], ["compare.ltu", "less_unsigned", "ltu"], ["compare.eq", "eq"]]
# The result mux: a tree of 2-way muxes, one level per bit of op.
level = RESULTS
for bit in range(3):
    nxt = []
    for i in range(0, len(level), 2):
        span = 2 << bit
        lo = i // 2 * span
        name = f"pick_{lo}_to_{lo + span - 1}" if bit < 2 else "pick_result"
        parts.append((3 + bit, i * (1 << bit) + (1 << bit) - 0.5 if bit else i, part(name, "Mux", 32)))
        wires += [[f"op:{bit}", f"{name}.sel"], [level[i], f"{name}.a"], [level[i + 1], f"{name}.b"]]
        nxt.append(name)
    level = nxt
wires.append(["pick_result", "result"])
r = lib.rng(7)
rows = []
for op in range(8):
    for _ in range(12):
        a, b = r.choice(lib.words(r, 4)), r.choice(lib.words(r, 4))
        if op in (1, 5) and r.random() < 0.7:
            b = r.randrange(32)
        sub, ar = r.randrange(2), r.randrange(2)
        rows.append([a, b, op, sub, ar, rv32.alu(op, a, b, sub, ar), int(a == b),
                     rv32.alu(2, a, b), rv32.alu(3, a, b)])
chip("alu", place(parts), wires,
     [table("every operation", ["a", "b", "op", "sub", "arithmetic"], ["result", "eq", "lt", "ltu"], rows),
      unopt()])

# ── branch_unit ──────────────────────────────────────────────────────────
# funct3: 0 beq, 1 bne, 4 blt, 5 bge, 6 bltu, 7 bgeu. Bits 2..1 pick the
# flag, bit 0 inverts it.
chip("branch_unit", place([
    (0, 0, inp("funct3", 3)), (0, 1, inp("eq")), (0, 2, inp("lt")), (0, 3, inp("ltu")),
    (0, 4, inp("branch")),
    (1, 2, part("pick_lt_or_ltu", "Mux")), (2, 1, part("pick_flag", "Mux")),
    (3, 1, part("invert_if_odd", "Xor")), (4, 2, part("and_is_branch", "And")), (5, 2, out("taken"))]),
    [["funct3:1", "pick_lt_or_ltu.sel"], ["lt", "pick_lt_or_ltu.a"], ["ltu", "pick_lt_or_ltu.b"],
     ["funct3:2", "pick_flag.sel"], ["eq", "pick_flag.a"], ["pick_lt_or_ltu", "pick_flag.b"],
     ["pick_flag", "invert_if_odd.a"], ["funct3:0", "invert_if_odd.b"],
     ["invert_if_odd", "and_is_branch.a"], ["branch", "and_is_branch.b"], ["and_is_branch", "taken"]],
    [table("conditions", ["funct3", "eq", "lt", "ltu", "branch"], ["taken"],
           [[f3, eq, lt, ltu, br, br & ({0: eq, 1: 1 - eq, 4: lt, 5: 1 - lt, 6: ltu, 7: 1 - ltu}[f3])]
            for f3 in (0, 1, 4, 5, 6, 7) for eq in (0, 1) for lt in (0, 1) for ltu in (0, 1)
            for br in (0, 1)]), unopt()])

# ── next_pc ──────────────────────────────────────────────────────────────
chip("next_pc", place([
    (0, 0, inp("pc", 32)), (0, 2, inp("rs1", 32)), (0, 3, inp("imm", 32)), (0, 4, inp("jump_reg")),
    (0, 5, inp("jump")), (0, 6, inp("taken")),
    (1, 0, const("four", 4, 32)), (2, 0, part("plus_4", "Add", 32)),
    (1, 2, part("pick_base", "Mux", 32)), (2, 2, part("target", "Add", 32)),
    (2, 3, const("zero", 0, 1)), (3, 2, part("even_target", "Merge", widths=[1, 31])),
    (2, 5, part("go", "Or")), (4, 1, part("pick_next", "Mux", 32)),
    (5, 0, out("pc_plus_4", 32)), (5, 1, out("next", 32))]),
    [["pc", "plus_4.a", "pick_base.a"], ["four", "plus_4.b"], ["rs1", "pick_base.b"],
     ["jump_reg", "pick_base.sel"], ["pick_base", "target.a"], ["imm", "target.b"],
     ["zero", "even_target.a0"], ["target.sum:1..32", "even_target.a1"],
     ["jump", "go.a"], ["taken", "go.b"], ["go", "pick_next.sel"],
     ["plus_4.sum", "pick_next.a", "pc_plus_4"], ["even_target", "pick_next.b"], ["pick_next", "next"]],
    [formula("next", {"pc_plus_4": "pc + 4",
                      "next": "(jump || taken) ? ((jump_reg ? rs1 : pc) + imm) & 0xFFFFFFFE : pc + 4"},
             samples=300), unopt()])

# ── byte lanes ───────────────────────────────────────────────────────────
# Memory is 32-bit words; `offset` (the low two address bits) says which
# byte of the word an access starts at. Shifting by whole bytes moves a
# value into its lane (stores) or back out of it (loads).
for name, left in (("lanes_up", True), ("lanes_down", False)):
    parts = [(0, 0, inp("word", 32)), (0, 2, inp("offset", 2)),
             (1, 0, part("by_1_byte", "Mux", 32)), (2, 0, part("by_2_bytes", "Mux", 32)),
             (3, 0, out("y", 32))]
    wires = [["offset:0", "by_1_byte.sel"], ["offset:1", "by_2_bytes.sel"], ["word", "by_1_byte.a"],
             ["by_1_byte", "by_2_bytes.a"], ["by_2_bytes", "y"]]
    for k, (mux, prev) in enumerate((("by_1_byte", "word"), ("by_2_bytes", "by_1_byte"))):
        n = 8 << k
        parts.append((1 + k, 1, const(f"zeros_{n}", 0, n)))
        if left:
            wires += [[f"zeros_{n}", f"{mux}.b:0..{n}"], [f"{prev}:0..{32 - n}", f"{mux}.b:{n}..32"]]
        else:
            wires += [[f"{prev}:{n}..32", f"{mux}.b:0..{32 - n}"], [f"zeros_{n}", f"{mux}.b:{32 - n}..32"]]
    expr = "word << (8 * offset)" if left else "word >> (8 * offset)"
    chip(name, place(parts), wires, [formula("shift by bytes", {"y": expr}, samples=200), unopt()])

# ── store_unit ───────────────────────────────────────────────────────────
# funct3 bits 1..0: 0 byte, 1 half, 2 word.
chip("store_unit", place([
    (0, 0, inp("data", 32)), (0, 1, inp("offset", 2)), (0, 3, inp("funct3", 3)), (0, 5, inp("write")),
    (1, 2, const("byte_mask", 0xFF, 32)), (1, 3, const("half_mask", 0xFFFF, 32)),
    (1, 4, const("word_mask", M32, 32)),
    (2, 2, part("pick_byte_or_half", "Mux", 32)), (3, 3, part("pick_size", "Mux", 32)),
    (4, 0, use("data_to_lane", "lanes_up")), (4, 3, use("mask_to_lane", "lanes_up")),
    (5, 4, part("mask_if_write", "Switch", 32)),
    (6, 0, out("wdata", 32)), (6, 4, out("wmask", 32))]),
    [["data", "data_to_lane.word"], ["offset", "data_to_lane.offset", "mask_to_lane.offset"],
     ["funct3:0", "pick_byte_or_half.sel"], ["byte_mask", "pick_byte_or_half.a"],
     ["half_mask", "pick_byte_or_half.b"], ["funct3:1", "pick_size.sel"],
     ["pick_byte_or_half", "pick_size.a"], ["word_mask", "pick_size.b"],
     ["pick_size", "mask_to_lane.word"], ["mask_to_lane.y", "mask_if_write.d"],
     ["write", "mask_if_write.en"], ["data_to_lane.y", "wdata"], ["mask_if_write", "wmask"]],
    [table("lanes", ["data", "offset", "funct3", "write"], ["wdata", "wmask"],
           [[d, o, f3, w, rv32.store_lanes(d, o, f3)[0], rv32.store_lanes(d, o, f3)[1] * w]
            for d in (0x12345678, 0xFFFFFFFF, 0x80C0E0F1)
            for f3, o in ((0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (1, 2), (2, 0)) for w in (0, 1)]),
     unopt()])

# ── load_unit ────────────────────────────────────────────────────────────
# funct3 bits 1..0: 0 byte, 1 half, 2 word; bit 2: unsigned (zero-extend).
chip("load_unit", place([
    (0, 1, inp("word", 32)), (0, 2, inp("offset", 2)), (0, 4, inp("funct3", 3)),
    (1, 1, use("from_lane", "lanes_down")),
    (2, 0, part("byte_signed", "Extend", **{"from": 8, "to": 32, "signed": True})),
    (2, 1, part("byte_unsigned", "Extend", **{"from": 8, "to": 32, "signed": False})),
    (2, 2, part("half_signed", "Extend", **{"from": 16, "to": 32, "signed": True})),
    (2, 3, part("half_unsigned", "Extend", **{"from": 16, "to": 32, "signed": False})),
    (3, 0.5, part("pick_byte", "Mux", 32)), (3, 2.5, part("pick_half", "Mux", 32)),
    (4, 1.5, part("pick_byte_or_half", "Mux", 32)), (5, 2, part("pick_size", "Mux", 32)),
    (6, 2, out("value", 32))]),
    [["word", "from_lane.word"], ["offset", "from_lane.offset"],
     ["from_lane.y:0..8", "byte_signed", "byte_unsigned"],
     ["from_lane.y:0..16", "half_signed", "half_unsigned"],
     ["funct3:2", "pick_byte.sel", "pick_half.sel"],
     ["byte_signed", "pick_byte.a"], ["byte_unsigned", "pick_byte.b"],
     ["half_signed", "pick_half.a"], ["half_unsigned", "pick_half.b"],
     ["funct3:0", "pick_byte_or_half.sel"], ["pick_byte", "pick_byte_or_half.a"],
     ["pick_half", "pick_byte_or_half.b"], ["funct3:1", "pick_size.sel"],
     ["pick_byte_or_half", "pick_size.a"], ["from_lane.y", "pick_size.b"], ["pick_size", "value"]],
    [table("sizes and signs", ["word", "offset", "funct3"], ["value"],
           [[w, o, f3, rv32.load_value(w, o, f3)] for w in (0x12345678, 0x80C0E0F1, 0xFFFF7F80)
            for f3, o in ((0, 0), (0, 1), (0, 2), (0, 3), (4, 0), (4, 1), (4, 2), (4, 3), (1, 0), (1, 2),
                          (5, 0), (5, 2), (2, 0))]), unopt()])

# ── cpu ──────────────────────────────────────────────────────────────────
# Columns: 1 the PC, 2 decode, 3 control and immediates, 4 registers,
# 5 ALU inputs, 6 the ALU and the M unit, 7 memory access, 8-11 write back,
# 12 outputs.
CTL_TO_OUT = [n for n in CTL_OUT]
parts = [
    (0, 0, inp("reset")), (0, 3, inp("inst", 32)), (0, 9, inp("rdata", 32)), (0, 12, inp("ready")),
    # Fetch.
    (1, 0, part("pc", "Register", 32)), (1, 1.5, use("pc_logic", "next_pc")),
    (2, 0, const("reset_address", 0, 32)), (3, 0, part("pick_reset", "Mux", 32)),
    # Decode.
    (2, 3, use("decode", "decoder")), (3, 3, use("ctl", "control")), (3, 7, use("immediate", "imm_gen")),
    (4, 5, use("registers", "regfile")),
    # Execute (the M extension's unit is beside the ALU).
    (6, 8, use("mul_div", "muldiv")),
    (5, 4, part("pick_a", "Mux", 32)), (5, 6, part("pick_b", "Mux", 32)), (6, 5, use("alu", "alu")),
    (7, 3, use("branch", "branch_unit")),
    # Memory.
    (7, 7, use("store", "store_unit")), (7, 9, use("load", "load_unit")),
    # Write back.
    (8, 6, part("wb_mem", "Mux", 32)), (9, 6, part("wb_pc4", "Mux", 32)), (10, 6, part("wb_imm", "Mux", 32)),
    (11, 6, part("wb_muldiv", "Mux", 32)),
    # Run, stall and halt.
    (1, 12, part("stop", "Or")), (2, 12, part("not_stop", "Not")), (2, 13, part("not_reset", "Not")),
    (3, 12, part("can_run", "And")), (4, 12, part("run", "And")), (3, 14, part("stay_halted", "And")),
    (4, 14, part("halted_state", "Delay")), (5, 12, part("pc_enable", "Or")),
    (5, 13, part("reg_write_now", "And")), (5, 14, part("mem_write_now", "And")),
    (5, 15, part("mem_read_now", "And")),
    (3, 13, part("not_busy", "Not")), (3, 15, part("go", "And")),
    (12, 0, out("pc_out", 32)), (12, 5, out("addr", 32)), (12, 7, out("wdata", 32)),
    (12, 8, out("wmask", 32)), (12, 12, out("mem_read")), (12, 13, out("mem_write")),
    (12, 14, out("halted")),
]
wires = [
    # Fetch: the PC, and what it will be next.
    ["pc", "pc_out", "pc_logic.pc", "pick_a.b"],
    ["pc_logic.next", "pick_reset.a"], ["reset_address", "pick_reset.b"], ["reset", "pick_reset.sel"],
    ["pick_reset", "pc.d"], ["pc_enable", "pc.en"],
    # Decode: fields, class, control lines, the immediate.
    ["inst", "decode.inst", "immediate.inst"],
    *[[f"decode.is_{c}", f"ctl.is_{c}"] for c in CLASSES],
    ["decode.funct3", "ctl.funct3", "branch.funct3", "store.funct3", "load.funct3"],
    ["decode.alt", "ctl.alt", "alu.arithmetic"],
    ["ctl.imm_s", "immediate.is_s"], ["ctl.imm_b", "immediate.is_b"], ["ctl.imm_u", "immediate.is_u"],
    ["ctl.imm_j", "immediate.is_j"],
    ["decode.rs1", "registers.rs1"], ["decode.rs2", "registers.rs2"], ["decode.rd", "registers.rd"],
    # Execute.
    ["registers.rdata1", "pick_a.a", "pc_logic.rs1"], ["ctl.alu_a_pc", "pick_a.sel"],
    ["registers.rdata2", "pick_b.a", "store.data"], ["immediate.imm", "pick_b.b", "pc_logic.imm", "wb_imm.b"],
    ["ctl.alu_b_imm", "pick_b.sel"], ["pick_a", "alu.a"], ["pick_b", "alu.b"],
    ["ctl.alu_op", "alu.op"], ["ctl.alu_sub", "alu.sub"],
    ["alu.eq", "branch.eq"], ["alu.lt", "branch.lt"], ["alu.ltu", "branch.ltu"],
    ["ctl.branch", "branch.branch"], ["branch.taken", "pc_logic.taken"],
    ["ctl.jump", "pc_logic.jump"], ["ctl.jump_reg", "pc_logic.jump_reg"],
    # Memory.
    ["alu.result", "addr", "wb_mem.a"], ["alu.result:0..2", "store.offset", "load.offset"],
    ["store.wdata", "wdata"], ["store.wmask", "wmask"], ["rdata", "load.word"],
    # Write back.
    ["load.value", "wb_mem.b"], ["ctl.wb_mem", "wb_mem.sel"], ["wb_mem", "wb_pc4.a"],
    ["pc_logic.pc_plus_4", "wb_pc4.b"], ["ctl.wb_pc4", "wb_pc4.sel"], ["wb_pc4", "wb_imm.a"],
    ["ctl.wb_imm", "wb_imm.sel"], ["wb_imm", "wb_muldiv.a"], ["mul_div.result", "wb_muldiv.b"],
    ["decode.is_muldiv", "wb_muldiv.sel", "mul_div.start"], ["wb_muldiv", "registers.wdata"],
    # The M extension: a multiply or divide holds the CPU (`busy`) until its result is ready.
    ["registers.rdata1", "mul_div.a"], ["registers.rdata2", "mul_div.b"], ["decode.funct3", "mul_div.funct3"],
    ["reset", "mul_div.reset"], ["mul_div.busy", "not_busy"], ["not_busy", "go.a"], ["ready", "go.b"],
    # Run, stall and halt.
    ["ctl.halt", "stop.a"], ["halted_state", "stop.b", "halted"], ["stop", "not_stop", "stay_halted.a"],
    ["reset", "not_reset", "pc_enable.b"], ["not_reset", "can_run.b", "stay_halted.b"],
    ["not_stop", "can_run.a", "mem_read_now.b"], ["stay_halted", "halted_state"],
    ["can_run", "run.a"], ["go", "run.b"], ["run", "pc_enable.a", "reg_write_now.b", "mem_write_now.b"],
    ["ctl.reg_write", "reg_write_now.a"], ["reg_write_now", "registers.write"],
    ["ctl.mem_write", "mem_write_now.a"], ["mem_write_now", "store.write", "mem_write"],
    ["ctl.mem_read", "mem_read_now.a"], ["mem_read_now", "mem_read"],
]
# A short program fed straight into `inst`. A step's instruction is on the
# pins while its tick runs the one before, so each `expect` shows the
# outputs of that step's instruction on the state the earlier ones left.
PROGRAM = [
    (enc_i(5, 0, 0, 1), {"pc_out": 0}),                       # addi x1, x0, 5
    (enc_i(-3, 1, 0, 2), {"pc_out": 4}),                      # addi x2, x1, -3
    (enc_r(0, 2, 1, 0, 3), {"pc_out": 8}),                    # add  x3, x1, x2
    (enc_s(0x10, 3, 0, 2), {"addr": 0x10, "wdata": 7, "wmask": M32, "mem_write": 1}),  # sw x3, 16(x0)
    (enc_s(0x21, 2, 0, 0), {"addr": 0x21, "wdata": 0x200, "wmask": 0xFF00}),           # sb x2, 33(x0)
    (enc_i(0x40, 0, 2, 4, 0x03), {"addr": 0x40, "mem_read": 1, "mem_write": 0, "pc_out": 20}),  # lw x4, 64(x0)
    (enc_b(8, 1, 4, 0), {"pc_out": 24}),                      # beq x4, x1, +8 (rdata was 5: taken)
    (enc_j(-32, 5), {"pc_out": 32}),                          # jal x5, -32
    (enc_s(0, 5, 0, 2), {"pc_out": 0, "wdata": 36}),          # sw x5, 0(x0): the link
    (EBREAK, {"pc_out": 4, "halted": 0}),
    (NOP, {"pc_out": 4, "halted": 1}),
]
steps = [{"set": {"reset": 1, "ready": 1, "inst": NOP, "rdata": 5}, "ticks": 2, "expect": {"pc_out": 0, "halted": 0}}]
for i, (inst, expect) in enumerate(PROGRAM):
    step = {"set": {"inst": inst}, "ticks": 1, "expect": expect}
    if i == 0:
        step["set"]["reset"] = 0
    steps.append(step)
# Not ready: the instruction waits.
stall = [{"set": {"reset": 1, "ready": 1, "inst": NOP}, "ticks": 2},
         {"set": {"reset": 0, "ready": 0, "inst": enc_i(9, 0, 0, 1)}, "ticks": 3, "expect": {"pc_out": 0}},
         {"set": {"ready": 1}, "ticks": 2, "expect": {"pc_out": 4}},
         {"set": {"inst": enc_s(0, 1, 0, 2)}, "ticks": 1, "expect": {"wdata": 9}}]
chip("cpu", place(parts), wires, [sequence("a short program", steps), sequence("not ready", stall)])

if __name__ == "__main__":
    lib.emit()
