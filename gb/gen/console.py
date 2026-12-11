#!/usr/bin/env python3
"""The chips made of primitives, and the root circuit of the `gb`
workspace (docs/gameboy-plan.md).

    python3 gb/gen/console.py > gb/build/console.json

Needs the imported chips `sm83`, `gameboy`, `gb_mbc1`, `gb_mbc3`,
`gb_mbc5` (gb/rtl). Makes:

- `cpu_tb`: the CPU on 64 KiB of RAM, one tick per M-cycle with `ce` 1
  (the single-step vectors run on it).
- `cart_rom`, `cart_mbc1`, `cart_mbc3`, `cart_mbc5`: the cartridges, with
  the same ports. Their memories are `rom`, `ram`, and the one-word ROMs
  `rom_mask` and `ram_mask` (bank counts - 1).
- `serial_printer`: logs every byte the serial port sends into `log`,
  counting them in `count`.
- the root: clock enable, console, cartridge slot, screen, buttons; and
  `tb_rom`, `tb_mbc1`, `tb_mbc3`, `tb_mbc5`, the same with a known
  cartridge in the slot, for suite configs (which cannot swap the root's).
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import apu_tests  # noqa: E402

EDITS = []


def chip(name, parts, wires):
    EDITS.append({"circuit": name, "ops": [{"add": parts}, {"wire": wires}]})


def inp(name, w=1):
    return {"name": name, "type": "Input", "w": w}


def out(name, w=1):
    return {"name": name, "type": "Output", "w": w}


def const(name, value, w=1):
    return {"name": name, "type": "Const", "w": w, "value": value}


def use(name, cell):
    return {"name": name, "use": cell}


chip("cpu_tb",
     [inp("ce"), inp("res"), inp("irq", 5), use("cpu", "sm83"),
      {"name": "ram", "type": "Ram", "addr_bits": 16, "w": 8},
      {"name": "we", "type": "And"},
      out("addr", 16), out("data", 8), out("wr"), out("sync")],
     [["ce", "cpu.ce", "we.a"], ["res", "cpu.res"], ["irq", "cpu.irq"],
      ["cpu.addr", "ram.addr", "addr"], ["cpu.dout", "ram.wdata"], ["cpu.wr", "we.b", "wr"],
      ["we", "ram.we"], ["ram.data", "cpu.din", "data"], ["cpu.sync", "sync"]])


def irq_test(name, program, expect):
    """A stored test of `cpu_tb`: `program` at $0000 (the rest of RAM is
    NOPs, the handler at $0040 too), the vertical-blank interrupt held
    pending and never acknowledged, 40 M-cycles, then `expect`. If the
    handler ran with IME on, it would nest every six cycles and SP would
    keep falling."""
    return {"name": name, "script": {"steps": [
        {"poke": {"ram": [[i, b] for i, b in enumerate(program)]}},
        {"set": {"ce": 1, "irq": 1}}, {"ticks": 40},
        {"expect": {f"cpu/{r}_reg": v for r, v in expect.items()}}]}}


EDITS.append({"circuit": "cpu_tb", "ops": [{"tests": [
    # EI; EI: IME is on after the second EI and its delayed enable is
    # still set; the dispatch must clear both, or the handler's first
    # instruction turns IME back on.
    irq_test("EI EI then an interrupt does not nest", [0xFB, 0xFB],
             {"sp": 0xFFFE, "ime": 0, "ei": 0, "isr": 0}),
    # EI; NOP: one dispatch, after the NOP.
    irq_test("EI takes effect after the next instruction", [0xFB, 0x00],
             {"sp": 0xFFFE, "ime": 0, "ei": 0}),
    # EI; DI: DI wins, no dispatch at all.
    irq_test("EI DI leaves interrupts off", [0xFB, 0xF3], {"sp": 0, "ime": 0, "ei": 0}),
    # EI; HALT with the interrupt already pending: no sleep, one dispatch.
    irq_test("EI HALT with a pending interrupt dispatches once", [0xFB, 0x76],
             {"sp": 0xFFFE, "ime": 0, "ei": 0, "halted": 0}),
    # EI; RETI: RETI pops $D9FB (SP 0 -> 2) and enables; one dispatch
    # pushes it again (SP 2 -> 0).
    irq_test("EI RETI dispatches once", [0xFB, 0xD9], {"sp": 0, "ime": 0, "ei": 0}),
]}]})

# The sound hardware on its own, with a clock enable of its own, for the
# stored tests that compare it with the Python model (apu_tests.py).
chip("tb_apu",
     [inp("res"), inp("a", 8), inp("d", 8), inp("we"), inp("fs_edge"),
      {"name": "clk", "type": "Clock", "period": 4, "duty": 1, "phase": 1},
      {"name": "mid", "type": "Clock", "period": 4, "duty": 1, "phase": 3}, use("apu", "gb_apu"),
      out("left", 10), out("right", 10), out("q", 8)],
     [["clk", "apu.ce"], ["mid", "apu.half"], ["res", "apu.res"], ["a", "apu.a"], ["d", "apu.d"], ["we", "apu.we"],
      ["fs_edge", "apu.fs_edge"], ["apu.left", "left"], ["apu.right", "right"], ["apu.q", "q"]])
EDITS.append({"circuit": "tb_apu", "ops": [{"tests": apu_tests.tests()}]})

# The timer's DIV write against the sound's frame sequencer: `edges` counts
# the clocks the timer gives it (one M-cycle a tick, `ce` always on). A
# write to DIV is a clock when the M-cycle's tick has left DIV's bit 4 up
# (tick, then the CPU's access); gb/model/apu.py `fs_edge` says when.
chip("tb_div",
     [inp("res"), inp("w_div"), const("on", 1), const("zero", 0), const("zero8", 0, 8),
      const("one", 1, 8), use("timer", "gb_timer"),
      {"name": "edges", "type": "Register", "w": 8}, {"name": "inc", "type": "Add", "w": 8},
      out("count", 8), out("div", 8)],
     [["on", "timer.ce"], ["res", "timer.res"], ["w_div", "timer.w_div"], ["zero8", "timer.d"],
      ["zero", "timer.w_tima", "timer.w_tma", "timer.w_tac"],
      ["timer.fs_edge", "edges.en"], ["edges", "inc.a", "count"], ["one", "inc.b"],
      ["inc.sum", "edges.d"], ["timer.div", "div"]])



def div_test():
    """DIV writes at and around the M-cycle where bit 10 of the counter is
    raised by the tick: the model's `Div` says how many clocks the frame
    sequencer gets (cumulative: `edges` is not reset)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model"))
    import apu
    steps, total = [], 0
    for n, write in ((100, True), (1022, True), (1023, True), (1500, True), (2046, True),
                     (1023, False), (2060, True)):
        div = apu.Div()
        for _ in range(n):
            total += div.step(False)
        total += div.step(write)
        steps += [{"set": {"res": 1, "w_div": 0}, "ticks": 2}, {"set": {"res": 0}, "ticks": n},
                  {"set": {"w_div": int(write)}, "ticks": 1},
                  {"set": {"w_div": 0}, "ticks": 3, "expect": {"count": total & 0xFF}}]
    return {"name": "DIV writes clock the frame sequencer by tick, then access",
            "sequence": {"steps": steps}}


EDITS.append({"circuit": "tb_div", "ops": [{"tests": [div_test()]}]})

CART_PORTS = [inp("a", 16), inp("d", 8), inp("wr"), inp("res"), out("q", 8)]

# ROM only: 32 KiB at $0000-$7FFF, nothing at $A000.
chip("cart_rom",
     CART_PORTS + [
         {"name": "rom", "type": "Rom", "addr_bits": 15, "w": 8, "contents": []},
         {"name": "rom_mask", "type": "Rom", "addr_bits": 1, "w": 8, "contents": [1]},
         {"name": "ram_mask", "type": "Rom", "addr_bits": 1, "w": 8, "contents": [0]},
         const("open", 0xFF, 8), const("zero", 0), {"name": "sel", "type": "Mux", "w": 8}],
     [["a:0..15", "rom.addr"], ["rom.data", "sel.a"], ["open", "sel.b"], ["a:15", "sel.sel"],
      ["sel", "q"], ["zero", "rom_mask.addr", "ram_mask.addr"]])


def mapper_cart(name, mapper, ram_bits):
    """ROM up to 2 MiB: `rom` is the first MiB, `rom_hi` the second (one
    memory holds at most 2^20 words)."""
    chip(name,
         CART_PORTS + [
             {"name": "rom", "type": "Rom", "addr_bits": 20, "w": 8, "contents": []},
             {"name": "rom_hi", "type": "Rom", "addr_bits": 20, "w": 8, "contents": []},
             {"name": "half", "type": "Mux", "w": 8},
             {"name": "ram", "type": "Ram", "addr_bits": ram_bits, "w": 8},
             {"name": "rom_mask", "type": "Rom", "addr_bits": 1, "w": 8, "contents": [1]},
             {"name": "ram_mask", "type": "Rom", "addr_bits": 1, "w": 8, "contents": [0]},
             const("zero", 0), use("mbc", mapper)],
         [["a", "mbc.a"], ["d", "mbc.d", "ram.wdata"], ["wr", "mbc.wr"], ["res", "mbc.res"],
          ["zero", "rom_mask.addr", "ram_mask.addr"],
          ["rom_mask.data", "mbc.rom_mask"], ["ram_mask.data", "mbc.ram_mask"],
          ["mbc.rom_a:0..20", "rom.addr", "rom_hi.addr"], ["mbc.rom_a:20", "half.sel"],
          ["rom.data", "half.a"], ["rom_hi.data", "half.b"], ["half", "mbc.rom_q"],
          [f"mbc.ram_a:0..{ram_bits}", "ram.addr"], ["ram.data", "mbc.ram_q"],
          ["mbc.ram_we", "ram.we"], ["mbc.q", "q"]])


mapper_cart("cart_mbc1", "gb_mbc1", 15)
mapper_cart("cart_mbc3", "gb_mbc3", 15)
mapper_cart("cart_mbc5", "gb_mbc5", 17)

chip("serial_printer",
     [inp("byte", 8), inp("stb"),
      {"name": "log", "type": "Ram", "addr_bits": 12, "w": 8},
      {"name": "count", "type": "Register", "w": 12},
      {"name": "inc", "type": "Add", "w": 12}, const("one", 1, 12), out("sent", 12)],
     [["byte", "log.wdata"], ["stb", "log.we", "count.en"], ["count", "log.addr", "inc.a", "sent"],
      ["one", "inc.b"], ["inc.sum", "count.d"]])

# Keyboard keys while the simulation runs, the NES's layout; in the order
# of the console's `keys` bits.
KEYS = [("right", "ArrowRight"), ("left", "ArrowLeft"), ("up", "ArrowUp"), ("down", "ArrowDown"),
        ("a", "KeyX"), ("b", "KeyZ"), ("select", "ShiftRight"), ("start", "Enter")]



def console(cart):
    return [
        {"add": [
            inp("reset"),
            *[dict(inp(name), key=key) for name, key in KEYS],
            # One M-cycle per four dots: ce at ticks 3, 7, 11, ...
            {"name": "clk", "type": "Clock", "period": 4, "duty": 1, "phase": 1},
            # Two dots before it: the middle of the M-cycle, where the
            # sound's wave channel takes its other step.
            {"name": "mid", "type": "Clock", "period": 4, "duty": 1, "phase": 3},
            use("gb", "gameboy"), use("cart", cart), use("printer", "serial_printer"),
            # The two outputs of the sound hardware, hard left and hard
            # right, at the dot clock (a tick is a dot): 10-bit signed
            # mixes that change when a channel's output does.
            {"name": "speaker_left", "type": "Speaker", "w": 10, "mode": "Level", "signed": True,
             "clock": 4194304, "pan": -100, "volume": 60},
            {"name": "speaker_right", "type": "Speaker", "w": 10, "mode": "Level", "signed": True,
             "clock": 4194304, "pan": 100, "volume": 60},
            # 256 x 256 of memory (the PPU's lines are 256 words apart), of
            # which the screen shows the LCD's 160 x 144.
            {"name": "screen", "type": "Screen", "mode": "Scanline", "width": 256, "height": 256,
             "palette": "Gray", "scale": 4, "visible": [160, 144]},
        ]},
        {"wire": [
            ["clk", "gb.ce"], ["mid", "gb.ce_mid"], ["reset", "gb.res", "cart.res"],
            *[[name, f"gb.keys:{i}"] for i, (name, _) in enumerate(KEYS)],
            ["gb.cart_a", "cart.a"], ["gb.cart_d", "cart.d"], ["gb.cart_wr", "cart.wr"],
            ["cart.q", "gb.cart_q"],
            ["gb.colour", "screen.colour"], ["gb.hsync", "screen.hsync"],
            ["gb.vsync", "screen.vsync"],
            ["gb.ser_byte", "printer.byte"], ["gb.ser_stb", "printer.stb"],
            ["gb.snd_l", "speaker_left.value"], ["gb.snd_r", "speaker_right.value"],
        ]},
    ]


# Test benches: the console with a known cartridge in the slot.
for tb_cart in ("rom", "mbc1", "mbc3", "mbc5"):
    EDITS.append({"circuit": f"tb_{tb_cart}", "ops": console(f"cart_{tb_cart}")})
EDITS.append({"circuit": "main", "ops": console("cart_mbc1")})

if __name__ == "__main__":
    json.dump({"edits": EDITS}, sys.stdout, indent=1)
    print()
