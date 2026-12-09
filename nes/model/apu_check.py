#!/usr/bin/env python3
"""Check the console's APU against `apu.py`, tick for tick.

    python3 nes/model/apu_check.py ROM [--cycles N] [--workspace DIR]

The ROM runs twice: on the model (`nesrun.py`: the model CPU and the model
APU) and on the console, simulated by the MCP server (`target/release/
gatequest-mcp`, build it with `cargo build --release --features mcp --bin
gatequest-mcp`), which records the mixer's output (`apu/mix`) at every tick
that it changes. The model gives the CPU cycles in which the mixer's output
changed; the circuit's registers update in the tick that commits a cycle
(`ce`, every third tick, from tick 2) and the output follows them
combinationally, so cycle c's change is the one the console shows at tick
`3 (c + SKEW) + 3`. `SKEW` is `LEAD`, the CPU-clock tick the console spends in reset before the
CPU's first cycle (the model's cycle 0, the first cycle of the reset
sequence); `nesrun.Machine` starts its APU as old.

Good ROMs: `apu_rom.py`'s seeded scripts (the register traffic of a music
engine and its corner cases), blargg's `apu_test` singles, and a game
(`nes/roms/smb3.nes`, never committed) for traffic of a real music engine.
"""

import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import nesrun  # noqa: E402

# CPU cycles of the console before the CPU's first reset cycle (the model's cycle 0).
LEAD = 1

ROOT = os.path.normpath(os.path.join(HERE, "../.."))


class Mcp:
    """The MCP server on stdio, just enough to call its tools."""

    def __init__(self, data):
        env = dict(os.environ, GATEQUEST_DATA_DIR=data)
        binary = os.path.join(ROOT, "target/release/gatequest-mcp")
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  env=env, text=True, bufsize=1, cwd=ROOT)
        self.n = 0
        self._rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                 "clientInfo": {"name": "apu_check", "version": "0"}})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _send(self, m):
        self.p.stdin.write(json.dumps(m) + "\n")
        self.p.stdin.flush()

    def _rpc(self, method, params):
        self.n += 1
        self._send({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params})
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise EOFError("the MCP server ended")
            m = json.loads(line)
            if m.get("id") == self.n:
                return m

    def call(self, tool, args):
        r = self._rpc("tools/call", {"name": tool, "arguments": args})
        if "error" in r:
            raise RuntimeError(json.dumps(r["error"]))
        res = r["result"]
        text = "\n".join(c.get("text", "") for c in res.get("content", []))
        if res.get("isError"):
            raise RuntimeError(text)
        return text


def parse_vcd(path, name="apu_mix"):
    """[(tick, value)] of the one signal of a VCD written by `run`."""
    ident, out, t = None, [], 0
    for line in open(path):
        line = line.strip()
        if line.startswith("$var") and line.split()[-2] == name:
            ident = line.split()[3]
        elif line.startswith("#"):
            t = int(line[1:])
        elif line.startswith("b") and ident and line.split()[-1] == ident:
            out.append((t, int(line.split()[0][1:], 2)))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rom")
    ap.add_argument("--cycles", type=int, default=2_000_000)
    ap.add_argument("--workspace", default=".gatequest")
    ap.add_argument("--keep", help="write both event lists here as JSON")
    a = ap.parse_args()
    rom = os.path.abspath(a.rom)

    m = nesrun.Machine(open(rom, "rb").read())
    m.record_mix = True
    while m.cycle < a.cycles:
        m.cpu.step()
    model = m.events
    print(f"model: {m.cycle} cycles, {len(model)} output changes, "
          f"{len(m.writes)} register writes")

    srv = Mcp(a.workspace)
    srv.call("workspace", {"action": "open", "name": "nes"})
    mapper = open(rom, "rb").read(16)
    prg = mapper[4] * 16384
    steps = [{"set": {"reset": 0, "vertical": mapper[6] & 1}},
             {"load": {"part": "cart/prg_rom", "file": rom, "skip": 16, "length": prg, "at": 0}}]
    if prg == 16384:
        steps.append({"load": {"part": "cart/prg_rom", "file": rom, "skip": 16, "length": prg, "at": 16384}})
    vcd = os.path.join(ROOT, "nes/build/apu_check.vcd")
    os.makedirs(os.path.dirname(vcd), exist_ok=True)
    ticks = 3 * a.cycles + 40
    steps += [{"record": ["apu/mix"]}, {"ticks": ticks}]
    srv.call("run", {"signals": {}, "steps": steps, "trace": vcd, "max_ticks": ticks + 10})
    rtl = parse_vcd(vcd)
    print(f"console: {len(rtl)} output changes")

    if not model or not rtl:
        print("FAILED: no output changes to compare")
        return 1
    # the trace starts with the power-on value (tick 1, a change from nothing)
    rtl = [(t, v) for t, v in rtl if not (t <= 1 and v == 0)]
    skew = LEAD
    expect = [(3 * (c + skew) + 3, v) for c, v in model]
    # the console ran a few ticks past the model's last cycle
    got = [(t, v) for t, v in rtl if t <= 3 * (a.cycles + skew) + 3]
    n = min(len(expect), len(got))
    for i in range(n):
        if expect[i] != got[i]:
            print(f"FAILED at change {i}: model (tick, value) {expect[i]}, console {got[i]}"
                  f" (skew {skew} cycles)")
            print("  model:  ", expect[max(0, i - 3):i + 3])
            print("  console:", got[max(0, i - 3):i + 3])
            return 1
    if len(expect) != len(got):
        # the console ran 40 ticks beyond the last whole cycle; model events
        # past the console's run are not an error, a console event with no
        # model event is
        if len(got) > len(expect):
            print(f"FAILED: console has {len(got) - len(expect)} extra changes, first {got[len(expect)]}")
            return 1
    print(f"PASSED: {n} output changes match tick for tick (skew {skew} cycles, "
          f"{len(m.writes)} register writes over {m.cycle} cycles)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
