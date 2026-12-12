#!/usr/bin/env python3
"""The computer around the CPU: the root circuit of the `riscv` workspace.

    python3 riscv/gen/computer.py > riscv/build/computer.json

Memory map (the top hex digit of an address picks the device; see
docs/riscv-plan.md and riscv/README.md):

    0 program ROM   1 RAM   2 screen   3 terminal   4 keys, timer, ...
"""

import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
sys.path.insert(0, __file__.rsplit("/", 2)[0] + "/model")
import lib  # noqa: E402
import rv32  # noqa: E402
from lib import chip, const, formula, inp, out, part, place, sequence, table, unopt, use  # noqa: E402

M32 = 0xFFFFFFFF
ROM_BITS = 14  # 16384 words of 32 bits: 64 KiB
RAM_BITS = 14
DEVICES = ["rom", "ram", "screen", "terminal", "io"]
BUTTONS = ["up", "down", "left", "right", "a", "b", "start", "select"]
KEYS = {"up": "ArrowUp", "down": "ArrowDown", "left": "ArrowLeft", "right": "ArrowRight",
        "a": "KeyX", "b": "KeyZ", "start": "Enter", "select": "ShiftRight"}

# ── rom_port: the program ROM, its one port shared by fetch and data ─────
# Normally the ROM is addressed by the PC and gives the instruction. When
# the instruction is a load from the ROM itself (`read_data`), this tick
# is not `ready`: the instruction and the data address are kept, and on
# the second tick the ROM is addressed by the kept address while the CPU
# is given the kept instruction again, now with its data.
# `rom_port(bits)` makes it for a ROM of 2^bits words (riscv-os has a
# larger one).
def rom_port(bits):
    chip("rom_port", place([
      (0, 0, inp("pc", 32)), (0, 2, inp("addr", 32)), (0, 4, inp("read_data")), (0, 5, inp("reset")),
      (1, 5, part("not_reset", "Not")), (1, 6, part("not_second", "Not")),
      (2, 4, part("first", "And")), (3, 5, part("first_tick", "And")),
      (4, 5, part("second_tick", "Delay")),
      (4, 2, part("kept_addr", "Register", bits)), (5, 1, part("pick_addr", "Mux", bits)),
      (6, 1, part("rom", "Rom", 32, addr_bits=bits, contents=[])),
      (7, 3, part("kept_inst", "Register", 32)), (8, 0, part("pick_inst", "Mux", 32)),
      (5, 6, part("not_first", "Not")),
      (9, 0, out("inst", 32)), (9, 1, out("data", 32)), (9, 6, out("ready"))]),
      [["read_data", "first.a"], ["second_tick", "not_second", "pick_addr.sel", "pick_inst.sel"],
       ["not_second", "first.b"], ["first", "first_tick.a"], ["reset", "not_reset"],
       ["not_reset", "first_tick.b"], ["first_tick", "second_tick", "kept_addr.en", "kept_inst.en", "not_first"],
       [f"addr:2..{2 + bits}", "kept_addr.d"], [f"pc:2..{2 + bits}", "pick_addr.a"], ["kept_addr", "pick_addr.b"],
       ["pick_addr", "rom.addr"], ["rom.data", "kept_inst.d", "pick_inst.a", "data"],
       ["kept_inst", "pick_inst.b"], ["pick_inst", "inst"], ["not_first", "ready"]],
      [sequence("a data read takes two ticks", [
          {"set": {"pc": 8, "addr": 0x40}, "ticks": 1, "expect": {"ready": 1}},
          {"set": {"read_data": 1}, "ticks": 1, "expect": {"ready": 0}},
          {"ticks": 1, "expect": {"ready": 1}},
          {"ticks": 1, "expect": {"ready": 0}},
          {"set": {"read_data": 0}, "ticks": 1, "expect": {"ready": 1}},
          {"ticks": 1, "expect": {"ready": 1}}])])


rom_port(ROM_BITS)

# ── address_decoder ──────────────────────────────────────────────────────
parts = [(0, 2, inp("addr", 32))]
wires = []
for i, d in enumerate(DEVICES):
    parts += [(1, i, const(f"digit_{i}", i, 4)), (2, i, part(f"match_{d}", "Eq", 4)), (3, i, out(f"is_{d}"))]
    wires += [["addr:28..32", f"match_{d}.a"], [f"digit_{i}", f"match_{d}.b"], [f"match_{d}", f"is_{d}"]]
chip("address_decoder", place(parts), wires,
     [formula("top digit", {f"is_{d}": f"(addr >> 28) == {i}" for i, d in enumerate(DEVICES)}, samples=200),
      table("each device", ["addr"], [f"is_{d}" for d in DEVICES],
            [[a] + [int(a >> 28 == i) for i in range(5)]
             for a in (0, 0x0000FFFC, 0x10000000, 0x1000FFFF, 0x20003FFF, 0x30000010, 0x40000004,
                       0x50000000, 0xF0000000)]), unopt()])

# ── keypad: eight buttons as one word ────────────────────────────────────
chip("keypad", place(
    [(0, i, inp(b)) for i, b in enumerate(BUTTONS)] +
    [(1, 3, part("buttons", "Merge", widths=[1] * 8)),
     (2, 3, part("as_word", "Extend", **{"from": 8, "to": 32, "signed": False})), (3, 3, out("keys", 32))]),
    [[b, f"buttons.a{i}"] for i, b in enumerate(BUTTONS)] + [["buttons", "as_word"], ["as_word", "keys"]],
    [formula("bits", {"keys": " | ".join(f"({b} << {i})" for i, b in enumerate(BUTTONS))}), unopt()])

# ── timer: counts ticks ──────────────────────────────────────────────────
chip("timer", place([
    (0, 0, const("one", 1, 1)), (0, 1, const("zero", 0, 32)), (1, 0, part("plus_1", "Add", 32)),
    (2, 0, part("count", "Delay", 32)), (3, 0, out("ticks", 32))]),
    [["count", "plus_1.a", "ticks"], ["zero", "plus_1.b"], ["one", "plus_1.cin"], ["plus_1.sum", "count"]],
    [sequence("counts", [{"ticks": 1, "expect": {"ticks": 1}}, {"ticks": 9, "expect": {"ticks": 10}}])])

# ── random: xorshift, a new number every tick ────────────────────────────
# x ^= x << 13; x ^= x >> 17; x ^= x << 5. From 0 it would stay 0, so 0
# (power-on) is replaced by a seed.
parts = [(0, 0, part("state", "Delay", 32)), (0, 1, const("zero", 0, 32)), (0, 2, const("seed", rv32.SEED, 32)),
         (1, 1, part("is_zero", "Eq", 32)), (2, 0, part("start", "Mux", 32)), (9, 0, out("value", 32))]
wires = [["state", "is_zero.a", "start.a", "value"], ["zero", "is_zero.b"], ["is_zero", "start.sel"],
         ["seed", "start.b"]]
prev = "start"
for i, (n, left) in enumerate(((13, True), (17, False), (5, True))):
    x = f"xor_{'left' if left else 'right'}_{n}"
    parts += [(3 + 2 * i, 0, part(x, "Xor", 32)), (2 + 2 * i, 1, const(f"zeros_{n}", 0, n))]
    wires.append([prev, f"{x}.a"])
    if left:
        wires += [[f"zeros_{n}", f"{x}.b:0..{n}"], [f"{prev}:0..{32 - n}", f"{x}.b:{n}..32"]]
    else:
        wires += [[f"{prev}:{n}..32", f"{x}.b:0..{32 - n}"], [f"zeros_{n}", f"{x}.b:{32 - n}..32"]]
    prev = x
wires.append([prev, "state"])
seq, x = [], 0
for _ in range(6):
    x = rv32.xorshift(x)
    seq.append({"ticks": 1, "expect": {"value": x}})
chip("random", place(parts), wires, [sequence("the sequence", seq)])

# ── console_port: a byte for whoever is watching the root ────────────────
chip("console_port", place([
    (0, 0, inp("byte", 8)), (0, 1, inp("write")),
    (1, 0, part("last_byte", "Register", 8)), (1, 1, part("written", "Delay")),
    (2, 0, out("console", 8)), (2, 1, out("console_write"))]),
    [["byte", "last_byte.d"], ["write", "last_byte.en", "written"], ["last_byte", "console"],
     ["written", "console_write"]],
    [sequence("latches a byte", [
        {"set": {"byte": 65, "write": 1}, "ticks": 2, "expect": {"console": 65, "console_write": 1}},
        {"set": {"byte": 66, "write": 0}, "ticks": 2, "expect": {"console": 65, "console_write": 0}}])])

# ── pick_byte: the byte a store put in its lane ──────────────────────────
chip("pick_byte", place([
    (0, 0, inp("word", 32)), (0, 1, inp("offset", 2)), (1, 0, use("from_lane", "lanes_down")),
    (2, 0, out("byte", 8))]),
    [["word", "from_lane.word"], ["offset", "from_lane.offset"], ["from_lane.y:0..8", "byte"]],
    [formula("byte", {"byte": "word >> (8 * offset)"}, samples=100), unopt()])

# ── speaker_port: a tone generator and a sample register, one loudspeaker ─
# TONE holds the half period of a square wave in ticks (0: no tone); a
# down counter reloads from it, and the square flips each time it does (and
# rests at 0 while there is no tone).
# SAMPLE holds what the speaker plays while there is no tone: a DAC the
# program writes at its own rate. The Speaker part is declared at the
# CPU's 1 MHz, so a tick is a microsecond whatever the transport does.
SPEAKER_HZ = 1000000
chip("speaker_port", place([
    (0, 0, inp("wdata", 32)), (0, 1, inp("write_tone")), (0, 2, inp("write_sample")),
    (1, 0, part("tone", "Register", 16)), (1, 1, part("sample", "Register", 8)),
    (1, 3, const("ones", 0xFFFF, 16)), (1, 4, const("no_carry", 0, 1)), (1, 5, const("two", 2, 16)),
    (2, 3, part("count_down", "Add", 16)), (2, 5, part("reload", "LtU", 16)),
    (3, 4, part("next_count", "Mux", 16)), (4, 4, part("count", "Delay", 16)),
    (3, 6, part("flip", "Xor")), (3.5, 7, part("only_while_playing", "And")), (4, 6, part("square", "Delay")),
    (2, 7, part("tone_on", "ReduceOr", 16)),
    (4, 7, part("square_level", "Extend", **{"from": 1, "to": 8, "signed": True})),
    (5, 6, part("level", "Mux", 8)), (6, 6, part("speaker", "Speaker", 8, mode="Level", signed=False,
                                                  clock=SPEAKER_HZ, volume=40)),
    (6, 4, out("value", 8))]),
    [["wdata:0..16", "tone.d"], ["write_tone", "tone.en"], ["wdata:0..8", "sample.d"], ["write_sample", "sample.en"],
     ["count", "count_down.a", "reload.a"], ["ones", "count_down.b"], ["no_carry", "count_down.cin"],
     ["two", "reload.b"], ["count_down.sum", "next_count.a"], ["tone", "next_count.b", "tone_on"],
     ["reload", "next_count.sel", "flip.a"], ["next_count", "count"],
     ["square", "flip.b", "square_level"], ["flip", "only_while_playing.a"],
     ["only_while_playing", "square"], ["tone_on", "level.sel", "only_while_playing.b"], ["sample", "level.a"], ["square_level", "level.b"],
     ["level", "value", "speaker.value"]],
    [])


def speaker_model(writes, ticks):
    """The `value` of speaker_port after each of `ticks` ticks, for
    `writes`: {tick: (tone or None, sample or None)}, applied in that tick."""
    count = square = tone = sample = 0
    values = []
    for t in range(ticks):
        w = writes.get(t, (None, None))
        reload = count < 2
        count = tone if reload else (count - 1) & 0xFFFF
        # The square holds at 0 while there is no tone, so that a tone
        # starts clean.
        square = int(bool(square ^ reload) and tone != 0)
        if w[0] is not None:
            tone = w[0] & 0xFFFF
        if w[1] is not None:
            sample = w[1] & 0xFF
        values.append((0xFF if square else 0) if tone else sample)
    return values


# A chip's test sets its inputs before the tick that is to see them but the
# registers sample them one tick later (an input "reaches the logic at the
# next tick"): the step before tick t sets what is written at t. On the
# computer the CPU's store is seen in the tick it is made.
_writes = {1: (3, None), 2: (None, 0x55), 14: (4, None), 41: (0, None), 42: (None, 0x80), 46: (None, 0x10),
           47: (2, None), 61: (0, None)}
_steps = []
for _t, _v in enumerate(speaker_model(_writes, 70)):
    _w = _writes.get(_t + 1, (None, None))
    _set = {"write_tone": int(_w[0] is not None), "write_sample": int(_w[1] is not None),
            "wdata": _w[0] if _w[0] is not None else (_w[1] if _w[1] is not None else 0)}
    _steps.append({"set": _set, "ticks": 1, "expect": {"value": _v}})
lib.EDITS[-1]["ops"].append({"tests": [sequence("tones and samples", _steps)]})

# ── io: the registers at 0x4000_0000 ─────────────────────────────────────
# Word 0 KEYS (read), 1 TICKS (read), 2 RANDOM (read), 3 CONSOLE (write),
# 4 LEDS (write), 5 TONE and 6 SAMPLE (write: the loudspeaker).
parts = [(0, i, inp(b)) for i, b in enumerate(BUTTONS)]
parts += [(0, 9, inp("addr", 32)), (0, 10, inp("write")), (0, 11, inp("wdata", 32)), (0, 12, inp("byte", 8)),
          (1, 3, use("pad", "keypad")), (1, 5, use("time", "timer")), (1, 7, use("dice", "random")),
          (2, 4, part("pick_keys_or_ticks", "Mux", 32)), (3, 5, part("pick_read", "Mux", 32)),
          (1, 9, const("three", 3, 3)), (1, 10, const("four", 4, 3)),
          (1, 12, const("five", 5, 3)), (1, 13, const("six", 6, 3)),
          (2, 9, part("is_console", "Eq", 3)), (2, 10, part("is_leds", "Eq", 3)),
          (2, 12, part("is_tone", "Eq", 3)), (2, 13, part("is_sample", "Eq", 3)),
          (3, 9, part("write_console", "And")), (3, 10, part("write_leds", "And")),
          (3, 12, part("write_tone", "And")), (3, 13, part("write_sample", "And")),
          (4, 12, use("voice", "speaker_port")),
          (4, 9, use("console_reg", "console_port")), (4, 11, part("leds_reg", "Register", 32)),
          (5, 5, out("rdata", 32)), (5, 9, out("console", 8)), (5, 10, out("console_write")),
          (5, 11, out("leds", 32))]
wires = [[b, f"pad.{b}"] for b in BUTTONS]
wires += [["pad.keys", "pick_keys_or_ticks.a"], ["time.ticks", "pick_keys_or_ticks.b"],
          ["addr:2", "pick_keys_or_ticks.sel"], ["pick_keys_or_ticks", "pick_read.a"],
          ["dice.value", "pick_read.b"], ["addr:3", "pick_read.sel"], ["pick_read", "rdata"],
          ["addr:2..5", "is_console.a", "is_leds.a", "is_tone.a", "is_sample.a"],
          ["three", "is_console.b"], ["four", "is_leds.b"], ["five", "is_tone.b"], ["six", "is_sample.b"],
          ["is_console", "write_console.a"], ["is_leds", "write_leds.a"],
          ["is_tone", "write_tone.a"], ["is_sample", "write_sample.a"],
          ["write", "write_console.b", "write_leds.b", "write_tone.b", "write_sample.b"],
          ["write_tone", "voice.write_tone"], ["write_sample", "voice.write_sample"],
          ["byte", "console_reg.byte"], ["write_console", "console_reg.write"],
          ["wdata", "leds_reg.d", "voice.wdata"], ["write_leds", "leds_reg.en"],
          ["console_reg.console", "console"], ["console_reg.console_write", "console_write"],
          ["leds_reg", "leds"]]
chip("io", place(parts), wires,
     [sequence("registers", [
         {"set": {"up": 1, "a": 1, "addr": 0x40000000}, "ticks": 1, "expect": {"rdata": 0x11}},
         {"set": {"addr": 0x40000004}, "ticks": 1, "expect": {"rdata": 2}},
         {"set": {"addr": 0x40000010, "write": 1, "wdata": 0xCAFE}, "ticks": 2, "expect": {"leds": 0xCAFE}},
         {"set": {"addr": 0x4000000C, "byte": 33}, "ticks": 2,
          "expect": {"leds": 0xCAFE, "console": 33, "console_write": 1}},
         {"set": {"write": 0, "addr": 0x40000008}, "ticks": 2, "expect": {"console_write": 0}}])])

# ── main: the computer ───────────────────────────────────────────────────
parts = [(0, 0, inp("reset"))]
parts += [(0, 9 + i, inp(b, key=KEYS[b])) for i, b in enumerate(BUTTONS)]
parts += [
    (1, 2, use("cpu", "cpu")), (3, 0, use("program", "rom_port")),
    (3, 3, use("device", "address_decoder")), (4, 1, part("read_rom", "And")),
    # RAM: words with a write mask.
    (4, 4, part("ram_mask", "Switch", 32)), (5, 4, part("ram", "Ram2", 32, addr_bits=RAM_BITS, reads=1, mask=True)),
    # The two screens take one byte per store.
    (4, 6, use("stored_byte", "pick_byte")), (4, 7, part("write_screen", "And")),
    (4, 8, part("write_terminal", "And")),
    (10, 3, part("screen", "Screen", mode="Framebuffer", width=128, height=128, palette="Rgb332", scale=3)),
    (10.5, 8, part("terminal", "Screen", mode="Text", width=32, height=16, scale=2)),
    (4, 10, part("write_io", "And")), (5, 11, use("devices", "io")),
    # What a load reads.
    (6, 2, part("read_ram_or_rom", "Mux", 32)), (7, 2, part("read_io", "Mux", 32)),
    (7, 0, part("pc", "Display", 32)), (7, 13, out("halted")), (7, 14, part("leds", "Display", 32)),
    (7, 15, out("console", 8)), (7, 16, out("console_write")),
]
wires = [
    ["reset", "cpu.reset", "program.reset"],
    ["cpu.pc_out", "program.pc", "pc"], ["program.inst", "cpu.inst"], ["program.ready", "cpu.ready"],
    ["cpu.addr", "program.addr", "device.addr", "devices.addr"],
    ["cpu.mem_read", "read_rom.a"], ["device.is_rom", "read_rom.b", "read_ram_or_rom.sel"],
    ["read_rom", "program.read_data"],
    ["cpu.addr:2..16", "ram.waddr", "ram.raddr0"], ["cpu.wdata", "ram.wdata", "stored_byte.word", "devices.wdata"],
    ["cpu.wmask", "ram_mask.d"], ["device.is_ram", "ram_mask.en"], ["ram_mask", "ram.we"],
    ["cpu.addr:0..2", "stored_byte.offset"],
    ["cpu.mem_write", "write_screen.a", "write_terminal.a", "write_io.a"],
    ["device.is_screen", "write_screen.b"], ["device.is_terminal", "write_terminal.b"],
    ["device.is_io", "write_io.b", "read_io.sel"],
    ["cpu.addr:0..14", "screen.addr"], ["write_screen", "screen.we"], ["stored_byte.byte", "screen.wdata"],
    ["cpu.addr:0..9", "terminal.addr"], ["write_terminal", "terminal.we"],
    ["stored_byte.byte", "terminal.char", "devices.byte"],
    ["write_io", "devices.write"], *[[b, f"devices.{b}"] for b in BUTTONS],
    ["ram.rdata0", "read_ram_or_rom.a"], ["program.data", "read_ram_or_rom.b"],
    ["read_ram_or_rom", "read_io.a"], ["devices.rdata", "read_io.b"], ["read_io", "cpu.rdata"],
    ["cpu.halted", "halted"], ["devices.leds", "leds"], ["devices.console", "console"],
    ["devices.console_write", "console_write"],
]
lib.EDITS.append({"circuit": "main", "ops": [{"add": place(parts)}, {"wire": wires}]})

if __name__ == "__main__":
    lib.emit()
