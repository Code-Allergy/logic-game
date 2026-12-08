"""The M extension of the `riscv` workspace: the chips `negate_if` and `muldiv`.

Not run on its own: riscv/gen/cpu.py calls `build()` once `adder` exists
and before the `cpu` chip that uses `muldiv`. riscv/README.md explains the
unit; this file is its source.

`muldiv` works on magnitudes and fixes the signs before and after. One
shift-and-add multiplier and one restoring divider share one adder and one
pair of 32-bit registers, `hi` and `lo`:

    multiply  {hi, lo} starts as {0, |rs1|}. Each step adds |rs2| to hi when
              the lowest bit of lo is 1, then shifts the 33-bit sum and lo
              one place right. After 32 steps {hi, lo} is the 64-bit product.
    divide    {hi, lo} starts as {0, |rs1|}. Each step shifts both one place
              left, and takes |rs2| off hi when that fits, putting a 1 (it
              fitted) or a 0 into the bottom of lo. After 32 steps lo is the
              quotient and hi the remainder.

The instruction stays on the CPU's inputs while the unit works, so rs1 and
rs2 stay where they are and nothing needs to be latched. A tick counter
sequences it: 0 loads, 1 to 32 step, 33 hands the result over (`busy`
falls and the CPU takes the result), 34 ticks in all.
"""

import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
sys.path.insert(0, __file__.rsplit("/", 2)[0] + "/model")
import lib  # noqa: E402
import rv32  # noqa: E402
from lib import chip, const, formula, inp, out, part, place, sequence, unopt, use  # noqa: E402

M32 = 0xFFFFFFFF
LAST = rv32.MULDIV_TICKS - 1  # the count at which the result is ready: 33

# What each funct3 means: bit 0 rs1 is signed, bit 1 rs2 is signed, bit 2
# the result is the low word (MUL, DIV, DIVU), bit 3 it is a remainder.
#         MUL    MULH   MULHSU MULHU  DIV    DIVU   REM    REMU
KINDS = [0b0100, 0b0011, 0b0001, 0b0000, 0b0111, 0b0100, 0b1011, 0b1000]


def build():
    # ── negate_if: x, or minus x ─────────────────────────────────────────
    # Minus x is not(x) plus 1. The 1 is `carry`, so that the upper half of
    # a 64-bit negation can take the carry out of the lower half.
    chip("negate_if", place([
        (0, 0, inp("x", 32)), (0, 2, inp("negate")), (0, 3, inp("carry")),
        (1, 1, part("flipped", "Not", 32)), (1, 3, const("zero", 0, 32)),
        (2, 1, part("plus_carry", "Add", 32)), (3, 0, part("pick", "Mux", 32)), (4, 0, out("y", 32))]),
        [["x", "flipped", "pick.a"], ["flipped", "plus_carry.a"], ["zero", "plus_carry.b"],
         ["carry", "plus_carry.cin"], ["plus_carry.sum", "pick.b"], ["negate", "pick.sel"],
         ["pick", "y"]],
        [formula("minus x", {"y": "negate ? ~x + carry : x"}, samples=300), unopt()])

    # ── muldiv ───────────────────────────────────────────────────────────
    parts = [
        (0, 0, inp("a", 32)), (0, 2, inp("b", 32)), (0, 4, inp("funct3", 3)), (0, 5, inp("start")),
        (0, 6, inp("reset")),
        # What the instruction is.
        (1, 4, part("kind", "Rom", 4, addr_bits=3, contents=KINDS)),
        # Signs fixed before: both operands as magnitudes.
        (1, 0, part("a_negative", "And")), (1, 1, part("b_negative", "And")),
        (1, 2, const("one", 1, 1)), (2, 0, use("magnitude_a", "negate_if")),
        (2, 2, use("magnitude_b", "negate_if")),
        # The tick counter: 0 load, 1..32 step, 33 done.
        (1, 6, part("count", "Delay", 6)), (2, 6, const("zero_6", 0, 6)), (2, 7, const("last", LAST, 6)),
        (3, 6, part("count_plus_1", "Add", 6)), (3, 7, part("is_last", "Eq", 6)),
        (4, 7, part("not_last", "Not")), (5, 7, part("working", "And")),
        (4, 6, part("not_reset", "Not")), (5, 6, part("advance", "And")),
        (6, 6, part("next_count", "Switch", 6)), (3, 8, part("started", "ReduceOr", 6)),
        # The step: one adder for both.
        (3, 0, part("shifted_rem", "Merge", widths=[1, 31])), (4, 1, part("step_x", "Mux", 32)),
        (4, 2, part("use_b", "Or")), (5, 2, part("step_y", "Switch", 32)),
        (6, 1, use("step", "adder")),
        # Multiply: the 33-bit sum, shifted right.
        (7, 0, part("mul_hi", "Merge", widths=[31, 1])), (7, 1, part("mul_lo", "Merge", widths=[31, 1])),
        # Divide: take the difference when it fits, shift a bit into the quotient.
        (7, 3, part("take", "Or")), (8, 3, part("div_hi", "Mux", 32)),
        (8, 4, part("div_lo", "Merge", widths=[1, 31])),
        (9, 0, part("run_hi", "Mux", 32)), (9, 1, part("run_lo", "Mux", 32)),
        (10, 0, part("next_hi", "Switch", 32)), (10, 1, part("next_lo", "Mux", 32)),
        (11, 0, part("hi", "Register", 32)), (11, 3, part("lo", "Register", 32)),
        # Signs fixed after.
        (6, 10, part("product_sign", "Xor")), (7, 10, part("b_nonzero", "ReduceOr", 32)),
        (8, 10, part("quotient_sign", "And")), (9, 10, part("negate", "Mux")),
        (6, 11, const("zero", 0, 32)), (7, 11, part("lo_is_zero", "Eq", 32)), (8, 11, part("hi_carry", "Or")),
        (12, 0, use("lo_fixed", "negate_if")), (12, 2, use("hi_fixed", "negate_if")),
        (13, 1, part("pick_word", "Mux", 32)),
        (14, 0, out("result", 32)), (14, 3, out("busy")),
    ]
    wires = [
        ["funct3", "kind.addr"],
        # Signs fixed before.
        ["a:31", "a_negative.a"], ["kind:0", "a_negative.b"], ["b:31", "b_negative.a"], ["kind:1", "b_negative.b"],
        ["a", "magnitude_a.x"], ["a_negative", "magnitude_a.negate", "product_sign.a", "negate.b"],
        ["b", "magnitude_b.x", "b_nonzero"], ["b_negative", "magnitude_b.negate", "product_sign.b"],
        ["one", "magnitude_a.carry", "magnitude_b.carry", "count_plus_1.cin", "lo_fixed.carry"],
        # The counter: 0 while idle, up by one every tick while working.
        ["count", "count_plus_1.a", "is_last.a", "started"], ["zero_6", "count_plus_1.b"],
        ["last", "is_last.b"], ["is_last", "not_last"], ["start", "working.a"], ["not_last", "working.b"],
        ["reset", "not_reset"], ["working", "advance.a", "hi.en", "lo.en", "busy"],
        ["not_reset", "advance.b"], ["advance", "next_count.en"], ["count_plus_1.sum", "next_count.d"],
        ["next_count", "count"],
        # The step: hi (multiply) or hi and lo's top bit shifted left (divide),
        # plus |rs2| (the multiplier's low bit decides) or minus |rs2|.
        ["lo:31", "shifted_rem.a0"], ["hi:0..31", "shifted_rem.a1"],
        ["funct3:2", "step_x.sel", "step.sub", "use_b.b", "run_hi.sel", "run_lo.sel", "hi_carry.b"],
        ["hi", "step_x.a"], ["shifted_rem", "step_x.b", "div_hi.a"],
        ["lo:0", "use_b.a"], ["use_b", "step_y.en"], ["magnitude_b", "step_y.d"],
        ["step_x", "step.a"], ["step_y", "step.b"],
        # Multiply: {carry, sum} and lo shifted right one place.
        ["step.sum:1..32", "mul_hi.a0"], ["step.carry", "mul_hi.a1", "take.b"],
        ["lo:1..32", "mul_lo.a0"], ["step.sum:0", "mul_lo.a1"],
        # Divide: the difference when it fits (hi had a top bit, or no borrow).
        ["hi:31", "take.a"], ["take", "div_hi.sel", "div_lo.a0"], ["step.sum", "div_hi.b"],
        ["lo:0..31", "div_lo.a1"],
        ["mul_hi", "run_hi.a"], ["div_hi", "run_hi.b"], ["mul_lo", "run_lo.a"], ["div_lo", "run_lo.b"],
        # Load (count 0): hi is 0 and lo is |rs1|.
        ["started", "next_hi.en", "next_lo.sel"], ["run_hi", "next_hi.d"], ["magnitude_a", "next_lo.a"],
        ["run_lo", "next_lo.b"], ["next_hi", "hi.d"], ["next_lo", "lo.d"],
        # Signs fixed after: negate the 64 bits, or the quotient, or the remainder.
        ["product_sign", "quotient_sign.a"], ["b_nonzero", "quotient_sign.b"],
        ["quotient_sign", "negate.a"], ["kind:3", "negate.sel"],
        ["negate", "lo_fixed.negate", "hi_fixed.negate"],
        ["zero", "lo_is_zero.b"], ["lo", "lo_is_zero.a", "lo_fixed.x"], ["hi", "hi_fixed.x"],
        ["lo_is_zero", "hi_carry.a"], ["hi_carry", "hi_fixed.carry"],
        ["kind:2", "pick_word.sel"], ["hi_fixed", "pick_word.a"], ["lo_fixed", "pick_word.b"],
        ["pick_word", "result"],
    ]
    chip("muldiv", place(parts), wires, tests())


def cases():
    """(funct3, a, b) cases: every operation on the corners and on randoms."""
    r = lib.rng(11)
    corners = [0, 1, M32, 0x80000000, 0x7FFFFFFF, 3, (-7) & M32, 0x10000]
    out_ = []
    for f3 in range(8):
        for a, b in [(7, 3), ((-7) & M32, 3), (7, (-3) & M32), ((-7) & M32, (-3) & M32), (5, 0), ((-5) & M32, 0),
                     (0x80000000, M32), (0x80000000, 1), (M32, M32), (0x80000000, 0x80000000),
                     (0x7FFFFFFF, 0x7FFFFFFF), (0, 9), (M32, 2)]:
            out_.append((f3, a, b))
        for _ in range(8):
            out_.append((f3, r.choice(corners + [r.getrandbits(32)]), r.choice(corners + [r.getrandbits(32)])))
        out_.append((f3, r.getrandbits(32), r.getrandbits(32)))
        out_.append((f3, r.getrandbits(32), r.getrandbits(16)))
    return out_


def tests():
    """A multiply or divide takes 34 ticks, and one more hands over to
    the next: a sequence runs each case, and checks `busy` while it works,
    the result when it is done, and that `busy` falls only then."""
    steps = []
    for f3, a, b in cases():
        steps += [{"set": {"funct3": f3, "a": a, "b": b, "start": 1}, "ticks": rv32.MULDIV_TICKS - 1,
                   "expect": {"busy": 1}},
                  {"ticks": 1, "expect": {"busy": 0, "result": rv32.muldiv(f3, a, b)}},
                  {"set": {"start": 0}, "ticks": 2, "expect": {"busy": 0}}]
    return [sequence("every operation", steps), unopt(100)]
