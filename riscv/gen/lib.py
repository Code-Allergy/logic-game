"""Helpers shared by the generators of the `riscv` workspace.

A generator describes chips as lists of parts on a column/row grid and
lists of wires, in the syntax of the MCP server's `edit` tool
(docs/mcp-server.md), and `emit` prints the request.

Layout rule of the whole workspace: signals flow left to right. Column 0
holds a chip's inputs, the last column its outputs.
"""

import json
import random
import sys

CX, CY = 220, 100  # grid pitch, multiples of the editor's 20-unit grid

EDITS = []


def at(part, col, row):
    """Place `part` at grid cell (col, row), row 0 at the top (the editor's
    y axis points up); fractions are allowed."""
    part["at"] = [round(col * CX / 20) * 20, -round(row * CY / 20) * 20]
    return part


def inp(name, w=1, **kw):
    return {"name": name, "type": "Input", "w": w, **kw}


def out(name, w=1):
    return {"name": name, "type": "Output", "w": w}


def part(name, kind, w=None, **kw):
    p = {"name": name, "type": kind, **kw}
    if w is not None:
        p["w"] = w
    return p


def const(name, value, w=1):
    return {"name": name, "type": "Const", "w": w, "value": value}


def use(name, chip_name):
    return {"name": name, "use": chip_name}


def place(rows):
    """`rows` is a list of (col, row, part): the parts, placed."""
    return [at(p, c, r) for c, r, p in rows]


def chip(name, parts, wires, tests=()):
    ops = [{"add": parts}, {"wire": wires}]
    if tests:
        ops.append({"tests": list(tests)})
    EDITS.append({"circuit": name, "ops": ops})


def table(name, inputs, outputs, rows):
    return {"name": name, "table": {"inputs": inputs, "outputs": outputs, "rows": rows}}


def formula(name, expect, samples=None, seed=1):
    f = {"expect": expect}
    if samples:
        f["samples"] = samples
        f["seed"] = seed
    return {"name": name, "formula": f}


def sequence(name, steps):
    return {"name": name, "sequence": {"steps": steps}}


def unopt(samples=300):
    """The chip compiled with the optimiser's word passes on and off must
    behave the same: a test of the simulator on this design."""
    return {"name": "unoptimized", "unoptimized": {"samples": samples, "seed": 7}}


def rng(seed):
    return random.Random(seed)


def words(r, n):
    """`n` 32-bit test values: the corners, then random ones."""
    corners = [0, 1, 2, 0x7FFFFFFF, 0x80000000, 0x80000001, 0xFFFFFFFE, 0xFFFFFFFF,
               0x55555555, 0xAAAAAAAA, 0x00FF00FF, 0x12345678]
    return corners + [r.getrandbits(32) for _ in range(n)]


def emit():
    json.dump({"edits": EDITS}, sys.stdout, indent=1)
    print()
