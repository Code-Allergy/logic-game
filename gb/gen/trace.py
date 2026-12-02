#!/usr/bin/env python3
"""Trace a program on the console: the registers at every instruction
boundary, as CSV (a debugging aid).

    python3 gb/gen/trace.py rom.gb out.csv [max_ticks] [until-expression]

Runs `tb_mbc1` of the workspace `gb` in gb/build/data (or
$GATEQUEST_DATA_DIR) through the MCP server (gb/gen/mcp.py)
until the expression holds (default: the serial port has sent 6 bytes) or
`max_ticks` (default 20,000,000). Columns: tick, pc, sp, a, f, b, c, d, e,
h, l, ir (the opcode before this one), ime, sent.
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mcp  # noqa: E402

# The generator's own data folder (gb/gen/build.sh), unless told otherwise.
os.environ.setdefault("GATEQUEST_DATA_DIR", "gb/build/data")

rom, out = sys.argv[1], sys.argv[2]
max_ticks = int(sys.argv[3]) if len(sys.argv) > 3 else 20_000_000
until = sys.argv[4] if len(sys.argv) > 4 else "sent >= 6"
size = os.path.getsize(rom)
regs = ["pc", "sp", "a", "f", "b", "c", "d", "e", "h", "l", "ir", "ime"]
signals = {r: f"gb/cpu/{r}_reg" for r in regs}
signals.update({"sync": "gb/cpu.sync", "sent": "printer.sent", "ce": "clk"})
steps = [
    {"load": {"part": "cart/rom", "file": rom, "length": min(size, 1 << 20)}},
    {"load": {"part": "cart/rom_mask", "data": [max(size // 16384, 2) - 1] * 2}},
    {"record": regs + ["sent"], "when": "sync && ce"},
    {"until": until, "max_ticks": max_ticks},
]
ok = mcp.run([["workspace", {"action": "open", "name": "gb"}],
              ["run", {"circuit": "tb_mbc1", "signals": signals, "steps": steps, "trace": out,
                       "max_ticks": max_ticks}]])
sys.exit(0 if ok else 1)
