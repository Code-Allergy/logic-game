#!/usr/bin/env python3
"""Check the layout of a saved workspace: no two boxes of a circuit may
overlap, and every part stands on the editor's 20-unit grid.

    python3 riscv/gen/check_layout.py [riscv/workspace/manifest.json]

Box sizes are the editor's (`GateKind::size` in src/sim/kind.rs). Exits 1
and lists the overlaps when there are any.
"""

import json
import math
import os
import sys

BEZEL = 12
TEXT_CELL = 8


def size(kind):
    t = kind["type"]
    if t == "Screen":
        cell = TEXT_CELL if kind["mode"] == "Text" else 1
        pins = {"Pixel": 5, "Framebuffer": 3, "Scanline": 3, "Text": 3}[kind["mode"]]
        up = lambda v: math.ceil(v / 20) * 20  # noqa: E731
        w, h = (kind[k] * cell * max(kind.get("scale", 1), 1) + 2 * BEZEL for k in ("width", "height"))
        return up(w), up(max(h, pins * 20 + 20))
    if t == "Terminal":
        up = lambda v: math.ceil(v / 20) * 20  # noqa: E731
        scale = max(kind.get("scale", 1), 1)
        w = kind.get("cols", 80) * TEXT_CELL * scale + 2 * BEZEL
        h = kind.get("rows", 25) * TEXT_CELL * scale + 2 * BEZEL
        return up(w), up(max(h, 3 * 20 + 20))
    if t == "Display":
        return max(-(-kind["w"] // 4) * 18 + 40, 120), 70
    if t == "Ram2":
        return 70, 50 + 20 * (min(max(kind["reads"], 1), 8) - 1)
    return 50, 50


def name(node):
    return node.get("label") or f"({node['kind']['type']} at {node['x']:.0f}, {node['y']:.0f})"


def check(path):
    doc = json.load(open(path))
    problems = []
    for c in doc["circuits"]:
        boxes = [(n["x"], n["y"], *size(n["kind"]), name(n)) for n in c["nodes"]]
        for x, y, _, _, label in boxes:
            if x % 20 or y % 20:
                problems.append(f"{c['name']}: {label} is off the grid")
        for i, (xa, ya, wa, ha, la) in enumerate(boxes):
            for xb, yb, wb, hb, lb in boxes[i + 1:]:
                if abs(xa - xb) < (wa + wb) / 2 and abs(ya - yb) < (ha + hb) / 2:
                    problems.append(f"{c['name']}: {la} overlaps {lb}")
    return problems


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "workspace", "manifest.json")
    found = check(path)
    print("\n".join(found) if found else "layout: no overlaps, everything on the grid")
    sys.exit(1 if found else 0)
